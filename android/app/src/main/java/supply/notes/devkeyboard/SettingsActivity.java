package supply.notes.devkeyboard;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.os.Bundle;
import android.provider.Settings;
import android.text.InputType;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.TextView;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.function.Consumer;
import java.util.function.IntConsumer;
import java.util.function.IntFunction;

import org.json.JSONException;
import org.json.JSONObject;

/**
 * One settings screen. On a wide display the index stays beside the active
 * section. Only that section builds controls or asks for data.
 */
public final class SettingsActivity extends Activity {
    static final int REQ_MIC = 3, REQ_DATASET_EXPORT = 4, REQ_DATASET_HEX_EXPORT = 5;
    static final String DISCLOSURE =
            "Cloud voice input sends your recorded audio to the provider at the endpoint you configure, "
            + "after you stop recording. Surrounding typed text is never sent. API usage may be billed by the "
            + "provider (a ChatGPT subscription does not include API billing). Clean up additionally sends the "
            + "transcript and the app's field type for formatting, never nearby text or chat history. "
            + "Voice is unavailable in private mode and password fields.";

    /** The keyboard-size steps (Rust's `KEYBOARD_SIZES`), as Gboard named its heights. */
    private static final String[] SIZES = {"Extra short", "Short", "Mid-short", "Normal", "Mid-tall", "Tall", "Extra tall"};

    private enum Page {
        HOME("Hyvel"), TYPING("Typing"), LAYOUT("Layout"), FEEL("Key feel"), VOICE("Dictation"),
        CLIPS("Clipboard"), LOG("Typing log"), ABOUT("About"), THEME("Theme"), EDIT("Customize theme");
        final String title;
        Page(String title) { this.title = title; }
    }

