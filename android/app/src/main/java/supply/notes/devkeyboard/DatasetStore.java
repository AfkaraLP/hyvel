package supply.notes.devkeyboard;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;

/**
 * Local storage of the personal typing dataset: append-only JSON-lines
 * segments in one private no-backup directory, bounded in total and per
 * segment, and never into the phone's last {@link #MIN_FREE_BYTES} of free
 * space.
 *
 * <p>Batches come from the session queue (see {@link DatasetRecorder}) and
 * are written in whole lines, only on the dataset worker, never per sample.
 * A batch is accepted only for the epoch the recorder currently accepts.
 * {@link #accept} never waits (the main thread calls it): once it returns,
 * no batch of another epoch starts being written; one already being written
 * completes, and a clear queued behind it on the worker deletes it.
 *
 * <p>Whatever is not stored is counted and the counts travel with the
 * export: the storage bound, a record larger than a segment, and write
 * errors. An export copies outside the lock, so neither the worker nor the
 * main thread waits for a slow destination; a clear meanwhile stops it.
 * Nothing here logs content.
 *
 * <p>A directory that does not exist holds nothing: clear succeeds and an
 * export is complete and empty. One that exists but cannot be listed is an
 * error everywhere (clear, stats, export, the bound), never read as empty.
 */
final class DatasetStore {
    /**
     * The store's own bound. A touch costs about 1-2 KB stored and a swiped
     * word up to about 15 KB (its path), so this is weeks of typing; the
     * export's reading view bounds itself (400 000 steps).
     */
    static final long MAX_TOTAL_BYTES = 256L << 20;
    static final long MAX_SEGMENT_BYTES = 4L << 20;
    /** Free space the phone keeps: below it nothing more is stored (counted). */
    static final long MIN_FREE_BYTES = 1L << 30;
    private static final String PREFIX = "seg-";
    private static final String SUFFIX = ".jsonl";
    private static final String LOSSES = "losses.json";

    /** The first line of every segment: what the device and clock were. */
    interface Header {
        String segmentLine(long epoch) throws JSONException;
    }

    /**
     * `lost*`: not stored, for any reason; `writeErrors`: batches a storage
     * error interrupted (their unwritten lines are in the lost counts);
     * `full`: the store's bound stops recording; `phoneLow`: the phone's free
     * space does.
     */
    record Stats(long bytes, int segments, long lostBatches, long lostLines, long lostBytes, long writeErrors,
            boolean full, boolean phoneLow) {}

    /**
     * The export's reading view (the core's, through JNI): fed every stored
     * segment, it returns the lines written before them (a guide to the
     * file and the passages read from it). Exports run one at a time.
     */
    interface Reading {
        void begin();
        /** The next `len` bytes of the segments; `segmentEnd`: a file ends here. */
        void feed(byte[] chunk, int len, boolean segmentEnd);
        /** Whole JSON lines; called once after every {@link #begin}. */
        byte[] finish();
    }

    /**
     * "Export for hex": the core's converter, fed every stored segment. What
     * it returns are lines; a line `#name` starts the zip entry `name`, and
     * `#!summary` is followed by one JSON line that is not written. Null
     * from `feed` or `finish`: the converter failed.
     */
    interface Hex {
        void begin();
        byte[] feed(byte[] chunk, int len, boolean segmentEnd);
        byte[] finish(String app);
    }

    /** An export stopped because a clear deleted what it was copying. */
    static final class ClearedDuringExport extends IOException {
        ClearedDuringExport() { super("cleared during export"); }
    }

    /** The hex converter failed or never finished: the zip is not complete. */
    static final class ConversionFailed extends IOException {
        ConversionFailed() { super("hex conversion failed"); }
    }

    private final File dir;
    private final long maxTotal, maxSegment, minFree;
    /** The phone's usable bytes where the store lives (0 when unknown counts as none). */
    private final java.util.function.LongSupplier usable;
    private final Header header;
    /** The epoch batches are accepted for; -1: none (stopped). */
    private volatile long accepting = -1;
    /** Advances with every clear; an export of older segments stops. */
    private volatile long clears;
    // Guarded by this.
    private File current;
    private long currentBytes;
    private long total = -1;
    private long lostBatches, lostLines, lostBytes, writeErrors;
    private boolean lossesRead;

    DatasetStore(File dir, long maxTotal, long maxSegment, Header header) {
        this(dir, maxTotal, maxSegment, MIN_FREE_BYTES, () -> usableSpace(dir), header);
    }

