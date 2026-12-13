package supply.notes.devkeyboard;

import android.util.Log;

import java.util.Arrays;

/**
 * Bounded latency samples, logged as percentiles under the HyvelPerf tag.
 * No sample contains typed text.
 */
final class Perf {
    static final Samples input = new Samples("input_to_effects_ms");
    static final Samples handler = new Samples("touch_handler_us");
    static final Samples snapshot = new Samples("snapshot_refresh_us");
    static final Samples draw = new Samples("draw_us");
    static final Samples contextRead = new Samples("context_read_ipc_us");
    static final Samples suggest = new Samples("suggest_worker_us");
    static final Samples clipboard = new Samples("clipboard_first_draw_us");

    private Perf() {}

    private static Samples[] all() { return new Samples[] {input, handler, snapshot, draw, contextRead, suggest, clipboard}; }

    static org.json.JSONObject summary() throws org.json.JSONException {
        org.json.JSONObject result = new org.json.JSONObject();
        for (Samples s : all()) result.put(s.name, s.summary());
        return result;
    }

    static void reset() { for (Samples s : all()) s.reset(); }

    static void dump() {
        for (Samples s : all()) s.log();
    }

    static final class Samples {
        private final String name;
        private final long[] ring = new long[512];
        private long n;

        Samples(String name) {
            this.name = name;
        }

        synchronized void add(long v) {
            if (v < 0) return;
            ring[(int) (n % ring.length)] = v;
            n++;
        }

        synchronized org.json.JSONObject summary() throws org.json.JSONException {
            int len = (int) Math.min(n, ring.length);
            org.json.JSONObject result = new org.json.JSONObject().put("total_samples", n).put("window_samples", len);
            if (len == 0) return result;
            long[] a = Arrays.copyOf(ring, len);
            Arrays.sort(a);
            return result.put("p50", a[len / 2]).put("p95", a[(int) (len * 0.95)])
                    .put("p99", a[Math.min(len - 1, (int) (len * 0.99))]).put("max", a[len - 1]);
        }

        synchronized void log() {
            int len = (int) Math.min(n, ring.length);
            if (len == 0) return;
            long[] a = Arrays.copyOf(ring, len);
            Arrays.sort(a);
            Log.i("HyvelPerf", name + " n=" + len + " p50=" + a[len / 2] + " p95=" + a[(int) (len * 0.95)]
                    + " p99=" + a[Math.min(len - 1, (int) (len * 0.99))] + " max=" + a[len - 1]);
        }

        synchronized void reset() {
            n = 0;
        }
    }
}
