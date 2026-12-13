package supply.notes.devkeyboard;

/**
 * TalkBack lift-to-type: a double tap on the key that was just lift-typed is
 * the user's habitual confirmation, not a second key press.
 */
final class LiftConfirmation {
    static final long WINDOW_MS = 2000;
    private int key = Integer.MIN_VALUE;
    private long at;

    /** `key` was typed by lifting the exploring finger. */
    void lifted(int key, long now) {
        this.key = key;
        this.at = now;
    }

    /** True if an accessibility click on `key` is that confirmation (consumed once). */
    boolean swallowClick(int key, long now) {
        boolean swallow = key == this.key && now - at < WINDOW_MS;
        this.key = Integer.MIN_VALUE;
        return swallow;
    }

    /** Context boundary: new editor, layout/geometry change, keyboard hidden. */
    void reset() {
        key = Integer.MIN_VALUE;
    }
}
