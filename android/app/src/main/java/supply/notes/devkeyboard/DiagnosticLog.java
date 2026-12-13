package supply.notes.devkeyboard;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import java.util.ArrayDeque;

/** Content-free, bounded diagnostic state. Never accepts text, packages or error messages. */
final class DiagnosticLog {
    enum Event { SERVICE_CREATED, EDITOR_STARTED, EDITOR_FLAGS, VIEW_SHOWN, VIEW_HIDDEN, SESSION_RESET,
        EDIT_DROPPED, GUARDED_EDIT_REJECTED, MALFORMED_EFFECT,
        VOICE_INSERT_OBSERVED, VOICE_INSERT_RESULT, RECORDING_FAILED }
    enum Stage { TRANSCRIPTION, CLEANUP }
    enum Outcome { COMPLETE, FAILED }
    private record Entry(long atMs, Event event, long[] values) {}
    private final ArrayDeque<Entry> events = new ArrayDeque<>();
    private final JSONObject voice = new JSONObject();

    synchronized void record(long atMs, Event event, long... values) {
        if (values.length > 4) throw new IllegalArgumentException("Too many diagnostic values");
        if (events.size() == 64) events.removeFirst();
        events.addLast(new Entry(atMs, event, values.clone()));
    }

    synchronized void voice(long atMs, Stage stage, Outcome outcome, long total) throws JSONException {
        voice.put(stage.name(), new JSONObject().put("at_ms", atMs).put("outcome", outcome.name()).put("total_ms", total));
    }


    synchronized JSONObject snapshot() throws JSONException {
        JSONArray entries = new JSONArray();
        for (Entry e : events) {
            JSONArray values = new JSONArray();
            for (long v : e.values()) values.put(v);
            entries.put(new JSONObject().put("at_ms", e.atMs()).put("event", e.event().name()).put("values", values));
        }
        return new JSONObject().put("events", entries).put("voice", new JSONObject(voice.toString()));
    }

    synchronized void clear() { events.clear(); for (Stage s : Stage.values()) voice.remove(s.name()); }
    synchronized void clearVoice() { for (Stage s : Stage.values()) voice.remove(s.name()); }
}
