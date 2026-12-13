package supply.notes.devkeyboard;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;
import static org.junit.Assume.assumeTrue;

import org.json.JSONObject;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

/**
 * Local dataset storage: stop and clear never wait for an export, the
 * bound drops and counts instead of growing, write
 * errors are counted, a directory that cannot be listed is an error (never
 * read as empty), and the export carries the view, every segment and a line
 * count.
 */
public class DatasetStoreTest {
    @Rule public TemporaryFolder tmp = new TemporaryFolder();

    private static final DatasetStore.Header HEADER =
            epoch -> new JSONObject().put("type", "segment").put("epoch", epoch).toString();

    private DatasetStore store(long max, long segment) throws IOException {
        return new DatasetStore(tmp.newFolder("dataset"), max, segment, 0, () -> Long.MAX_VALUE, HEADER);
    }

    private static byte[] bytes(String s) {
        return s.getBytes(StandardCharsets.UTF_8);
    }

    /** A reading view that keeps what it was fed and returns two fixed lines. */
    private static class View implements DatasetStore.Reading {
        final ByteArrayOutputStream fed = new ByteArrayOutputStream();
        int segmentEnds, finished;

        @Override public void begin() {}
        @Override public void feed(byte[] chunk, int len, boolean segmentEnd) {
            fed.write(chunk, 0, len);
            if (segmentEnd) segmentEnds++;
        }
        @Override public byte[] finish() {
            finished++;
            return bytes("{\"type\":\"guide\"}\n{\"type\":\"reading\"}\n");
        }
    }

    private static String export(DatasetStore s) throws Exception {
        return export(s, new View());
    }

    private static String export(DatasetStore s, DatasetStore.Reading view) throws Exception {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        s.export(out, new JSONObject().put("type", "export"), view);
        return out.toString(StandardCharsets.UTF_8);
    }

    private static String type(String line) throws Exception {
        return new JSONObject(line).getString("type");
    }

    @Test
    public void theExportIsViewThenSegmentsCutAtLinesThenACountedEnd() throws Exception {
        String head = HEADER.segmentLine(1) + "\n";
        String line = "{\"x\":\"" + "y".repeat(40) + "\"}\n";
        long segment = head.length() + 3L * line.length();
        DatasetStore s = store(1 << 20, segment);
        s.accept(1);
        String oversized = "{\"big\":\"" + "z".repeat((int) segment) + "\"}\n";
        assertTrue(s.append(1, bytes(line.repeat(7) + oversized + line)));
        // A record larger than a segment is not stored, and is counted.
        assertEquals(1, s.stats().lostLines());
        // A crash mid-write left a partial line at the end of the last segment.
        File[] files = tmp.getRoot().toPath().resolve("dataset").toFile().listFiles((d, n) -> n.endsWith(".jsonl"));
        assertEquals(3, files.length);
        java.util.Arrays.sort(files);
        try (FileOutputStream o = new FileOutputStream(files[2], true)) { o.write(bytes("{\"cut\":")); }

        View view = new View();
        String text = export(s, view);
        String[] lines = text.split("\n");
        assertEquals(3, view.segmentEnds);
        assertEquals(1, view.finished);
        assertTrue(view.fed.toString(StandardCharsets.UTF_8).startsWith(head + line));
        assertEquals("export", type(lines[0]));
        assertEquals("guide", type(lines[1]));
        assertEquals("reading", type(lines[2]));
        assertEquals("segment", type(lines[3]));
        assertFalse(text.contains("\"big\""));
        assertEquals(8, text.split("\"x\"", -1).length - 1);
        assertEquals("{\"cut\":", lines[lines.length - 2]);
        assertEquals(1, new JSONObject(lines[0]).getJSONObject("store_losses").getLong("lines"));
        assertEquals(lines.length - 1, new JSONObject(lines[lines.length - 1]).getLong("lines"));
    }

    @Test
    public void staleAndStoppedBatchesNeverReachTheExportAndClearLeavesNothing() throws Exception {
        DatasetStore s = store(1 << 20, 1 << 20);
        assertFalse("nothing before recording starts", s.append(1, bytes("{\"a\":1}\n")));
        s.accept(1);
        assertTrue(s.append(1, bytes("{\"a\":1}\n")));
        s.accept(2); // a clear: a batch drained before it is stale
        assertFalse(s.append(1, bytes("{\"stale\":1}\n")));
        s.accept(-1); // a stop
        assertFalse(s.append(2, bytes("{\"stopped\":1}\n")));
        String out = export(s);
        assertTrue(out.contains("{\"a\":1}"));
        assertFalse(out.contains("stale") || out.contains("stopped"));
        s.clear();
        s.accept(3);
        assertTrue(s.append(3, bytes("{\"b\":2}\n")));
        out = export(s);
        assertFalse(out.contains("\"a\":1"));
        assertTrue(out.contains("\"b\":2"));
    }

    @Test
    public void theBoundDropsAndCounts() throws Exception {
        DatasetStore s = store(1200, 1 << 20);
        s.accept(1);
        byte[] batch = bytes("{\"x\":\"" + "y".repeat(100) + "\"}\n{\"z\":1}\n");
        int written = 0;
        for (int i = 0; i < 20; i++) if (s.append(1, batch)) written++;
        DatasetStore.Stats st = s.stats();
        assertTrue(written > 0 && written < 20);
        assertTrue(st.bytes() <= 1200 && st.full() && !st.phoneLow());
        assertEquals(20 - written, st.lostBatches());
        assertEquals(2L * (20 - written), st.lostLines());
        assertEquals(20 - written, new JSONObject(export(s).split("\n")[0])
                .getJSONObject("store_losses").getLong("batches"));
    }

