package supply.notes.devkeyboard;

import android.content.Context;
import android.content.SharedPreferences;
import android.content.pm.PackageInfo;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.util.DisplayMetrics;
import android.view.InputDevice;
import android.view.MotionEvent;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.io.IOException;
import java.io.OutputStream;
import java.security.SecureRandom;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.ThreadFactory;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.Consumer;

/**
 * Android owner of the opt-in personal typing dataset: the user's choice and
 * storage epoch (private preferences, excluded from backup), the keyboard
 * session it records in, the worker that drains the session's bounded queue
 * into {@link DatasetStore}, and explicit export. What is recorded, where it
 * is not, and what a privacy transition discards is the core's policy.
 *
 * <p>Off by default. Stopping keeps what was recorded up to the stop,
 * including a word still being typed (named unfinished; a touch still down
 * is not kept): the session ends its run with a `stop` record and the
 * worker stores what is queued; nothing typed after it is recorded. Every clear moves to a new
 * epoch before the session is told, so nothing drained before it can be
 * written after it. Nothing here is logged, shared, uploaded or added to
 * diagnostics.
 *
 * <p>The main thread only flips state (epoch, store acceptance, the
 * session's configuration) and queues work; it never drains, serializes,
 * writes or waits for storage. The storage worker's queue is bounded and
 * flushes coalesce: while one is queued, records wait in the bounded native
 * queue, which counts what it drops. An export runs on its own thread so a
 * slow destination delays neither storage nor stop/clear.
 */
final class DatasetRecorder {
    /** Where effects of a configuration change go (the keyboard service). */
    interface Sink {
        void applyEffects(String json);
    }

    static final String SCHEMA = "hyvel.personal-dataset";
    static final int SCHEMA_VERSION = 6;
    static final long FLUSH_MS = 5000;
    private static final String PREFS = "hyvel-dataset";
    private static DatasetRecorder instance;

    static synchronized DatasetRecorder get(Context c) {
        if (instance == null) instance = new DatasetRecorder(c.getApplicationContext());
        return instance;
    }

    private final Context app;
    private final SharedPreferences prefs;
    /** Pending storage tasks beyond this are refused (flushes coalesce, so it is never reached in use). */
    static final int MAX_QUEUED = 16;
    static final long EXPORT_DRAIN_WAIT_MS = 10_000;

    private static ThreadFactory named(String name) {
        return r -> {
            Thread t = new Thread(r, name);
            t.setPriority(Thread.MIN_PRIORITY + 1);
            return t;
        };
    }

    private final ThreadPoolExecutor io = new ThreadPoolExecutor(1, 1, 0, TimeUnit.MILLISECONDS,
            new ArrayBlockingQueue<>(MAX_QUEUED), named("hyvel-dataset"));
    private final ExecutorService exporter = Executors.newSingleThreadExecutor(named("hyvel-dataset-export"));
    private final AtomicBoolean flushQueued = new AtomicBoolean();
    private final AtomicBoolean exporting = new AtomicBoolean();
    private final Handler main = new Handler(Looper.getMainLooper());
    private final SecureRandom random = new SecureRandom();
    final DatasetStore store;
    // Main thread only.
    private boolean enabled;
    private long handle;
    private Sink sink;
    /** Changed on the main thread only; captured there by every queued task. */
    private volatile long epoch;
    private final Runnable tick = new Runnable() {
        @Override public void run() {
            flush();
            if (handle != 0 && enabled) main.postDelayed(this, FLUSH_MS);
        }
    };

    private DatasetRecorder(Context app) {
        this.app = app;
        prefs = app.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
        enabled = prefs.getBoolean("enabled", false);
        epoch = prefs.getLong("epoch", 1);
        store = new DatasetStore(new File(app.getNoBackupFilesDir(), "personal-dataset"),
                DatasetStore.MAX_TOTAL_BYTES, DatasetStore.MAX_SEGMENT_BYTES, this::segmentLine);
        store.accept(epoch);
    }

    boolean enabled() {
        return enabled;
    }

