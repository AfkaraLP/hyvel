package supply.notes.devkeyboard;

import java.util.concurrent.Executor;
import java.util.function.BinaryOperator;
import java.util.function.Consumer;
import java.util.function.Supplier;

/**
 * Recents keep the hyvel-ui/recent_emoji encoding (U+0001-joined); search and tone choices are
 * never stored. Ordering, duplicates and the bound are native policy ({@code merge}: newest, older).
 */
final class EmojiHistory {
    private final Supplier<String> read;
    private final Consumer<String> write;
    private final Executor worker;
    private final BinaryOperator<String> merge;
    private String recent = "";
    private boolean saveScheduled;
    private boolean loaded; // worker only

    EmojiHistory(Supplier<String> read, Consumer<String> write, Executor worker, BinaryOperator<String> merge) {
        this.read = read;
        this.write = write;
        this.worker = worker;
        this.merge = merge;
    }

    /** Worker only. Loading does not rewrite older recents or remove unavailable glyphs. */
    void load() {
        if (loaded) return;
        String stored = read.get();
        synchronized (this) { // keeps an insertion made before the initial read completed
            recent = merged(recent, stored == null ? "" : stored);
        }
        loaded = true;
    }

    synchronized String snapshot() { return recent; }

    /** Called only after an explicit emoji insertion; private picks change nothing. */
    synchronized void record(String emoji, boolean privateContext) {
        if (privateContext || emoji.isEmpty()) return;
        recent = merged(emoji, recent);
        if (saveScheduled) return;
        saveScheduled = true;
        worker.execute(() -> {
            load();
            String encoded;
            synchronized (this) {
                encoded = recent;
                saveScheduled = false;
            }
            write.accept(encoded);
        });
    }

    private String merged(String newest, String older) {
        String joined = merge.apply(newest, older);
        return joined == null ? "" : joined;
    }
}
