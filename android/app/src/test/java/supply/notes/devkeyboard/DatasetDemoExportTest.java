package supply.notes.devkeyboard;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;
import static org.junit.Assume.assumeTrue;

import org.json.JSONObject;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Arrays;

/**
 * The agent-log demonstration export, produced the way the phone produces
 * it: the core's synthetic demo records (crates/core/src/tests/agent_log.rs)
 * stored by the real {@link DatasetStore} in segments, then exported with
 * the core's reading view through the real JNI functions, loaded from a
 * host build of the native library. Runs only when `HYVEL_HOST_NATIVE`
 * names that build (`mise run dataset:demo`); writes `HYVEL_DEMO_EXPORT`.
 */
public class DatasetDemoExportTest {
    @Rule public TemporaryFolder tmp = new TemporaryFolder();

    /** Explicitly synthetic device facts (no real phone). */
    private static final DatasetStore.Header HEADER = epoch -> new JSONObject().put("type", "segment")
            .put("schema", DatasetRecorder.SCHEMA).put("schema_version", DatasetRecorder.SCHEMA_VERSION)
            .put("epoch", epoch).put("created_wall_ms", 1_795_000_000_000L).put("created_elapsed_ms", 990_000L)
            .put("app", new JSONObject().put("version", "synthetic").put("version_code", 0))
            .put("device", new JSONObject().put("manufacturer", "synthetic").put("model", "demo")
                    .put("android_api", 36))
            .put("display", new JSONObject().put("density", 2.5).put("density_dpi", 400).put("xdpi", 400.0)
                    .put("ydpi", 400.0).put("width_px", 1028).put("height_px", 2200).put("refresh_hz", 60.0))
            .put("input_devices", new org.json.JSONArray().put(new JSONObject().put("id", 3).put("axes",
                    new JSONObject().put("pressure", new JSONObject().put("min", 0).put("max", 1).put("flat", 0)
                            .put("fuzz", 0).put("resolution", 0)).put("size", JSONObject.NULL)
                            .put("touch_major", new JSONObject().put("min", 0).put("max", 255).put("flat", 0)
                                    .put("fuzz", 0).put("resolution", 0))
                            .put("touch_minor", new JSONObject().put("min", 0).put("max", 255).put("flat", 0)
                                    .put("fuzz", 0).put("resolution", 0))
                            .put("tool_major", JSONObject.NULL).put("tool_minor", JSONObject.NULL)
                            .put("orientation", new JSONObject().put("min", -1.57).put("max", 1.57).put("flat", 0)
                                    .put("fuzz", 0).put("resolution", 0)))))
            .toString();

    @Test
    public void theDemoSessionExportsWithItsReadingView() throws Exception {
        String lib = System.getenv("HYVEL_HOST_NATIVE");
        assumeTrue("set HYVEL_HOST_NATIVE (mise run dataset:demo)", lib != null && !lib.isEmpty());
        byte[] records;
        try (InputStream in = getClass().getResourceAsStream("/agent-log-demo-records.jsonl")) {
            records = in.readAllBytes();
        }
        String[] lines = new String(records, StandardCharsets.UTF_8).split("\n");
        // Three batches, as the worker would drain them, in segments of
        // about a third of the records each.
        DatasetStore s = new DatasetStore(tmp.newFolder("dataset"), DatasetStore.MAX_TOTAL_BYTES,
                records.length / 3 + 4096, HEADER);
        s.accept(1);
        int third = lines.length / 3;
        for (int[] r : new int[][] {{0, third}, {third, 2 * third}, {2 * third, lines.length}}) {
            assertTrue(s.append(1, (String.join("\n", Arrays.copyOfRange(lines, r[0], r[1])) + "\n")
                    .getBytes(StandardCharsets.UTF_8)));
        }
        String out = System.getenv("HYVEL_DEMO_EXPORT");
        File file = out == null || out.isEmpty() ? tmp.newFile("demo-export.jsonl") : new File(out);
        file.getAbsoluteFile().getParentFile().mkdirs();
        try (OutputStream o = new FileOutputStream(file)) {
            s.export(o, DatasetRecorder.exportLine(new JSONObject().put("version", "synthetic"),
                    1_795_000_200_000L, 1_190_000L), DatasetRecorder.NATIVE_READING);
        }
        String text = new String(Files.readAllBytes(file.toPath()), StandardCharsets.UTF_8);
        String[] got = text.split("\n");
        assertEquals("export", new JSONObject(got[0]).getString("type"));
        assertEquals("guide", new JSONObject(got[1]).getString("type"));
        assertTrue(text.contains("\"type\":\"passage\""));
        assertEquals(got.length - 1, new JSONObject(got[got.length - 1]).getLong("lines"));
        assertFalse("the password field's text", text.contains("hunter"));

        // "Export for hex", beside it: hex's typing logs, scorecard and words file.
        File zip = new File(file.getAbsoluteFile().getParentFile(), file.getName().replaceFirst("\\.jsonl$", "")
                + "-for-hex.zip");
        JSONObject summary;
        try (OutputStream o = new FileOutputStream(zip)) {
            summary = s.exportHex(o, DatasetRecorder.NATIVE_HEX, "synthetic");
        }
        java.util.Map<String, String> entries = new java.util.TreeMap<>();
        try (java.util.zip.ZipInputStream in = new java.util.zip.ZipInputStream(new java.io.FileInputStream(zip))) {
            for (java.util.zip.ZipEntry e; (e = in.getNextEntry()) != null; ) {
                entries.put(e.getName(), new String(in.readAllBytes(), StandardCharsets.UTF_8));
            }
        }
        String day = summary.getJSONArray("days").getString(0);
        assertEquals(java.util.Set.of(day, "typing-replay-scorecard.json", "hex-words.hexwords"), entries.keySet());
        assertTrue(day.matches("typing-logs/\\d{4}-\\d\\d-\\d\\d\\.ndjson"));
        for (String line : entries.get(day).split("\n")) assertEquals(1, new JSONObject(line).getInt("v"));
        assertTrue(entries.get(day).contains("\"type\":\"session_start\""));
        assertFalse("the password field's text", String.join("", entries.values()).contains("hunter"));
        assertEquals("typing_replay_scorecard",
                new JSONObject(entries.get("typing-replay-scorecard.json")).getString("kind"));
        assertEquals("hex.words", new JSONObject(entries.get("hex-words.hexwords")).getString("format"));
    }
}