    /** Main thread: the keyboard's session; recording starts in it if enabled. */
    void attach(long h, Sink s) {
        handle = h;
        sink = s;
        if (enabled) configure();
    }

    /**
     * Main thread, before the session is destroyed: what it released stays
     * in the process queue and is drained by the worker.
     */
    void detach(long h) {
        if (h == 0 || handle != h) return;
        main.removeCallbacks(tick);
        handle = 0;
        sink = null;
        flush();
    }

    /**
     * Main thread: store what was released (lifecycle checkpoints and the
     * timer), on the worker. At most one flush is queued at a time.
     */
    void flush() {
        if (!enabled || !flushQueued.compareAndSet(false, true)) return;
        if (!submit(() -> {
            flushQueued.set(false);
            drainNow();
        })) flushQueued.set(false);
    }

    /**
     * Worker: drain and store the epoch current now. A stop or clear that
     * moved on first leaves nothing of the old epoch to drain or accept.
     */
    private void drainNow() {
        long e = epoch;
        if (store.accepting() != e) return;
        byte[] batch = NativeCore.datasetDrain(e);
        if (batch == null) return;
        try { store.append(e, batch); }
        catch (IOException ignored) { /* counted by the store: loss and write error */ }
    }

    private boolean submit(Runnable r) {
        try {
            io.execute(r);
            return true;
        } catch (RejectedExecutionException e) {
            return false;
        }
    }

    /**
     * Main thread: start or stop recording. Stopping keeps stored data and
     * stores what was recorded up to the stop (on the worker), including an
     * unfinished word (see the core's `stop`). The epoch stays: only a
     * clear makes queued records stale.
     */
    void setEnabled(boolean on) {
        if (on == enabled) return;
        enabled = on;
        prefs.edit().putBoolean("enabled", enabled).apply();
        configure();
        if (!on) submit(this::drainNow);
    }

    /**
     * Main thread: delete everything stored; recording (if on) continues in
     * a new run. Recording state changes at once; `done` gets whether every
     * file was deleted. An export in progress stops.
     */
    void clear(Consumer<Boolean> done) {
        nextEpoch();
        configure();
        boolean queued = submit(() -> {
            boolean ok;
            try {
                store.clear();
                ok = true;
            } catch (IOException e) {
                ok = false;
            }
            boolean result = ok;
            main.post(() -> done.accept(result));
        });
        if (!queued) main.post(() -> done.accept(false));
    }

    /** Main thread: what is stored, computed on the worker (null: busy, or storage unreadable). */
    void stats(Consumer<DatasetStore.Stats> to) {
        if (!submit(() -> {
            DatasetStore.Stats s;
            try { s = store.stats(); }
            catch (IOException e) { s = null; }
            DatasetStore.Stats result = s;
            main.post(() -> to.accept(result));
        })) main.post(() -> to.accept(null));
    }

    /** Whether an export is running (the page opens no picker meanwhile). */
    boolean exporting() {
        return exporting.get();
    }

    /**
     * Write the export to `uri` (the user chose it after the content
     * warning); `forHex`: hex's typing logs, scorecard and words file, zipped.
     * The picker already created the file: whenever the export does not
     * complete it is removed (or the user is told to delete it), and the
     * message starts with "Not exported".
     */
    void export(Context c, Uri uri, boolean forHex, Consumer<String> done) {
        if (!exporting.compareAndSet(false, true)) {
            // Queued behind the running export, which it must not disturb.
            exporter.execute(() -> {
                String m = notExported("another export was still running", removeIncomplete(c, uri));
                main.post(() -> done.accept(m));
            });
            return;
        }
        exporter.execute(() -> {
            String message;
            try {
                // What is released so far, stored first (in order, on the worker).
                try {
                    Future<?> drained = io.submit(this::drainNow);
                    drained.get(EXPORT_DRAIN_WAIT_MS, TimeUnit.MILLISECONDS);
                } catch (Exception ignored) {
                    // Busy or slow: export what is stored.
                }
                try (OutputStream out = c.getContentResolver().openOutputStream(uri, "wt")) {
                    if (out == null) throw new IOException("unavailable");
                    if (forHex) {
                        message = hexMessage(store.exportHex(out, NATIVE_HEX, appInfo().optString("version")));
                    } else {
                        store.export(out, exportLine(appInfo()), NATIVE_READING);
                        message = "Exported.";
                    }
                } catch (DatasetStore.ClearedDuringExport e) {
                    message = notExported("the recorded data was cleared meanwhile", removeIncomplete(c, uri));
                } catch (DatasetStore.ConversionFailed e) {
                    message = notExported("converting the typing log for hex failed", removeIncomplete(c, uri));
                } catch (IOException | SecurityException | JSONException e) {
                    message = notExported("the file could not be written", removeIncomplete(c, uri));
                }
            } finally {
                exporting.set(false);
            }
            String m = message;
            main.post(() -> done.accept(m));
        });
    }

