package supply.notes.devkeyboard;

import static org.junit.Assert.assertEquals;

import org.junit.Test;

import java.util.ArrayDeque;
import java.util.Queue;

/**
 * Recent emoji on disk: a pick in a private field is never remembered, and a pick before the
 * stored list was read joins it instead of replacing it. The merge order itself is native
 * (crates/core/src/tests/emoji.rs); here it is a plain prepend.
 */
public class EmojiHistoryTest {
    private String stored = "👍🏽\u0001🐈";

    private EmojiHistory history(Queue<Runnable> worker) {
        return new EmojiHistory(() -> stored, value -> stored = value, worker::add, (newest, older) ->
                newest.isEmpty() ? older : older.isEmpty() ? newest : newest + "\u0001" + older);
    }

    @Test
    public void privatePicksAreNeverRememberedAndAnEarlyPickJoinsTheStoredList() {
        Queue<Runnable> worker = new ArrayDeque<>();
        EmojiHistory history = history(worker);
        history.record("👩🏽‍💻", false); // before the stored list is read
        history.record("🫥", true);
        for (Runnable task; (task = worker.poll()) != null;) task.run();
        assertEquals("👩🏽‍💻\u0001👍🏽\u0001🐈", stored);
        EmojiHistory reopened = history(worker);
        reopened.load();
        assertEquals("👩🏽‍💻\u0001👍🏽\u0001🐈", reopened.snapshot());
    }
}
