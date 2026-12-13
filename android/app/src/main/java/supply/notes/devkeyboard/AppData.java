package supply.notes.devkeyboard;

import android.content.Context;
import android.os.SystemClock;
import android.util.AtomicFile;
import android.util.Log;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Process-wide data shared by the keyboard and the settings screens: the
 * dictionaries and personal vocabulary (held in the Rust predictor) and a
 * single IO thread. Disk work never runs on the typing path.
 */
final class AppData {
    private static final String TAG = "HyvelData";
    private static AppData instance;

    final ExecutorService io = Executors.newSingleThreadExecutor(r -> {
        Thread t = new Thread(r, "hyvel-io");
        t.setPriority(Thread.MIN_PRIORITY + 1);
        return t;
    });
    private final Context app;
    private final AtomicFile vocabFile;
    final VocabFiles vocabFiles;
    private volatile boolean loaded;

    static synchronized AppData get(Context c) {
        if (instance == null) instance = new AppData(c.getApplicationContext());
        return instance;
    }


    private AppData(Context app) {
        this.app = app;
        vocabFile = new AtomicFile(new File(app.getFilesDir(), "personal-vocab.json"));
        vocabFiles = new VocabFiles(vocabFile,
                new AtomicFile(new File(app.getNoBackupFilesDir(), "personal-vocab-before-import.json")));
    }

    /** Load the vocabulary and the typing models once per process, off the main thread. */
    void ensureLoaded() {
        if (loaded) return;
        loaded = true;
        io.execute(() -> {
            String vocab = null;
            try {
                vocab = readVocab();
            } finally {
                // Always completes the startup phase, whatever happened above
                // (null: nothing readable stored), so edits made meanwhile are
                // no longer retained for replay once it is over.
                finishStartup(vocab);
            }
            NativeCore.ask("open_learning", "dir", app.getNoBackupFilesDir().getPath());
            // Suggestions, corrections, swipes and the language guess come
            // from the typing models.
            long t0 = SystemClock.elapsedRealtime();
            EngineData.loadTyping(app);
            Log.i("HyvelPerf", "startup typing_loaded_ms=" + (SystemClock.elapsedRealtime() - t0));
        });
    }

    private void finishStartup(String vocab) {
        try {
            JSONObject r = NativeCore.ask("load_stored_vocab", "vocab", vocab);
            if (!r.getBoolean("ok")) {
                Log.w(TAG, "personal vocabulary not loaded: " + r.optString("error"));
            } else if (r.optBoolean("superseded")) {
                Log.i(TAG, "personal vocabulary startup: superseded by an import");
            } else {
                Log.i(TAG, "personal vocabulary startup: " + (vocab == null ? "none stored" : "loaded")
                        + ", merged " + r.optInt("merged"));
                if (r.optInt("merged") > 0) persistVocab(); // edits made while loading
            }
        } catch (Exception e) {
            Log.w(TAG, "personal vocabulary not loaded", e);
        }
    }

    String readVocab() {
        if (!vocabFile.getBaseFile().exists()) return null;
        try {
            return new String(vocabFile.readFully(), StandardCharsets.UTF_8);
        } catch (IOException e) {
            Log.w(TAG, "personal vocabulary unreadable", e);
            return null;
        }
    }

    /** Persist the in-memory vocabulary (debounced by the core). */
    void persistVocab() {
        io.execute(() -> write(vocabFile, NativeCore.read("export_vocab")));
    }

    static void write(AtomicFile f, String s) {
        FileOutputStream out = null;
        try {
            out = f.startWrite();
            out.write(s.getBytes(StandardCharsets.UTF_8));
            f.finishWrite(out);
        } catch (IOException e) {
            if (out != null) f.failWrite(out);
            Log.w(TAG, "write failed: " + f.getBaseFile().getName());
        }
    }

    static byte[] readAll(InputStream in) throws IOException {
        try (in) {
            // Asset streams report their exact remaining length: one array of
            // the right size instead of a growing buffer and a final copy
            // (the dictionaries are 3 MB; the old path churned ~4x that).
            if (in instanceof android.content.res.AssetManager.AssetInputStream) {
                byte[] b = new byte[in.available()];
                new DataInputStream(in).readFully(b); // available on the API-31 minimum
                if (in.read() < 0) return b;
                throw new IOException("asset length changed while reading");
            }
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buf = new byte[65536];
            int n;
            while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
            return out.toByteArray();
        }
    }

    /** Read a document up to its existing import limit, without API-33 readNBytes. Caller closes it. */
    static byte[] readBounded(InputStream in, int max) throws IOException {
        if (max < 0) throw new IllegalArgumentException("negative read limit");
        ByteArrayOutputStream out = new ByteArrayOutputStream(Math.min(max, 65536));
        byte[] buf = new byte[max < 65536 ? max + 1 : 65536];
        int remaining = max;
        for (;;) {
            // Read at most one byte beyond the budget to detect overflow;
            // max+1 is never computed when max might overflow an int.
            int n = in.read(buf, 0, remaining < buf.length ? remaining + 1 : buf.length);
            if (n < 0) return out.toByteArray();
            if (n == 0) {
                int b = in.read();
                if (b < 0) return out.toByteArray();
                if (remaining == 0) throw new IOException("file too large");
                out.write(b);
                remaining--;
            } else {
                if (n > remaining) throw new IOException("file too large");
                out.write(buf, 0, n);
                remaining -= n;
            }
        }
    }
}
