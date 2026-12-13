package supply.notes.devkeyboard;

import android.util.SparseArray;
import android.view.InputDevice;
import android.view.MotionEvent;

/**
 * Packs one {@link MotionEvent} for {@link NativeCore#motion}: one native call
 * per event whatever its pointer and history counts (see the Rust
 * {@code MotionInput::from_packed} for the layout). The gesture logic uses
 * each pointer's own position; contact axes and batched history are only
 * packed while the personal dataset is recording. An axis the device does
 * not report is NaN (missing), never a default. One buffer is reused and
 * grows only; no allocation per event once it fits.
 */
final class MotionPacker {
    /** Must match {@code MotionInput::STRIDE} and {@code MAX_PER_POINTER}. */
    static final int STRIDE = 13;
    static final int MAX_PER_POINTER = 64;
    private static final int[] AXES = {
        MotionEvent.AXIS_PRESSURE, MotionEvent.AXIS_SIZE, MotionEvent.AXIS_TOUCH_MAJOR,
        MotionEvent.AXIS_TOUCH_MINOR, MotionEvent.AXIS_TOOL_MAJOR, MotionEvent.AXIS_TOOL_MINOR,
        MotionEvent.AXIS_ORIENTATION,
    };

    private float[] buf = new float[STRIDE * 4];
    /** Per device id: which of {@link #AXES} it reports for touchscreen input. */
    private final SparseArray<boolean[]> reported = new SparseArray<>();
    int pointers;
    int perPointer;
    /** Batched history samples per pointer left out of this event (beyond the bound). */
    int dropped;

    float[] buffer() {
        return buf;
    }

    /** Fill the buffer from `e`; `detail`: contact axes and batched history. */
    void pack(MotionEvent e, boolean detail) {
        pack(e, detail, false);
    }

    /**
     * As {@link #pack(MotionEvent, boolean)}; `positions`: batched history
     * positions and times even without `detail` (a swipe's path), still with
     * no contact axes or tool type.
     */
    void pack(MotionEvent e, boolean detail, boolean positions) {
        int n = e.getPointerCount();
        int history = detail || positions ? e.getHistorySize() : 0;
        int kept = Math.min(history, MAX_PER_POINTER - 1);
        int skip = history - kept; // the oldest batched samples beyond the bound
        pointers = n;
        perPointer = kept + 1;
        dropped = skip;
        int need = n * perPointer * STRIDE;
        if (buf.length < need) buf = new float[Math.max(need, buf.length * 2)];
        boolean[] axes = detail ? reported(e) : null;
        long t = e.getEventTime();
        int o = 0;
        for (int p = 0; p < n; p++) {
            float id = e.getPointerId(p);
            float tool = detail ? e.getToolType(p) : Float.NaN;
            for (int h = skip; h < history; h++) {
                buf[o] = id;
                buf[o + 1] = e.getHistoricalEventTime(h) - t;
                buf[o + 2] = e.getHistoricalX(p, h);
                buf[o + 3] = e.getHistoricalY(p, h);
                for (int a = 0; a < AXES.length; a++) {
                    buf[o + 4 + a] = axes != null && axes[a] ? e.getHistoricalAxisValue(AXES[a], p, h) : Float.NaN;
                }
                buf[o + 11] = tool;
                buf[o + 12] = 1;
                o += STRIDE;
            }
            buf[o] = id;
            buf[o + 1] = 0;
            buf[o + 2] = e.getX(p);
            buf[o + 3] = e.getY(p);
            for (int a = 0; a < AXES.length; a++) {
                buf[o + 4 + a] = axes != null && axes[a] ? e.getAxisValue(AXES[a], p) : Float.NaN;
            }
            buf[o + 11] = tool;
            buf[o + 12] = 0;
            o += STRIDE;
        }
    }

    private boolean[] reported(MotionEvent e) {
        int id = e.getDeviceId();
        boolean[] r = reported.get(id);
        if (r == null) {
            r = new boolean[AXES.length];
            InputDevice d = e.getDevice();
            for (int a = 0; a < AXES.length; a++) {
                r[a] = d != null && d.getMotionRange(AXES[a], e.getSource()) != null;
            }
            reported.put(id, r);
        }
        return r;
    }
}
