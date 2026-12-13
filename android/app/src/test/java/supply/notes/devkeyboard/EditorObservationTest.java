package supply.notes.devkeyboard;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import org.junit.Test;

/**
 * A replaced session (after an internal error) must adopt the editor as it
 * is now (review C1): the current selection and text around it, not the
 * selection/text the field had when it opened.
 */
public class EditorObservationTest {

    @Test
    public void aReplacedSessionAdoptsTheEditorAsItIsNow() {
        EditorObservation read = EditorObservation.fromSurrounding("typed since opening", 0, 19, 19);
        EditorObservation now = EditorObservation.current(true, read, 19, 19);
        assertEquals(19, now.selStart);
        assertEquals("typed since opening", now.before);
        // No usable read: the last reported selection, text unknown.
        EditorObservation noRead = EditorObservation.current(true, null, 42, 45);
        assertEquals(42, noRead.selStart);
        assertEquals(45, noRead.selEnd);
        assertNull(noRead.before);
        // Password/raw editors never send text.
        EditorObservation pw = EditorObservation.current(false, read, 7, 7);
        assertEquals(7, pw.selStart);
        assertNull(pw.before);
        assertNull(pw.after);
    }
}
