package supply.notes.devkeyboard;

import android.text.InputType;
import org.json.JSONObject;
import org.junit.Test;
import static org.junit.Assert.*;

public class VoiceContextTest {
    private JSONObject metadata(int type, int options, String profile) throws Exception {
        return new JSONObject(VoiceContext.snapshot(type, options, "org.example.editor", profile));
    }
    @Test public void protectedFieldsAndMalformedAppNamesCannotBecomePromptText() throws Exception {
        assertEquals(0, metadata(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD, 0, "prose").length());
        assertEquals(0, metadata(InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_VARIATION_PASSWORD, 0, "prose").length());
        for (String app : new String[] {"app\" injected", "org..example", "x".repeat(256), "org.example\ncommand"}) {
            JSONObject value = new JSONObject(VoiceContext.snapshot(InputType.TYPE_CLASS_TEXT, 0, app, "not a profile"));
            assertEquals("", value.getString("app"));
            assertEquals("prose", value.getString("profile"));
        }
    }
}
