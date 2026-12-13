package supply.notes.devkeyboard;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

/**
 * A TalkBack double tap after lifting confirms the key once. The window belongs to one
 * editor, layout and showing of the keyboard. KeyboardService/KeyboardView
 * call reset() at those boundaries.
 */
public class LiftConfirmationTest {
    @Test
    public void aDoubleTapAfterLiftingConfirmsOnceAndAnythingElseIsAKeyPress() {
        LiftConfirmation c = new LiftConfirmation();
        c.lifted(7, 1000);
        assertTrue(c.swallowClick(7, 1600));
        assertFalse("only one confirmation per lift", c.swallowClick(7, 1700));
        c.lifted(7, 1000);
        c.reset(); // the user moved to another field within the window
        assertFalse(c.swallowClick(7, 1500));
        c.lifted(7, 1000);
        assertFalse(c.swallowClick(8, 1100));
        c.lifted(7, 1000);
        assertFalse(c.swallowClick(7, 1000 + LiftConfirmation.WINDOW_MS));
    }
}