    /** The export's first line; `guide` points a reader (person or agent) at what follows. */
    static JSONObject exportLine(JSONObject app) throws JSONException {
        return exportLine(app, System.currentTimeMillis(), SystemClock.elapsedRealtime());
    }

    static JSONObject exportLine(JSONObject app, long wallMs, long elapsedMs) throws JSONException {
        return new JSONObject().put("type", "export").put("schema", SCHEMA).put("schema_version", SCHEMA_VERSION)
                .put("exported_wall_ms", wallMs).put("exported_elapsed_ms", elapsedMs).put("app", app)
                .put("content", "Reconstructable typed text and touch data. Keep it private.")
                .put("guide", "The following lines of type \"guide\" explain this file; then \"reading\", "
                        + "\"passage\" and \"steps\" lines give what was typed, followed by the raw log.");
    }

    /** The core's reading view (one export at a time: the exporter thread). */
    static final DatasetStore.Reading NATIVE_READING = new DatasetStore.Reading() {
        @Override public void begin() { NativeCore.datasetReadingBegin(); }
        @Override public void feed(byte[] chunk, int len, boolean segmentEnd) {
            NativeCore.datasetReadingFeed(chunk, len, segmentEnd);
        }
        @Override public byte[] finish() { return NativeCore.datasetReadingFinish(); }
    };

    /** The core's hex converter (one export at a time: the exporter thread). */
    static final DatasetStore.Hex NATIVE_HEX = new DatasetStore.Hex() {
        @Override public void begin() {
            NativeCore.hexExportBegin(java.util.TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 60_000);
        }
        @Override public byte[] feed(byte[] chunk, int len, boolean segmentEnd) {
            return NativeCore.hexExportFeed(chunk, len, segmentEnd);
        }
        @Override public byte[] finish(String app) { return NativeCore.hexExportFinish(app); }
    };

    static String notExported(String why, boolean removed) {
        return "Not exported: " + why + (removed ? ". The incomplete file was removed."
                : ". Delete the file you chose: it is incomplete.");
    }

    /** What an export for hex wrote, from the core's summary. */
    static String hexMessage(JSONObject s) {
        int days = s.optJSONArray("days") == null ? 0 : s.optJSONArray("days").length();
        StringBuilder m = new StringBuilder("Exported for hex: " + days + (days == 1 ? " day" : " days")
                + " of typing logs, the scorecard and " + s.optInt("terms") + " words");
        JSONObject left = s.optJSONObject("left_out");
        if (left != null && left.length() > 0) {
            StringBuilder why = new StringBuilder();
            int n = 0;
            for (java.util.Iterator<String> k = left.keys(); k.hasNext(); ) {
                String r = k.next();
                n += left.optInt(r);
                why.append(why.length() == 0 ? "" : ", ").append(left.optInt(r)).append(' ').append(r);
            }
            m.append(" (").append(n).append(" left out: ").append(why).append(')');
        }
        m.append('.');
        long unreadable = s.optLong("unreadable");
        if (unreadable > 0) {
            m.append(' ').append(unreadable).append(unreadable == 1 ? " stored line" : " stored lines")
                    .append(" could not be read and were left out.");
        }
        return m.toString();
    }

