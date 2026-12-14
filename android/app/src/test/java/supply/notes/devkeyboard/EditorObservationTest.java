package supply.notes.devkeyboard;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import org.junit.Test;

public class EditorObservationTest {

    @Test
    public void browserWindowMustIncludeTheStartOfTheAddress() {
        String url = "https://m.youtube.com/watch?v=ABC_d3FZ-01&pp=demo%3D%3D";
        int n = url.length();
        assertEquals(url, EditorObservation.address(url, 0, 0, n, -1, -1));
        assertEquals(url, EditorObservation.address(url, -1, 0, n, n, 0));
        assertEquals(url, EditorObservation.address(url, -1, 18, 18, 18, 18));
        assertNull(EditorObservation.address(url, 4, 0, n, 0, n));
        assertNull(EditorObservation.address(url, -1, 0, n, 4, n + 4));
        assertNull(EditorObservation.address(url, -1, 0, n, 0, n + 1));
        assertNull(EditorObservation.address(url, -1, -1, -1, -1, -1));
        assertNull(EditorObservation.address(url, -1, 0, n + 1, 0, n + 1));
    }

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