    /** An output stream that blocks on its first write until released. */
    private static final class Stalled extends OutputStream {
        final CountDownLatch started = new CountDownLatch(1), release = new CountDownLatch(1);
        final ByteArrayOutputStream got = new ByteArrayOutputStream();

        @Override public void write(int b) throws IOException {
            write(new byte[] {(byte) b}, 0, 1);
        }

        @Override public void write(byte[] b, int off, int len) throws IOException {
            started.countDown();
            try {
                if (!release.await(10, TimeUnit.SECONDS)) throw new IOException("never released");
            } catch (InterruptedException e) {
                throw new IOException(e);
            }
            got.write(b, off, len);
        }
    }

    @Test
    public void stopAndClearNeverWaitForAStalledExportAndClearStopsIt() throws Exception {
        DatasetStore s = store(1 << 20, 1 << 20);
        s.accept(1);
        s.append(1, bytes("{\"a\":1}\n"));
        Stalled out = new Stalled();
        AtomicReference<Throwable> failed = new AtomicReference<>();
        Thread export = new Thread(() -> {
            try {
                s.export(out, new JSONObject().put("type", "export"), new View());
            } catch (Throwable e) {
                failed.set(e);
            }
        });
        export.start();
        assertTrue(out.started.await(5, TimeUnit.SECONDS));
        long before = System.nanoTime();
        s.accept(-1);
        assertTrue(TimeUnit.NANOSECONDS.toMillis(System.nanoTime() - before) < 1000);
        assertFalse(s.append(1, bytes("{\"late\":1}\n")));
        s.accept(2);
        assertTrue(s.append(2, bytes("{\"b\":2}\n")));
        s.clear();
        assertEquals(0, s.stats().segments());
        out.release.countDown();
        export.join(5000);
        assertFalse(export.isAlive());
        assertTrue(String.valueOf(failed.get()), failed.get() instanceof DatasetStore.ClearedDuringExport);
        assertFalse(out.got.toString(StandardCharsets.UTF_8).contains("\"end\""));
    }

    private interface Io {
        void run() throws Exception;
    }

    private static void expectIo(String what, Io r) throws Exception {
        try {
            r.run();
            throw new AssertionError(what + " was not reported as an error");
        } catch (IOException expected) {
            // reported, not read as empty or claimed done
        }
    }

    /** A converter whose feed (from `failFeed`) or finish fails as the native side reports it: null. */
    private static DatasetStore.Hex converter(int failFeed, boolean failFinish) {
        return new DatasetStore.Hex() {
            int feeds;
            @Override public void begin() {}
            @Override public byte[] feed(byte[] chunk, int len, boolean segmentEnd) {
                if (++feeds >= failFeed) return null;
                return bytes((feeds == 1 ? "#typing-logs/2026-12-10.ndjson\n" : "") + "{\"v\":1}\n");
            }
            @Override public byte[] finish(String app) {
                return failFinish ? null : bytes("#!summary\n{\"days\":[\"typing-logs/2026-12-10.ndjson\"]}\n");
            }
        };
    }

    @Test
    public void aFailedHexConversionFailsTheExportInsteadOfClaimingSuccess() throws Exception {
        DatasetStore s = store(1 << 20, 1 << 20);
        s.accept(1);
        assertTrue(s.append(1, bytes("{\"synthetic\":1}\n")));
        assertEquals(1, s.exportHex(new ByteArrayOutputStream(), converter(Integer.MAX_VALUE, false), "x")
                .getJSONArray("days").length());
        expectIo("a conversion that failed on its first lines",
                () -> s.exportHex(new ByteArrayOutputStream(), converter(1, false), "x"));
        expectIo("a conversion that never finished",
                () -> s.exportHex(new ByteArrayOutputStream(), converter(Integer.MAX_VALUE, true), "x"));
    }

    @Test
    public void unusableStorageIsReportedNeverReadAsEmpty() throws Exception {
        // A write error is counted once storage is usable again.
        File obstructed = tmp.newFile("not-a-directory");
        DatasetStore w = new DatasetStore(obstructed, 1 << 20, 1 << 20, HEADER);
        w.accept(1);
        expectIo("append", () -> w.append(1, bytes("{\"a\":1}\n{\"b\":2}\n")));
        expectIo("stats while the path is obstructed", w::stats);
        assertTrue(obstructed.delete());
        DatasetStore.Stats st = w.stats();
        assertEquals(1, st.writeErrors());
        assertEquals(2, st.lostLines());

        // One that cannot be listed is neither cleared nor exported as empty.
        DatasetStore s = store(1 << 20, 1 << 20);
        s.accept(1);
        assertTrue(s.append(1, bytes("{\"synthetic\":1}\n")));
        File dir = tmp.getRoot().toPath().resolve("dataset").toFile();
        assertTrue(dir.setReadable(false, false));
        try {
            assumeTrue("listing is denied for this user", dir.listFiles() == null);
            expectIo("clear", s::clear);
            expectIo("stats", s::stats);
            expectIo("export", () -> export(s));
        } finally {
            assertTrue(dir.setReadable(true, false));
        }
        assertTrue(export(s).contains("{\"synthetic\":1}"));
    }
}