    DatasetStore(File dir, long maxTotal, long maxSegment, long minFree, java.util.function.LongSupplier usable,
            Header header) {
        this.dir = dir;
        this.maxTotal = maxTotal;
        this.maxSegment = maxSegment;
        this.minFree = minFree;
        this.usable = usable;
        this.header = header;
    }

    /** Usable bytes on the volume of `dir`, or of its nearest existing parent. */
    private static long usableSpace(File dir) {
        for (File f = dir; f != null; f = f.getParentFile()) if (f.exists()) return f.getUsableSpace();
        return 0;
    }

    /** The recorder calls this before it tells the session; never blocks. */
    void accept(long epoch) {
        accepting = epoch;
    }

    long accepting() {
        return accepting;
    }

    /**
     * Append one drained batch (whole JSON lines), cut into segments at line
     * boundaries. False when nothing was written: another epoch (stale after
     * a stop or clear; not a loss), or everything was lost (counted). An
     * IOException is counted (the unwritten rest is lost) and rethrown.
     */
    synchronized boolean append(long epoch, byte[] batch) throws IOException {
        if (batch == null || batch.length == 0 || epoch != accepting || epoch < 0) return false;
        boolean wrote = false, lost = false;
        int at = 0;
        try {
            readLosses();
            if (total < 0) total = usedBytes();
            long free = usable.getAsLong(); // once per batch: one statfs
            while (at < batch.length) {
                int first = lineEnd(batch, at);
                boolean fresh = current == null || currentBytes + (first - at) > maxSegment;
                byte[] head = fresh ? headLine(epoch) : null;
                long used = fresh ? head.length : currentBytes;
                if (used + (first - at) > maxSegment) {
                    // One record larger than a segment: never written.
                    lostLines++;
                    lostBytes += first - at;
                    lost = true;
                    at = first;
                    continue;
                }
                int end = first;
                while (end < batch.length) {
                    int next = lineEnd(batch, end);
                    if (used + (next - at) > maxSegment) break;
                    end = next;
                }
                long need = (head == null ? 0 : head.length) + (end - at);
                if (total + need > maxTotal || free - need < minFree) {
                    lostLines += lines(batch, at, batch.length);
                    lostBytes += batch.length - at;
                    lost = true;
                    break;
                }
                if (fresh) {
                    if (!dir.isDirectory() && !dir.mkdirs()) throw new IOException("dataset directory");
                    current = new File(dir, PREFIX + String.format(java.util.Locale.ROOT, "%012d", nextSegment())
                            + SUFFIX);
                    currentBytes = 0;
                }
                try (FileOutputStream out = new FileOutputStream(current, true)) {
                    if (head != null) out.write(head);
                    out.write(batch, at, end - at);
                    out.getFD().sync();
                }
                currentBytes += need;
                total += need;
                free -= need;
                at = end;
                wrote = true;
            }
        } catch (IOException e) {
            // The rest of the batch is lost; the next batch starts a new
            // segment (this one may end in a partial line).
            writeErrors++;
            lostLines += lines(batch, at, batch.length);
            lostBytes += batch.length - at;
            lostBatches++;
            current = null;
            total = -1;
            try { writeLosses(); } catch (IOException ignored) { /* kept in memory */ }
            throw e;
        }
        if (lost) {
            lostBatches++;
            try { writeLosses(); } catch (IOException ignored) { /* kept in memory */ }
        }
        return wrote;
    }

    /**
     * Delete every segment and loss count; an export in progress stops.
     * Returns only once nothing is left: a directory that cannot be listed,
     * or a file that cannot be deleted, throws (nothing is claimed deleted).
     */
    synchronized void clear() throws IOException {
        clears++;
        current = null;
        currentBytes = 0;
        total = -1;
        for (File f : list(null)) {
            if (!f.delete() && f.exists()) throw new IOException("could not delete " + f.getName());
        }
        if (list(null).length != 0) throw new IOException("dataset directory not empty after clear");
        total = 0;
        lostBatches = lostLines = lostBytes = writeErrors = 0;
        lossesRead = true;
    }

    /** What is stored; throws when the directory exists but cannot be listed. */
    synchronized Stats stats() throws IOException {
        readLosses();
        if (total < 0) total = usedBytes();
        return new Stats(total, segments().length, lostBatches, lostLines, lostBytes, writeErrors,
                lostBatches > 0 && total + 4096 > maxTotal,
                lostBatches > 0 && usable.getAsLong() < minFree + 4096);
    }

