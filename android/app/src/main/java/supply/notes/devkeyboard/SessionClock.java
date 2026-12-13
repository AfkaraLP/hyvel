package supply.notes.devkeyboard;

import android.os.SystemClock;

/**
 * The one clock for times passed to the session: {@code elapsedRealtime},
 * which keeps counting in deep sleep, so clipboard expiry and tap timing
 * share a time base. Input events carry {@code uptimeMillis} timestamps and
 * are converted.
 */
final class SessionClock {
    private SessionClock() {}

    static long now() { return SystemClock.elapsedRealtime(); }

    /** An input event's uptime timestamp on the session clock. */
    static long ofEvent(long eventUptimeMs) {
        return eventUptimeMs + (SystemClock.elapsedRealtime() - SystemClock.uptimeMillis());
    }
}
