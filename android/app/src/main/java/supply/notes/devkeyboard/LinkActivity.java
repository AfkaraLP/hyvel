package supply.notes.devkeyboard;

import android.app.Activity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.os.Bundle;
import android.view.View;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONObject;

/** Android Share and selected text. An incoming intent alone never writes the clipboard. */
public final class LinkActivity extends Activity {
    static final int LIMIT = 10_000;

    static JSONObject link(CharSequence text, boolean shared) {
        return text == null || text.length() > LIMIT ? new JSONObject()
                : NativeCore.ask("clean_link", "text", text.toString(), "shared", shared);
    }

    static boolean copy(Context context, String url) {
        try {
            context.getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("Link", url));
            if (Build.VERSION.SDK_INT < 33) Toast.makeText(context, "Link copied", Toast.LENGTH_SHORT).show();
            return true;
        } catch (SecurityException denied) {
            Toast.makeText(context, "Couldn’t copy link", Toast.LENGTH_SHORT).show();
            return false;
        }
    }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        Intent input = getIntent();
        boolean send = Intent.ACTION_SEND.equals(input.getAction());
        CharSequence text = null;
        if ("text/plain".equals(input.getType()) && (send || Intent.ACTION_PROCESS_TEXT.equals(input.getAction()))) {
            text = input.getCharSequenceExtra(send ? Intent.EXTRA_TEXT : Intent.EXTRA_PROCESS_TEXT);
        }
        JSONObject link = link(text, true);
        String clean = link.optString("clean");
        if (clean.isEmpty()) {
            Toast.makeText(this, "Share one web link at a time", Toast.LENGTH_SHORT).show();
            finish();
            return;
        }

        Theme t = Ui.theme(this);
        LinearLayout sheet = Ui.padded(this, 0, 16);
        sheet.addView(Ui.heading(this, t, "Clean link"));
        TextView url = Ui.body(this, t, clean);
        url.setTextDirection(View.TEXT_DIRECTION_LTR);
        url.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        ScrollView preview = new ScrollView(this);
        preview.addView(url);
        sheet.addView(preview, new LinearLayout.LayoutParams(-1, -2, 1));
        if (!link.isNull("embed")) {
            Ui.switchRow(this, t, sheet, "Chat preview", "Use sharing.sh for Discord, Slack or Telegram", false,
                    on -> url.setText(on ? link.optString("embed") : clean));
        }
        LinearLayout actions = Ui.row(this);
        actions.addView(Ui.button(this, t, "Share…", false, v -> {
            Intent out = new Intent(Intent.ACTION_SEND).setType("text/plain")
                    .putExtra(Intent.EXTRA_TEXT, url.getText().toString());
            startActivity(Intent.createChooser(out, null).putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS,
                    new ComponentName[]{getComponentName()}));
            finish();
        }), new LinearLayout.LayoutParams(0, -2, 1));
        actions.addView(new View(this), Ui.dp(this, 10), 1);
        actions.addView(Ui.button(this, t, "Copy link", true, v -> {
            if (copy(this, url.getText().toString())) finish();
        }), new LinearLayout.LayoutParams(0, -2, 1));
        sheet.addView(actions, Ui.margins(this, 0, 12, 0, 0));
        getWindow().setBackgroundDrawable(Ui.rounded(t.page, 0, Ui.dp(this, 24), 0));
        setFinishOnTouchOutside(true);
        setContentView(sheet);
    }
}