    /**
     * The export file: an `export` line (with storage losses), the reading
     * view's lines, every segment in order, and an `end` line counting the
     * lines before it, so a truncated copy is detectable. The segments are
     * read twice: once for the view, then copied. Holds the lock only to
     * take the segment list (later batches go to a new segment); throws
     * {@link ClearedDuringExport} if a clear happens while reading or
     * copying.
     */
    void export(OutputStream out, JSONObject exportLine, Reading reading) throws IOException {
        File[] files;
        long clearsAtStart;
        try {
            synchronized (this) {
                readLosses();
                files = segments();
                current = null;
                clearsAtStart = clears;
                exportLine.put("store_losses", losses()).put("segments", files.length);
            }
            byte[] view;
            reading.begin();
            try {
                eachSegment(files, clearsAtStart, reading::feed);
            } finally {
                view = reading.finish();
            }
            if (clears != clearsAtStart) throw new ClearedDuringExport();
            long[] lines = {1};
            out.write((exportLine.toString() + "\n").getBytes(StandardCharsets.UTF_8));
            if (view != null && view.length > 0) {
                out.write(view);
                lines[0] += newlines(view, 0, view.length);
                if (view[view.length - 1] != '\n') {
                    out.write('\n');
                    lines[0]++;
                }
            }
            byte[] last = {'\n'};
            eachSegment(files, clearsAtStart, (chunk, n, end) -> {
                if (!end) {
                    out.write(chunk, 0, n);
                    lines[0] += newlines(chunk, 0, n);
                    last[0] = chunk[n - 1];
                    return;
                }
                if (last[0] != '\n') { // a segment cut by a crash or write error: keep lines apart
                    out.write('\n');
                    lines[0]++;
                }
                last[0] = '\n';
            });
            if (clears != clearsAtStart) throw new ClearedDuringExport();
            out.write((new JSONObject().put("type", "end").put("lines", lines[0]).toString() + "\n")
                    .getBytes(StandardCharsets.UTF_8));
        } catch (JSONException e) {
            throw new IOException("export line", e);
        }
        out.flush();
    }

    private interface Feed {
        void feed(byte[] chunk, int len, boolean segmentEnd) throws IOException;
    }

    /** Every segment's bytes in order, each followed by its end; throws
     *  {@link ClearedDuringExport} once a clear happens. */
    private void eachSegment(File[] files, long clearsAtStart, Feed feed) throws IOException {
        byte[] chunk = new byte[64 * 1024];
        for (File f : files) {
            if (clears != clearsAtStart) throw new ClearedDuringExport();
            try (InputStream in = new FileInputStream(f)) {
                for (int n; (n = in.read(chunk)) > 0; ) {
                    if (clears != clearsAtStart) throw new ClearedDuringExport();
                    feed.feed(chunk, n, false);
                }
            } catch (java.io.FileNotFoundException e) {
                if (clears != clearsAtStart) throw new ClearedDuringExport();
                throw e;
            }
            feed.feed(chunk, 0, true);
        }
    }

    /**
     * The export for hex: every segment through `hex`, its output zipped.
     * Returns the converter's summary. Throws {@link ClearedDuringExport}
     * as {@link #export} does, and {@link ConversionFailed} when the
     * converter fails or ends without its summary (never a zip claimed
     * complete without it).
     */
    JSONObject exportHex(OutputStream out, Hex hex, String app) throws IOException {
        File[] files;
        long clearsAtStart;
        synchronized (this) {
            files = segments();
            current = null;
            clearsAtStart = clears;
        }
        java.util.zip.ZipOutputStream zip = new java.util.zip.ZipOutputStream(out);
        HexZip z = new HexZip(zip);
        hex.begin();
        boolean done = false;
        try {
            eachSegment(files, clearsAtStart, (chunk, n, end) -> z.write(converted(hex.feed(chunk, n, end))));
            done = true;
        } finally {
            byte[] rest = hex.finish(app); // always: the converter is gone afterwards
            if (done) z.write(converted(rest));
        }
        if (clears != clearsAtStart) throw new ClearedDuringExport();
        JSONObject summary;
        try {
            summary = new JSONObject(z.summary == null ? "" : z.summary);
        } catch (JSONException e) {
            throw new ConversionFailed();
        }
        zip.finish();
        out.flush();
        return summary;
    }

    private static byte[] converted(byte[] lines) throws ConversionFailed {
        if (lines == null) throw new ConversionFailed();
        return lines;
    }

