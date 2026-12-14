package supply.notes.devkeyboard;

/**
 * What the core is told about the editor: an absolute selection plus the text
 * around it (null when unknown or not to be read). One place turns a
 * surrounding-text read into that, for the ordinary context read and for
 * re-establishing a replaced session (after an internal error), which must
 * adopt the editor as it is now, not as it was when the field opened.
 */
final class EditorObservation {
    final int selStart, selEnd;
    final String before, after;

    EditorObservation(int selStart, int selEnd, String before, String after) {
        this.selStart = selStart;
        this.selEnd = selEnd;
        this.before = before;
        this.after = after;
    }

    /**
     * From a surrounding-text read (`text` starting at absolute `offset`, with
     * the selection at `a..b` inside it); null when the read is unusable.
     */
    static EditorObservation fromSurrounding(CharSequence text, int offset, int a, int b) {
        if (text == null) return null;
        int s = Math.min(a, b), e = Math.max(a, b);
        if (s < 0 || e > text.length() || offset < 0) return null;
        return new EditorObservation(offset + s, offset + e, text.subSequence(0, s).toString(),
                text.subSequence(e, text.length()).toString());
    }

    /** Android may omit the window offset. Matching both selection endpoints
     * to the editor's absolute selection then places the window at zero. */
    static CharSequence address(CharSequence text, int offset, int a, int b, int reportedA, int reportedB) {
        int start = Math.min(a, b), end = Math.max(a, b);
        if (start < 0 || end > text.length()) return null;
        if (offset == 0) return text;
        return offset == -1 && start == Math.min(reportedA, reportedB)
                && end == Math.max(reportedA, reportedB) ? text : null;
    }

    /**
     * The editor now, for a new session: the surrounding-text read when it is
     * usable, else the last selection the editor reported (text unknown);
     * never text for password or raw editors.
     */
    static EditorObservation current(boolean textAllowed, EditorObservation read, int lastSelStart, int lastSelEnd) {
        if (textAllowed && read != null) return read;
        return new EditorObservation(Math.max(0, lastSelStart), Math.max(0, lastSelEnd), null, null);
    }
}