    private static boolean removeIncomplete(Context c, Uri uri) {
        try {
            return android.provider.DocumentsContract.deleteDocument(c.getContentResolver(), uri);
        } catch (Exception e) {
            return false;
        }
    }

    /** The store stops accepting the old epoch before the session hears of the new one. */
    private void nextEpoch() {
        long next = epoch + 1;
        store.accept(next);
        epoch = next;
        prefs.edit().putBoolean("enabled", enabled).putLong("epoch", next).apply();
    }

    private void configure() {
        long h = handle;
        if (h == 0) return;
        String run = enabled ? Long.toHexString(random.nextLong() | Long.MIN_VALUE) : null;
        String fx = NativeCore.call(h, "dataset_configure", "run", run, "epoch", epoch);
        if (sink != null) sink.applyEffects(fx);
        main.removeCallbacks(tick);
        if (enabled) main.postDelayed(tick, FLUSH_MS);
    }

    // ---- facts for the segment header (Android capabilities) ----------------

    private String segmentLine(long forEpoch) throws JSONException {
        DisplayMetrics m = app.getResources().getDisplayMetrics();
        JSONObject display = new JSONObject().put("density", m.density).put("density_dpi", m.densityDpi)
                .put("xdpi", m.xdpi).put("ydpi", m.ydpi).put("width_px", m.widthPixels)
                .put("height_px", m.heightPixels);
        android.view.Display d = app.getSystemService(android.hardware.display.DisplayManager.class)
                .getDisplay(android.view.Display.DEFAULT_DISPLAY);
        display.put("refresh_hz", d == null ? JSONObject.NULL : d.getRefreshRate());
        return new JSONObject().put("type", "segment").put("schema", SCHEMA).put("schema_version", SCHEMA_VERSION)
                .put("epoch", forEpoch).put("created_wall_ms", System.currentTimeMillis())
                .put("created_elapsed_ms", SystemClock.elapsedRealtime()).put("app", appInfo())
                .put("device", new JSONObject().put("manufacturer", Build.MANUFACTURER).put("model", Build.MODEL)
                        .put("android_api", Build.VERSION.SDK_INT))
                .put("display", display).put("input_devices", touchDevices()).toString();
    }

    private JSONObject appInfo() throws JSONException {
        try {
            PackageInfo p = app.getPackageManager().getPackageInfo(app.getPackageName(), 0);
            return new JSONObject().put("version", p.versionName).put("version_code", p.getLongVersionCode());
        } catch (android.content.pm.PackageManager.NameNotFoundException e) {
            return new JSONObject();
        }
    }

    /** Touchscreens and the axes they report (null: not reported; samples carry null too). */
    private static JSONArray touchDevices() throws JSONException {
        String[] names = {"pressure", "size", "touch_major", "touch_minor", "tool_major", "tool_minor", "orientation"};
        int[] axes = {MotionEvent.AXIS_PRESSURE, MotionEvent.AXIS_SIZE, MotionEvent.AXIS_TOUCH_MAJOR,
            MotionEvent.AXIS_TOUCH_MINOR, MotionEvent.AXIS_TOOL_MAJOR, MotionEvent.AXIS_TOOL_MINOR,
            MotionEvent.AXIS_ORIENTATION};
        JSONArray out = new JSONArray();
        for (int id : InputDevice.getDeviceIds()) {
            InputDevice dev = InputDevice.getDevice(id);
            if (dev == null || !dev.supportsSource(InputDevice.SOURCE_TOUCHSCREEN)) continue;
            JSONObject ranges = new JSONObject();
            for (int a = 0; a < axes.length; a++) {
                InputDevice.MotionRange r = dev.getMotionRange(axes[a], InputDevice.SOURCE_TOUCHSCREEN);
                ranges.put(names[a], r == null ? JSONObject.NULL : new JSONObject().put("min", r.getMin())
                        .put("max", r.getMax()).put("flat", r.getFlat()).put("fuzz", r.getFuzz())
                        .put("resolution", r.getResolution()));
            }
            out.put(new JSONObject().put("id", id).put("axes", ranges));
        }
        return out;
    }
}