    /** Writes the converter's lines into the zip (see {@link Hex}). */
    private static final class HexZip {
        private final java.util.zip.ZipOutputStream zip;
        private boolean open, summaryNext;
        String summary;

        HexZip(java.util.zip.ZipOutputStream zip) { this.zip = zip; }

        void write(byte[] b) throws IOException {
            int start = 0;
            for (int i = 0; i < b.length; i++) {
                if (b[i] != '\n') continue;
                line(b, start, i);
                start = i + 1;
            }
        }

        private void line(byte[] b, int from, int to) throws IOException {
            if (summaryNext) {
                summary = new String(b, from, to - from, StandardCharsets.UTF_8);
                summaryNext = false;
            } else if (to > from && b[from] == '#') {
                String name = new String(b, from + 1, to - from - 1, StandardCharsets.UTF_8);
                if (name.equals("!summary")) {
                    summaryNext = true;
                    return;
                }
                if (open) zip.closeEntry();
                zip.putNextEntry(new java.util.zip.ZipEntry(name));
                open = true;
            } else if (open) {
                zip.write(b, from, to - from);
                zip.write('\n');
            }
        }
    }

    private byte[] headLine(long epoch) throws IOException {
        try {
            return (header.segmentLine(epoch) + "\n").getBytes(StandardCharsets.UTF_8);
        } catch (JSONException e) {
            throw new IOException("segment header", e);
        }
    }

    /**
     * The directory's files (`filter` null: all). Empty only when the
     * directory is known not to exist; any other failure to list it (no
     * access, not a directory, an I/O error) throws.
     */
    private File[] list(java.io.FilenameFilter filter) throws IOException {
        File[] files = filter == null ? dir.listFiles() : dir.listFiles(filter);
        if (files != null) return files;
        if (java.nio.file.Files.notExists(dir.toPath())) return new File[0];
        throw new IOException("dataset directory cannot be listed");
    }

    private File[] segments() throws IOException {
        File[] files = list((d, name) -> name.startsWith(PREFIX) && name.endsWith(SUFFIX));
        Arrays.sort(files, (a, b) -> a.getName().compareTo(b.getName()));
        return files;
    }

    private long nextSegment() throws IOException {
        File[] s = segments();
        if (s.length == 0) return 1;
        String name = s[s.length - 1].getName();
        try {
            return Long.parseLong(name.substring(PREFIX.length(), name.length() - SUFFIX.length())) + 1;
        } catch (NumberFormatException e) {
            return s.length + 1;
        }
    }

    private long usedBytes() throws IOException {
        long n = 0;
        for (File f : list(null)) n += f.length();
        return n;
    }

    /** The index after the line starting at `from` (its newline included). */
    private static int lineEnd(byte[] b, int from) {
        for (int i = from; i < b.length; i++) if (b[i] == '\n') return i + 1;
        return b.length;
    }

    private static long newlines(byte[] b, int from, int to) {
        long n = 0;
        for (int i = from; i < to; i++) if (b[i] == '\n') n++;
        return n;
    }

    /** Lines in b[from, to), a final one without its newline included. */
    private static long lines(byte[] b, int from, int to) {
        return newlines(b, from, to) + (to > from && b[to - 1] != '\n' ? 1 : 0);
    }

    private void readLosses() {
        if (lossesRead) return;
        lossesRead = true;
        File f = new File(dir, LOSSES);
        if (!f.isFile() || f.length() > 4096) return;
        try {
            JSONObject o = new JSONObject(new String(java.nio.file.Files.readAllBytes(f.toPath()),
                    StandardCharsets.UTF_8));
            lostBatches = o.optLong("batches");
            lostLines = o.optLong("lines");
            lostBytes = o.optLong("bytes");
            writeErrors = o.optLong("write_errors");
        } catch (IOException | JSONException ignored) {
            // Unreadable counts restart from zero; the data itself is unaffected.
        }
    }

    private JSONObject losses() throws JSONException {
        return new JSONObject().put("batches", lostBatches).put("lines", lostLines).put("bytes", lostBytes)
                .put("write_errors", writeErrors);
    }

    private void writeLosses() throws IOException {
        if (!dir.isDirectory() && !dir.mkdirs()) throw new IOException("dataset directory");
        try (FileOutputStream out = new FileOutputStream(new File(dir, LOSSES))) {
            out.write(losses().toString().getBytes(StandardCharsets.UTF_8));
        } catch (JSONException e) {
            throw new IOException("loss counts", e);
        }
    }
}
