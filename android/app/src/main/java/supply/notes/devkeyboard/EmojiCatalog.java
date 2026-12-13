package supply.notes.devkeyboard;

import android.content.Context;
import android.content.res.AssetManager;
import android.graphics.Paint;
import android.os.Handler;
import android.os.Looper;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.IOException;
import java.lang.ref.WeakReference;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.Future;
import java.util.concurrent.ScheduledThreadPoolExecutor;

/**
 * The process's immutable view of the native emoji catalogue and its single worker; no IME/view
 * context is retained. crates/core/src/emoji.rs owns parsing, validation, normalization, ranking,
 * FE0F-insensitive lookup and glyph filtering; this owns the asset bytes, the font's glyph support,
 * scheduling, cancellation and latest-owner delivery. Entries are decoded once; queries map native
 * indices back to the same Entry objects, so unchanged results compare equal and never rebind the grid.
 */
final class EmojiCatalog {
    static final class Entry {
        final String emoji, name, swedishName;
        /** Null for a base; otherwise the base whose chooser lists this variant. */
        final Entry base;
        /** Unicode sequences, never synthesized by inserting modifiers into a string. */
        final List<Entry> variants = new ArrayList<>();

        private Entry(JSONObject row, Entry base) throws Exception {
            emoji = row.getString("e");
            name = row.getString("n");
            swedishName = row.getString("sv");
            this.base = base;
        }

        String displayName(boolean swedish) { return swedish && !swedishName.isEmpty() ? swedishName : name; }
        /** The base whose chooser this entry belongs to. */
        Entry root() { return base == null ? this : base; }
    }

    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static ScheduledThreadPoolExecutor worker;
    private static AssetManager assets;
    static EmojiHistory history;
    // Worker only. A failure of the immutable packaged data is also cached.
    private static boolean initialized;
    private static EmojiCatalog shared;

    private final long id;
    private final Entry[] entries;
    private final Map<String, List<Entry>> byCategory = new LinkedHashMap<>();

    /**
     * The caller cancels its previous request before asking again or retiring. Cancelled queued tasks
     * are removed, bounding queued work by live pickers rather than typed characters.
     */
    static synchronized Request request(Context context, String query, String category, boolean recents,
            EmojiPicker picker) {
        if (worker == null) {
            Context app = context.getApplicationContext();
            assets = app.getAssets();
            worker = new ScheduledThreadPoolExecutor(1, runnable -> {
                Thread thread = new Thread(runnable, "hyvel-emoji");
                thread.setDaemon(true);
                return thread;
            });
            worker.setRemoveOnCancelPolicy(true);
            history = new EmojiHistory(
                    () -> app.getSharedPreferences("hyvel-ui", Context.MODE_PRIVATE).getString("recent_emoji", ""),
                    value -> app.getSharedPreferences("hyvel-ui", Context.MODE_PRIVATE).edit()
                            .putString("recent_emoji", value).apply(),
                    worker, (newest, older) -> NativeCore.read("emoji_recent_merge", "newest", newest, "older", older));
        }
        Request request = new Request(picker);
        request.future = worker.submit(() -> {
            if (request.cancelled) return;
            if (!initialized) {
                try {
                    history.load();
                    shared = load(AppData.readAll(assets.open("emoji.tsv")));
                } catch (Exception ignored) {
                    // No query or editor contents in logs. The picker displays an error state.
                }
                initialized = true;
            }
            if (request.cancelled) return;
            EmojiCatalog catalog = shared;
            List<Entry> results = catalog == null ? List.of() : !query.trim().isEmpty() ? catalog.search(query)
                    : recents ? catalog.recent() : catalog.category(category);
            MAIN.post(() -> {
                EmojiPicker target = request.get();
                if (!request.cancelled && target != null) target.loaded(catalog, results);
            });
        });
        return request;
    }

    /** Delivery is weak: a retired picker is never kept alive or called. */
    static final class Request extends WeakReference<EmojiPicker> {
        private volatile boolean cancelled;
        private Future<?> future;

        private Request(EmojiPicker picker) { super(picker); }

        /** A running initial load continues for the next picker; only its delivery is suppressed. */
        void cancel() {
            cancelled = true;
            clear();
            future.cancel(false);
        }
    }

    /** Worker only: one native parse, one batched font-support mask, one native filter; bad data fails whole. */
    private static EmojiCatalog load(byte[] tsv) throws Exception {
        JSONObject loaded = answer(NativeCore.emojiLoad(tsv));
        long id = loaded.optLong("id");
        try {
            JSONArray sequences = loaded.getJSONArray("sequences");
            boolean[] supported = new boolean[sequences.length()];
            Paint font = new Paint();
            for (int i = 0; i < supported.length; i++) supported[i] = font.hasGlyph(sequences.getString(i));
            JSONObject filtered = answer(NativeCore.emojiFilter(id, supported)); // retires the loaded id
            id = filtered.optLong("id");
            return new EmojiCatalog(id, filtered);
        } catch (Exception e) {
            NativeCore.ask("emoji_release", "catalog", id); // a retired id is ignored
            throw e;
        }
    }

    private static JSONObject answer(String json) throws Exception {
        JSONObject answer = new JSONObject(json);
        if (!answer.optBoolean("ok")) throw new IOException(answer.optString("error", "Emoji catalogue failed"));
        return answer;
    }

    /** {@code {"entries":[{"e","n","sv","b"}],"categories":[{"name","entries":[…]}]}}. */
    private EmojiCatalog(long id, JSONObject filtered) throws Exception {
        this.id = id;
        JSONArray rows = filtered.getJSONArray("entries");
        entries = new Entry[rows.length()];
        for (int i = 0; i < entries.length; i++) {
            int b = rows.getJSONObject(i).getInt("b");
            // Bases precede their variants; a variant never has variants.
            if (b >= i || b >= 0 && entries[b].base != null) throw new IOException("Invalid emoji base");
            entries[i] = new Entry(rows.getJSONObject(i), b < 0 ? null : entries[b]);
            if (b >= 0) entries[b].variants.add(entries[i]);
        }
        JSONArray groups = filtered.getJSONArray("categories");
        for (int i = 0; i < groups.length(); i++) {
            JSONArray members = groups.getJSONObject(i).getJSONArray("entries");
            List<Entry> list = new ArrayList<>(members.length());
            for (int j = 0; j < members.length(); j++) list.add(entries[members.getInt(j)]); // out of range fails
            byCategory.put(groups.getJSONObject(i).getString("name"), list);
        }
    }

    Set<String> categories() { return byCategory.keySet(); }
    List<Entry> category(String name) { return byCategory.getOrDefault(name, List.of()); }

    /** Worker only. Ranked bases for the query (native AND word-prefix English/Swedish search). */
    private List<Entry> search(String query) {
        return found(NativeCore.ask("emoji_search", "catalog", id, "query", query, "limit", 120));
    }

    /** Bounded (at most the recent-list size): stored recents present in this catalogue, in order. */
    List<Entry> recent() {
        String joined = history.snapshot();
        return joined.isEmpty() ? List.of() : found(NativeCore.ask("emoji_recent", "catalog", id, "recent", joined));
    }

    private List<Entry> found(JSONObject answer) {
        JSONArray found = answer.optJSONArray("found");
        List<Entry> result = new ArrayList<>();
        for (int i = 0; found != null && i < found.length(); i++) {
            int index = found.optInt(i, -1);
            if (index >= 0 && index < entries.length) result.add(entries[index]);
        }
        return result;
    }
}
