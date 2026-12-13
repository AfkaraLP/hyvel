package supply.notes.devkeyboard;

import android.text.InputType;
import android.view.inputmethod.EditorInfo;

/** Metadata only. Never reads an InputConnection, hint, label, URL or surrounding text. */
final class VoiceContext {
    static String capture(EditorInfo info, String profile) {
        return info == null ? "{}" : snapshot(info.inputType, info.imeOptions, info.packageName, profile);
    }
    static String snapshot(int type, int options, String app, String profile) {
        int cls = type & InputType.TYPE_MASK_CLASS;
        int variation = type & InputType.TYPE_MASK_VARIATION;
        if ((cls == InputType.TYPE_CLASS_TEXT && (variation == InputType.TYPE_TEXT_VARIATION_PASSWORD
                || variation == InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD
                || variation == InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD))
                || (cls == InputType.TYPE_CLASS_NUMBER && variation == InputType.TYPE_NUMBER_VARIATION_PASSWORD)) return "{}";
        String field = "text";
        if (cls == InputType.TYPE_CLASS_NUMBER || cls == InputType.TYPE_CLASS_PHONE
                || cls == InputType.TYPE_CLASS_DATETIME) field = "number";
        else if ("code".equals(profile)) field = "code";
        else if (variation == InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
                || variation == InputType.TYPE_TEXT_VARIATION_WEB_EMAIL_ADDRESS) field = "email";
        else if (variation == InputType.TYPE_TEXT_VARIATION_URI) field = "url";
        else if ((options & EditorInfo.IME_MASK_ACTION) == EditorInfo.IME_ACTION_SEARCH) field = "search";
        else if (variation == InputType.TYPE_TEXT_VARIATION_SHORT_MESSAGE
                || variation == InputType.TYPE_TEXT_VARIATION_LONG_MESSAGE) field = "message";
        String safeApp = app != null && app.length() <= 255
                && app.matches("[A-Za-z_][A-Za-z0-9_]*(\\.[A-Za-z_][A-Za-z0-9_]*)+") ? app : "";
        return "{\"app\":\"" + safeApp + "\",\"field\":\"" + field
                + "\",\"profile\":\"" + ("code".equals(profile) ? "code" : "prose") + "\"}";
    }
}