    private Page page;
    private boolean wide, enabled = true;
    private UserSettings settings;
    private Theme theme;
    private LinearLayout root, detail, content, menu;
    private ScrollView index, scroll;
    private LocalKeyboard preview;
    private android.window.OnBackInvokedCallback back;
    private TextView status;
    private final Runnable clearStatus = () -> status("");

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        if (getActionBar() != null) getActionBar().hide();
        getWindow().setDecorFitsSystemWindows(false);
        settings = new UserSettings(new ConfigStore(this));
        AppData.get(this).ensureLoaded();
        android.content.res.Configuration config = getResources().getConfiguration();
        wide = config.screenWidthDp >= 680 && config.fontScale <= 1.3f;
        root = Ui.column(this);
        root.setFocusableInTouchMode(true);
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            android.graphics.Insets i = insets.getInsets(WindowInsets.Type.systemBars()
                    | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            v.setPadding(i.left, i.top, i.right, i.bottom);
            return insets;
        });
        LinearLayout panes = Ui.row(this);
        root.addView(panes, new LinearLayout.LayoutParams(-1, 0, 1));
        index = new ScrollView(this);
        index.addView(menu = Ui.padded(this, 12, 24));
        panes.addView(index, wide ? Ui.dp(this, 312) : -1, -1);
        detail = Ui.column(this);
        panes.addView(detail, new LinearLayout.LayoutParams(0, -1, 1));
        scroll = new ScrollView(this);
        scroll.addView(content = Ui.padded(this, 4, 24));
        detail.addView(scroll, new LinearLayout.LayoutParams(-1, 0, 1));
        theme = Theme.of(this, settings.get("theme"), settings.object("theme_custom"));
        status = Ui.text(this, theme, "", 14, false);
        status.setPadding(Ui.dp(this, 20), Ui.dp(this, 8), Ui.dp(this, 20), Ui.dp(this, 8));
        status.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        status.setVisibility(View.GONE);
        root.addView(status);
        setContentView(root);
        show(saved == null ? route(getIntent()) : Page.valueOf(saved.getString("section", "HOME")),
                saved == null ? 0 : saved.getInt("scroll"));
    }

    @Override protected void onSaveInstanceState(Bundle out) {
        super.onSaveInstanceState(out);
        out.putString("section", page.name());
        out.putInt("scroll", scroll.getScrollY());
    }

    private Page parent() {
        return switch (page) {
            case HOME -> null;
            case EDIT -> Page.THEME;
            case THEME -> Page.LAYOUT;
            default -> wide ? null : Page.HOME;
        };
    }

    @android.annotation.SuppressLint("GestureBackNavigation") // API 31/32; 33+ registers `back` for child sections.
    @Override
    public void onBackPressed() {
        if (parent() != null) show(parent(), 0);
        else super.onBackPressed();
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        show(route(intent), 0);
    }

    @Override
    protected void onResume() {
        super.onResume();
        InputMethodManager imm = getSystemService(InputMethodManager.class);
        boolean available = imm != null && imm.getEnabledInputMethodList().stream()
                .anyMatch(i -> i.getPackageName().equals(getPackageName()));
        boolean changed = enabled != available;
        enabled = available;
        if (settings.reloadIfChanged()) {
            theme = Theme.of(this, settings.get("theme"), settings.object("theme_custom"));
            rebuild();
        } else if (changed) rebuild();
    }

    @Override
    protected void onPause() {
        // A text field being edited stores what it shows (its focus-loss path).
        View focused = getCurrentFocus();
        if (focused != null) focused.clearFocus();
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        if (status != null) status.removeCallbacks(clearStatus);
        if (preview != null) preview.dispose();
        super.onDestroy();
    }

    private static Page route(Intent intent) {
        String s = intent.getStringExtra("page");
        if (s == null) return Page.HOME;
        if (s.startsWith("voice") || s.equals("cleanup-prompt")) return Page.VOICE;
        return switch (s) {
            case "dataset" -> Page.LOG;
            case "clipboard-settings" -> Page.CLIPS;
            case "theme" -> Page.THEME;
            default -> Page.HOME;
        };
    }

    void status(String s) {
        status.removeCallbacks(clearStatus);
        status.setText(s);
        status.setTextColor(s.startsWith("Not") ? theme.danger : theme.text);
        status.setVisibility(s.isEmpty() ? View.GONE : View.VISIBLE);
        if (!s.isEmpty()) status.postDelayed(clearStatus, 4000);
    }

    /** Store one setting; the page is rebuilt when `rebuild` (dependent rows appear or go). */
    private void set(String key, Object value, boolean rebuild) {
        String err = settings.set(key, value);
        if (err != null) status("Not saved: " + err);
        if (rebuild || err != null) rebuild();
    }

    void rebuild() {
        menu.removeAllViews(); // a setting changed a summary or the active palette
        show(page, scroll.getScrollY());
    }

    private void show(Page next, int y) {
        WindowInsetsController insets = getWindow().getInsetsController();
        if (next != page && getCurrentFocus() instanceof EditText) insets.hide(WindowInsets.Type.ime());
        int bars = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
        insets.setSystemBarsAppearance(theme.dark ? 0 : bars, bars);
        root.requestFocus(); // commit a focused text option before removing its view
        if (preview != null && next != Page.EDIT) {
            root.removeView(preview.view());
            preview.dispose();
            preview = null;
        }
        if (wide) highlight(page, false);
        page = wide && next == Page.HOME ? Page.TYPING : next;
        if (android.os.Build.VERSION.SDK_INT >= 33) {
            android.window.OnBackInvokedDispatcher d = getOnBackInvokedDispatcher();
            if (back != null) d.unregisterOnBackInvokedCallback(back);
            back = parent() == null ? null : this::onBackPressed;
            if (back != null) d.registerOnBackInvokedCallback(android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, back);
        }
        root.setBackgroundColor(theme.page);
        index.setVisibility(wide && page != Page.EDIT || page == Page.HOME ? View.VISIBLE : View.GONE);
        if (index.getVisibility() == View.VISIBLE && menu.getChildCount() == 0) overview();
        if (wide) highlight(page, true);
        content.removeAllViews();
        detail.setVisibility(page == Page.HOME ? View.GONE : View.VISIBLE);
        if (page == Page.HOME) return;
        if (detail.getChildCount() > 1) detail.removeViewAt(0);
        detail.addView(heading(page), 0);
        detail.setAccessibilityPaneTitle(page.title);
        LinearLayout c = card(content);
        switch (page) {
            case TYPING -> typing(c);
            case LAYOUT -> layout(c);
            case FEEL -> feedback(c);
            case VOICE -> dictation(c);
            case LOG -> DatasetPage.build(this, theme, c);
            case CLIPS -> clipboard(c);
            case ABOUT -> about(c);
            case THEME -> themes(c);
            case EDIT -> editor(c);
        }
        scroll.post(() -> scroll.scrollTo(0, y));
    }

    private LinearLayout heading(Page section) {
        LinearLayout bar = Ui.row(this);
        boolean up = section != Page.HOME && parent() != null;
        if (up) bar.addView(Ui.leading(Ui.action(this, "", 16, theme.text, "Back", v -> onBackPressed()),
                "back", theme.text));
        TextView title = Ui.heading(this, theme, section.title);
        title.setTextSize(section == Page.HOME ? 28 : 22);
        title.setPadding(Ui.dp(this, up ? 0 : section == Page.HOME ? 4 : 20), Ui.dp(this, 12), 0, Ui.dp(this, 12));
        bar.addView(title, new LinearLayout.LayoutParams(0, -2, 1));
        if (section == Page.HOME && enabled) bar.addView(Ui.action(this, "Choose keyboard", 14, theme.control,
                "Choose keyboard", v -> getSystemService(InputMethodManager.class).showInputMethodPicker()));
        return bar;
    }

    private LinearLayout card(LinearLayout into) {
        LinearLayout c = Ui.card(this, theme);
        into.addView(c);
        return c;
    }

    private void overview() {
        menu.addView(heading(Page.HOME));
        if (!enabled) {
            menu.addView(Ui.button(this, theme, "Turn on Hyvel", true,
                    v -> startActivity(new Intent(Settings.ACTION_INPUT_METHOD_SETTINGS))));
        } else {
            EditText test = new EditText(this);
            test.setHint("Try your keyboard");
            test.setHintTextColor(theme.textSecondary);
            test.setTextColor(theme.text);
            test.setBackground(Ui.rounded(theme.card, theme.cardStroke, Ui.dp(this, 14), Ui.dp(this, 1)));
            test.setPadding(Ui.dp(this, 16), 0, Ui.dp(this, 16), 0);
            test.setMinHeight(Ui.dp(this, 56));
            test.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
            test.setImeOptions(EditorInfo.IME_ACTION_DONE | EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
            test.setCompoundDrawablePadding(Ui.dp(this, 12));
            menu.addView(Ui.leading(test, "keyboard", theme.textSecondary));
        }
        menu.addView(Ui.section(this, theme, "Keyboard"));
        LinearLayout c = card(menu);
        String lang = switch (settings.get("language")) {
            case "en" -> "English";
            case "sv" -> "Swedish";
            default -> "English and Swedish";
        };
        link(c, Page.TYPING, "globe", lang + ", corrections and swipe");
        link(c, Page.LAYOUT, "grid", "Size, split and theme");
        link(c, Page.FEEL, "clock", "Sound, vibration and backspace");
        link(c, Page.VOICE, "mic", settings.bool("voice.enabled") ? "Cloud voice on" : "Cloud voice off");
        menu.addView(Ui.section(this, theme, "Your data"));
        c = card(menu);
        c.addView(Ui.navRow(this, theme, "book", "Your words", "Learned, preferred and blocked words",
                null, v -> startActivity(new Intent(this, VocabActivity.class))));
        link(c, Page.CLIPS, "clipboard", settings.bool("clipboard_history") ? "History on" : "History off");
        link(c, Page.LOG, "record", DatasetRecorder.get(this).enabled() ? "Recording enabled" : "Recording off");
        link(menu, Page.ABOUT, "info", "Licences and diagnostics");
    }

    private void link(LinearLayout card, Page to, String icon, String summary) {
        View row = Ui.navRow(this, theme, icon, to.title, summary, null, v -> show(to, 0));
        row.setTag(to);
        card.addView(row);
    }

    private void highlight(Page section, boolean selected) {
        View row = menu.findViewWithTag(section == Page.THEME ? Page.LAYOUT : section);
        if (row == null) return;
        row.setSelected(selected);
        row.setBackground(selected ? Ui.rounded(theme.cardStroke, 0, Ui.dp(this, 12), 0) : null);
    }

    private void toggle(LinearLayout card, String key, String title, String subtitle) {
        Ui.switchRow(this, theme, card, title, subtitle, settings.bool(key), on -> set(key, on, false));
    }

    private void choice(LinearLayout card, String key, String title, String... pairs) {
        choice(card, title, settings.get(key), v -> set(key, v, true), null, pairs);
    }

    /** Segmented single choice over `pairs` (value, name, value, name…); each segment is a radio-like button. */
    private void choice(LinearLayout card, String title, String selected, Consumer<String> pick, Runnable reset,
            String... pairs) {
        LinearLayout box = Ui.padded(this, 10, 12);
        header(box, title, reset);
        LinearLayout r = Ui.row(this);
        r.setBackground(Ui.rounded(theme.page, 0, Ui.dp(this, 16), 0));
        r.setPadding(Ui.dp(this, 4), Ui.dp(this, 4), Ui.dp(this, 4), Ui.dp(this, 4));
        r.setContentDescription(title);
        for (int i = 0; i < pairs.length; i += 2) {
            String value = pairs[i], name = pairs[i + 1];
            boolean on = value.equals(selected);
            TextView b = Ui.text(this, theme, name, 14, false);
            b.setGravity(Gravity.CENTER);
            b.setMinHeight(Ui.dp(this, 48));
            if (on) {
                b.setBackground(Ui.rounded(theme.control, 0, Ui.dp(this, 12), 0));
                b.setTextColor(theme.card);
            }
            b.setSelected(on);
            Ui.tap(b, title + ", " + name, v -> { if (!on) pick.accept(value); });
            r.addView(b, new LinearLayout.LayoutParams(0, -2, 1));
        }
        box.addView(r, Ui.margins(this, 0, 8, 0, 0));
        card.addView(box);
    }

    private void slider(LinearLayout card, String key, String label, int min, int max, int step, IntFunction<String> format) {
        slider(card, label, settings.integer(key), min, max, step, format, v -> set(key, v, false), null);
    }

    /** An integer from `min` to `max` with its label and live value (as `format` words it), committed when it settles. */
    private void slider(LinearLayout card, String label, int value, int min, int max, int step, IntFunction<String> format,
            IntConsumer commitValue, Runnable reset) {
        LinearLayout box = Ui.padded(this, 10, 10);
        TextView shown = Ui.text(this, theme, format.apply(value), 14, true);
        header(box, label, reset).addView(shown, 1);
        SeekBar sb = new SeekBar(this);
        sb.setMinimumHeight(Ui.dp(this, 48));
        sb.setMin(min / step);
        sb.setMax(max / step);
        sb.setProgress(Math.max(min, Math.min(max, value)) / step);
        sb.setContentDescription(label);
        sb.setStateDescription(format.apply(value));
        sb.setProgressTintList(ColorStateList.valueOf(theme.control));
        sb.setThumbTintList(ColorStateList.valueOf(theme.control));
        Runnable commit = () -> commitValue.accept(sb.getProgress() * step);
        sb.addOnAttachStateChangeListener(new View.OnAttachStateChangeListener() {
            @Override public void onViewAttachedToWindow(View view) {}
            @Override public void onViewDetachedFromWindow(View view) { sb.removeCallbacks(commit); }
        });
        sb.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            private boolean touching;
            // Accessibility actions and arrow keys change the value without
            // a touch: committed once they pause.
            @Override public void onProgressChanged(SeekBar s, int p, boolean user) {
                shown.setText(format.apply(p * step));
                sb.setStateDescription(format.apply(p * step));
                if (user && !touching) {
                    sb.removeCallbacks(commit);
                    sb.postDelayed(commit, 600);
                }
            }
            @Override public void onStartTrackingTouch(SeekBar s) { touching = true; sb.removeCallbacks(commit); }
            @Override public void onStopTrackingTouch(SeekBar s) { touching = false; commit.run(); }
        });
        box.addView(sb);
        card.addView(box);
    }

    /** A text field stored when focus leaves it or on Done; the model's reason stays on the field. */
    private EditText text(LinearLayout card, String key, String title, int inputType) {
        LinearLayout box = Ui.padded(this, 8, 8);
        EditText e = Ui.field(this, theme, box, title, settings.get(key), inputType);
        Runnable apply = () -> {
            String v = e.getText().toString();
            if (v.equals(settings.get(key))) return;
            String err = settings.set(key, v);
            e.setError(err);
            if (err == null) status("Saved");
        };
        e.setOnFocusChangeListener((v, has) -> { if (!has) apply.run(); });
        if ((inputType & InputType.TYPE_TEXT_FLAG_MULTI_LINE) == 0) {
            e.setImeOptions(EditorInfo.IME_ACTION_DONE);
            e.setOnEditorActionListener((v, id, ev) -> { if (id == EditorInfo.IME_ACTION_DONE) apply.run(); return false; });
        }
        card.addView(box);
        return e;
    }

    private void typing(LinearLayout c) {
        choice(c, "language", "Language", "auto", "Automatic", "en", "English", "sv", "Swedish");
        toggle(c, "autocorrect", "Auto-correct", "Press backspace to undo a correction");
        toggle(c, "swipe", "Swipe typing", "Slide across the letters to type a word");
        content.addView(Ui.section(this, theme, "Learning on this phone"));
        c = card(content);
        toggle(c, "learn_touch", "Learn from my typing", "Adapt to where you tap each key");
        toggle(c, "fast_taps", "Forgive fast taps", "Allow more drift at speed. Learn from corrections you pick or undo.");
        toggle(c, "learn_words", "Learn new words", "Remember words you keep after undoing a correction");
    }

    private void clipboard(LinearLayout c) {
        Ui.switchRow(this, theme, c, "Clipboard history",
                "Keep copies for an hour and pinned clips until you unpin them. Passwords are excluded.",
                settings.bool("clipboard_history"), on -> {
            if (on) set("clipboard_history", true, true);
            else new AlertDialog.Builder(this).setTitle("Turn off clipboard history?")
                    .setMessage("This deletes recent and pinned clips from Hyvel.")
                    .setPositiveButton("Turn off and delete", (d, w) -> set("clipboard_history", false, true))
                    .setNegativeButton("Cancel", (d, w) -> rebuild()).setOnCancelListener(d -> rebuild()).show();
        });
        content.addView(Ui.section(this, theme, "Clean links"));
        content.addView(Ui.body(this, theme, "Choose Share → Clean link in another app, or tap Copy clean link in a browser address bar. "
                + "Hyvel removes known tracking tags on this phone. For public X, YouTube, Instagram or Bluesky posts, "
                + "turn on Chat preview, tap sharing.sh, or hold Paste to use the current link again. Opening or previewing it contacts sharing.sh."));
    }

    private void feedback(LinearLayout c) {
        slider(c, "haptics", "Vibration", 0, 100, 5, v -> v == 0 ? "Off" : v + "%");
        choice(c, "vibration_style", "Vibration style", "hyvel", "Hyvel click", "phone", "Phone");
        toggle(c, "key_sound", "Key sound", "Follows the phone's touch sounds");
        content.addView(Ui.section(this, theme, "Hold and repeat"));
        c = card(content);
        // The core's ranges (config.rs HOLD_MS, DELETE_RATE).
        slider(c, "hold_ms", "Hold delay", 100, 700, 50, v -> v + " ms");
        slider(c, "delete_rate", "Delete speed", 5, 50, 5, v -> v + " letters/sec");
        content.addView(Ui.body(this, theme, "Hold backspace to erase letters. After a pause it erases whole words at a steady pace. Slide left to select words."));
    }

    private void layout(LinearLayout c) {
        c.addView(Ui.navRow(this, theme, null, "Theme", "Presets and custom colours",
                new Swatch(theme, theme, 0), v -> show(Page.THEME, 0)));
        slider(c, "keyboard_size", "Keyboard size", 0, SIZES.length - 1, 1, v -> SIZES[v]);
        toggle(c, "number_row", "Number row", "Digits above the letters");
        toggle(c, "unfolded_split", "Split when unfolded", "Separate the keys into two thumb-sized halves");
    }

    /**
     * The presets as small keyboards in their own colours, grouped, up to five to a
     * row (one that follows the phone shows its day and night halves).
     * The page follows the choice; picking another preset keeps
     * the shape changes and drops the colour ones.
     */
    private void themes(LinearLayout card) {
        LinearLayout box = Ui.padded(this, 10, 12), row = null;
        android.content.res.Configuration config = getResources().getConfiguration();
        int cols = Math.max(2, Math.min(5, (int) ((config.screenWidthDp - (wide ? 312 : 0) - 64)
                / (76 * Math.max(1, config.fontScale)))));
        String selected = settings.get("theme");
        card.addView(Ui.navRow(this, theme, "edit", "Customize", "Colours, corners, edges and labels",
                null, v -> show(Page.EDIT, 0)));
        for (String[] g : Theme.GROUPS) {
            if (!g[0].isEmpty()) box.addView(Ui.section(this, theme, g[0]));
            for (int i = 1; i < g.length; i += 2) {
                if (i / 2 % cols == 0) box.addView(row = Ui.row(this), Ui.margins(this, 0, 6, 0, 0));
                String value = g[i], name = g[i + 1];
                boolean on = value.equals(selected), wallpaper = value.equals("dynamic");
                LinearLayout cell = Ui.column(this);
                cell.setGravity(Gravity.CENTER_HORIZONTAL);
                Theme day = wallpaper ? Theme.of(this, value, null) : Theme.preset(value, false);
                cell.addView(new Swatch(day, wallpaper ? day : Theme.preset(value, true), on ? theme.control : 0),
                        Ui.dp(this, 56), Ui.dp(this, 40));
                TextView label = Ui.text(this, theme, name, 12, !on);
                label.setGravity(Gravity.CENTER);
                cell.addView(label, Ui.margins(this, 0, 4, 0, 0));
                String spoken = (g[0].isEmpty() || i > 1 ? "" : g[0] + " ") + name;
                Ui.tap(cell, "Theme: " + spoken + (on ? ", selected" : ""), v -> {
                    if (on) return;
                    JSONObject custom = settings.object("theme_custom");
                    for (String k : Theme.COLOURS) custom.remove(k);
                    applyTheme(value, custom);
                });
                row.addView(cell, new LinearLayout.LayoutParams(0, -2, 1));
            }
            for (int n = (g.length - 1) / 2 % cols; n > 0 && n < cols; n++) {
                row.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1)); // the last row keeps the cell width
            }
        }
        card.addView(box);
    }

    private void applyTheme(String name, JSONObject custom) {
        String error = settings.setTheme(name, custom);
        if (error != null) { status("Not saved: " + error); return; }
        theme = Theme.of(this, name, custom);
        rebuild();
    }

    /**
     * The theme editor: each colour from the preset's palette or typed in,
     * corners, edges, hints and label size, each with Reset, over a live
     * keyboard to type on. Only what differs from the preset is stored.
     */
    private void editor(LinearLayout c) {
        String pref = settings.get("theme");
        JSONObject custom = settings.object("theme_custom");
        Theme base = Theme.of(this, pref, null), live = theme;
        if (preview == null) {
            preview = new LocalKeyboard(this, live, settings.json(), false, new LocalKeyboard.Listener() {
                @Override public void changed(String query) {}
                @Override public void done() {}
            });
            root.addView(preview.view(), root.indexOfChild(status));
        } else {
            preview.view().setTheme(live);
        }
        String[] names = {"Accent", "Keys", "Special keys", "Pressed keys", "Labels", "Background"};
        for (int i = 0; i < names.length; i++) colour(c, Theme.COLOURS[i], names[i], base, live, custom);
        int[][] r = Theme.RANGE;
        slider(c, "Corner roundness", live.radius, r[0][0], r[0][1], 1, v -> v + " dp", v -> change("radius", "" + v),
                reset(custom, "radius"));
        choice(c, "Key edges", "" + live.edge, v -> change("edge", v), reset(custom, "edge"), "0", "None", "1", "Border",
                "2", "Shadow");
        slider(c, "Corner hints", live.hints, r[2][0], r[2][1], 10, v -> v == 0 ? "Off" : v + "%",
                v -> change("hints", "" + v), reset(custom, "hints"));
        slider(c, "Label size", live.size, r[3][0], r[3][1], 5, v -> v + "%", v -> change("size", "" + v),
                reset(custom, "size"));
        android.content.ClipboardManager clip = getSystemService(android.content.ClipboardManager.class);
        LinearLayout actions = Ui.row(this);
        actions.setPadding(Ui.dp(this, 16), Ui.dp(this, 8), Ui.dp(this, 16), Ui.dp(this, 12));
        View[] buttons = {Ui.button(this, theme, "Copy", false, v -> {
            String shared = Theme.share(pref, custom);
            clip.setPrimaryClip(android.content.ClipData.newPlainText("Hyvel theme", shared));
            status("Theme copied");
        }), Ui.button(this, theme, "Paste", false, v -> paste(clip)),
                Ui.button(this, theme, "Reset all", false, v -> applyTheme(pref, new JSONObject()))};
        for (View b : buttons) {
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(0, -2, 1);
            lp.setMarginEnd(b == buttons[2] ? 0 : Ui.dp(this, 8));
            b.setPadding(0, 0, 0, 0);
            actions.addView(b, lp);
        }
        c.addView(actions);
        LinearLayout done = Ui.padded(this, 0, 12);
        done.addView(Ui.button(this, theme, "Done", true, v -> onBackPressed()));
        c.addView(done);
    }

    /** One colour: the preset's palette as chips (the chosen one ringed), then "+" to type one; labels warn on poor contrast. */
    private void colour(LinearLayout card, String k, String title, Theme base, Theme live, JSONObject custom) {
        String chosen = Theme.valid(k, custom.optString(k, null)), value = chosen != null ? chosen : base.value(k);
        LinearLayout box = Ui.padded(this, 10, 10), chips = Ui.row(this);
        header(box, title, reset(custom, k));
        java.util.LinkedHashSet<Integer> offered = new java.util.LinkedHashSet<>();
        offered.add(Theme.hex(value));
        for (int c : base.palette) offered.add(c);
        for (int c : offered) {
            String hex = String.format(java.util.Locale.ROOT, "%06x", c & 0xFFFFFF);
            boolean on = hex.equals(value);
            View chip = Ui.tap(new View(this), title + " " + hex + (on ? ", selected" : ""), v -> change(k, hex));
            chip.setBackground(Ui.rounded(c, on ? theme.text : theme.cardStroke, Ui.dp(this, 18), Ui.dp(this, on ? 3 : 1)));
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(Ui.dp(this, 36), Ui.dp(this, 36));
            lp.setMarginEnd(Ui.dp(this, 8));
            chips.addView(chip, lp);
        }
        chips.addView(Ui.action(this, "+", 20, theme.text, title + ": another colour", v -> {
            EditText e = new EditText(this);
            e.setText(value);
            e.setSingleLine();
            new AlertDialog.Builder(this).setTitle(title + ": six hex digits").setView(e)
                    .setPositiveButton("Use", (d, w) -> {
                        String hex = Theme.valid(k, e.getText().toString().trim().replace("#", ""));
                        if (hex == null) status("Not saved: a colour is six hex digits, like 89b4fa");
                        else change(k, hex);
                    })
                    .setNegativeButton("Cancel", null).show();
        }));
        android.widget.HorizontalScrollView strip = new android.widget.HorizontalScrollView(this);
        strip.addView(chips);
        box.addView(strip, Ui.margins(this, 0, 6, 0, 0));
        card.addView(box);
        if (!k.equals("text")) return;
        double c = Math.min(Theme.contrast(Theme.hex(value), live.key), Theme.contrast(Theme.hex(value), live.keyFunction));
        if (c >= 4.5) return;
        TextView warn = Ui.text(this, theme, String.format(java.util.Locale.ROOT, c < 3
                ? "Unreadable on these keys (%.1f:1), so Hyvel adjusts the labels or special keys"
                : "Hard to read on these keys (%.1f:1); 4.5:1 reads well", c), 13, false);
        warn.setTextColor(theme.danger);
        warn.setPadding(Ui.dp(this, 16), 0, Ui.dp(this, 16), Ui.dp(this, 8));
        card.addView(warn);
    }

    /** A row's title, with "Reset" at its end when `reset` is given; returns the row. */
    private LinearLayout header(LinearLayout box, String title, Runnable reset) {
        LinearLayout top = Ui.row(this);
        top.addView(Ui.text(this, theme, title, 16, false), new LinearLayout.LayoutParams(0, -2, 1));
        if (reset != null) {
            top.addView(Ui.action(this, "Reset", 14, theme.control, "Reset " + title + " to the preset", v -> reset.run()));
        }
        box.addView(top);
        return top;
    }

    private Runnable reset(JSONObject custom, String k) { return custom.has(k) ? () -> change(k, null) : null; }

    /** Change `k` on top of the preset to `v` (null, or the preset's own value: no change). */
    private void change(String k, String v) {
        JSONObject custom = settings.object("theme_custom");
        try {
            if (v == null || v.equals(Theme.of(this, settings.get("theme"), null).value(k))) custom.remove(k);
            else custom.put(k, v);
        } catch (JSONException e) {
            return;
        }
        applyTheme(settings.get("theme"), custom);
    }

    /** Use a copied theme (Theme.SHARE…) from the clipboard. */
    private void paste(android.content.ClipboardManager clip) {
        android.content.ClipData d = clip.getPrimaryClip();
        CharSequence text = d == null || d.getItemCount() == 0 ? null : d.getItemAt(0).coerceToText(this);
        try {
            JSONObject t = Theme.paste(text == null ? null : text.toString());
            applyTheme(t.getString("theme"), t.getJSONObject("theme_custom"));
        } catch (IllegalArgumentException | JSONException e) {
            status("Not pasted: " + e.getMessage());
        }
    }

    /**
     * A preset's keyboard in miniature: its window, two keys, a special key
     * and its accent; day and night halves for one that follows the phone; a
     * ring when chosen.
     */
    private final class Swatch extends View {
        private final android.graphics.Paint paint = new android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG);
        private final Theme day, night;
        private final int ring;

        Swatch(Theme day, Theme night, int ring) {
            super(SettingsActivity.this);
            this.day = day;
            this.night = night;
            this.ring = ring;
        }

        @Override protected void onDraw(android.graphics.Canvas c) {
            float d = getResources().getDisplayMetrics().density, w = getWidth(), h = getHeight();
            for (int pass = 0; pass < (day == night ? 1 : 2); pass++) {
                Theme t = pass == 0 ? day : night;
                c.save();
                if (pass == 1) c.clipRect(w / 2, 0, w, h);
                paint.setStyle(android.graphics.Paint.Style.FILL);
                paint.setColor(t.background);
                c.drawRoundRect(2 * d, 2 * d, w - 2 * d, h - 2 * d, 10 * d, 10 * d, paint);
                float key = (w - 20 * d) / 3, top = 9 * d, bottom = h - 9 * d;
                for (int k = 0; k < 3; k++) {
                    float left = 7 * d + k * (key + 3 * d);
                    paint.setColor(k == 2 ? t.keyFunction : t.key);
                    c.drawRoundRect(left, top, left + key, bottom, 3 * d, 3 * d, paint);
                }
                paint.setColor(t.accent);
                c.drawCircle(7 * d + 2.5f * key + 6 * d, (top + bottom) / 2, 3 * d, paint);
                paint.setColor(t.keyText);
                c.drawCircle(7 * d + key / 2, (top + bottom) / 2, 1.6f * d, paint);
                c.restore();
            }
            if (ring == 0) return;
            paint.setStyle(android.graphics.Paint.Style.STROKE);
            paint.setStrokeWidth(2 * d);
            paint.setColor(ring);
            c.drawRoundRect(d, d, w - d, h - d, 11 * d, 11 * d, paint);
        }
    }

    private void dictation(LinearLayout c) {
        boolean on = settings.bool("voice.enabled");
        Ui.switchRow(this, theme, c, "Voice input", "Send recordings to your provider for transcription", on, enabled -> {
            if (!enabled) { voiceConsent(false); return; }
            new AlertDialog.Builder(this).setTitle("Turn on cloud voice input?").setMessage(DISCLOSURE)
                    .setPositiveButton("I understand, turn on", (d, w) -> {
                        voiceConsent(true);
                        if (noMic()) requestPermissions(new String[] {Manifest.permission.RECORD_AUDIO}, REQ_MIC);
                    })
                    .setNegativeButton("Cancel", (d, w) -> rebuild()).setOnCancelListener(d -> rebuild()).show();
        });
        if (!on) return;
        text(c, "voice.endpoint", "Provider", InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        text(c, "voice.model", "Model", 0);
        apiKey(c);
        if (noMic()) {
            c.addView(Ui.navRow(this, theme, "mic", "Allow the microphone", null, null,
                    v -> requestPermissions(new String[] {Manifest.permission.RECORD_AUDIO}, REQ_MIC)));
        }
        choice(c, "voice.languages", "Spoken language", "auto", "Auto", "en", "English", "sv", "Swedish",
                "en_sv", "Both");
        boolean clean = settings.get("voice.mode").equals("clean");
        Ui.switchRow(this, theme, c, "Clean up", "A second request fixes punctuation and filler words", clean,
                v -> set("voice.mode", v ? "clean" : "literal", true));
        if (!clean) return;
        text(c, "voice.cleanup_model", "Cleanup model", 0);
        Ui.switchRow(this, theme, c, "Fast cleanup", "OpenAI's Luna only, at twice its price",
                settings.get("voice.cleanup_service_tier").equals("fast"),
                v -> set("voice.cleanup_service_tier", v ? "fast" : "auto", false));
        EditText editor = text(c, "voice.cleanup_prompt", "Cleanup prompt (empty: the built-in one)",
                InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        editor.setMinLines(3);
        editor.setMaxLines(12);
        editor.setGravity(Gravity.TOP | Gravity.START);
    }

    private boolean noMic() {
        return checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED;
    }

    /** Accept (or withdraw) the cloud voice disclosure. */
    private void voiceConsent(boolean accepted) {
        String err = settings.setVoiceConsent(accepted);
        if (err != null) status("Not saved: " + err);
        rebuild();
    }

    private void apiKey(LinearLayout c) {
        SecretStore secrets = new SecretStore(this);
        LinearLayout box = Ui.padded(this, 8, 12);
        String endpoint = settings.voiceEndpoint();
        SecretStore.Status s = endpoint == null ? SecretStore.Status.NONE : secrets.status(endpoint);
        EditText key = Ui.field(this, theme, box, s == SecretStore.Status.SAVED ? "API key (saved)"
                : s == SecretStore.Status.OTHER_ENDPOINT ? "API key (saved for another provider)" : "API key", "",
                InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        LinearLayout r = Ui.row(this);
        r.addView(Ui.button(this, theme, "Save key", true, v -> {
            String e = settings.voiceEndpoint();
            if (e == null) { status("Not saved: enter a valid HTTPS provider first"); return; }
            switch (secrets.save(e, key.getText().toString().trim())) {
                case SAVED: key.setText(""); status("API key saved"); rebuild(); break;
                case INVALID_KEY: status("Not saved: the key must be 8-512 printable characters, no spaces"); break;
                case KEYSTORE_FAILED: status("Not saved: the Android keystore could not encrypt the key"); break;
                default: status("Not saved: writing to app storage failed");
            }
        }));
        r.addView(new View(this), new LinearLayout.LayoutParams(Ui.dp(this, 8), 1));
        r.addView(Ui.button(this, theme, "Clear", false, v -> {
            status(secrets.clear() ? "API key cleared" : "Not cleared: writing to app storage failed");
            rebuild();
        }));
        box.addView(r, Ui.margins(this, 0, 8, 0, 0));
        c.addView(box);
    }

    private void about(LinearLayout c) {
        c.addView(Ui.navRow(this, theme, "info", "About Hyvel", "Data sources and licences", null, v ->
                dialog("About", "Hyvel, development alpha, MIT licence. Offline typing; cloud voice only if you turn it on.\n\n"
                        + "Typing, corrections and swipe typing: a port of Hex's typing core (github.com/anomalyco/hex, "
                        + "MIT licence). English typing model: Hex's, from Google Books Ngram (CC BY 3.0), SCOWL and the "
                        + "Leipzig Corpora Collection (CC BY 4.0). Swedish typing model: Språkbanken Text word statistics "
                        + "and sentences (CC BY 4.0).\n\nEmoji data: Unicode emoji-test.txt (Unicode License v3).\n\n"
                        + "Hold-menu characters: AOSP LatinIME (Apache-2.0) and Hex (MIT). Theme colours: the "
                        + "Catppuccin, Tokyo Night (Apache-2.0), Dracula, Nord, Gruvbox, Solarized, One Dark, Rosé Pine, "
                        + "Kanagawa and Everforest palettes (MIT). "
                        + "Icons are original line art made for Hyvel.", false)
                        .setNeutralButton("Third-party notices", (d, w) -> notices()).show()));
        c.addView(Ui.navRow(this, theme, "info", "Share a diagnostic report",
                "Timings and events; no typed text, audio or keys", null, v -> Diagnostics.share(this)));
    }

    /** The notices shipped in the APK (assets/licenses/NOTICES.txt, generated by tools/licenses/gen.py). */
    private void notices() {
        String text;
        try {
            text = new String(AppData.readAll(getAssets().open("licenses/NOTICES.txt")), StandardCharsets.UTF_8);
        } catch (IOException e) {
            text = "Notices file missing from this build.";
        }
        dialog("Third-party notices", text, true).show();
    }

    /** A dialog of selectable scrolling text with an OK button. */
    private AlertDialog.Builder dialog(String title, String text, boolean mono) {
        TextView t = Ui.body(this, theme, text);
        t.setTextIsSelectable(true);
        if (mono) {
            t.setTypeface(Typeface.MONOSPACE);
            t.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        }
        ScrollView s = new ScrollView(this);
        s.setBackgroundColor(theme.page);
        int p = Ui.dp(this, 16);
        s.setPadding(p, p, p, p);
        s.addView(t);
        return new AlertDialog.Builder(this).setTitle(title).setView(s).setPositiveButton("OK", null);
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (resultCode != RESULT_OK || data == null || data.getData() == null) return;
        if (requestCode != REQ_DATASET_EXPORT && requestCode != REQ_DATASET_HEX_EXPORT) return;
        status("Exporting…"); // the user picked the export destination (after the warning)
        DatasetRecorder.get(this).export(this, data.getData(), requestCode == REQ_DATASET_HEX_EXPORT, m -> {
            status(m);
            // A failure stays on screen until read, not for the status line's few seconds.
            if (m.startsWith("Not") && !isFinishing() && !isDestroyed()) {
                new AlertDialog.Builder(this).setTitle("Export failed").setMessage(m)
                        .setPositiveButton("OK", null).show();
            }
        });
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        if (requestCode == REQ_MIC) rebuild();
    }
}
