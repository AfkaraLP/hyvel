package supply.notes.devkeyboard;

import android.content.Context;
import android.media.AudioAttributes;
import android.os.VibrationAttributes;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.provider.Settings;
import android.view.HapticFeedbackConstants;
import android.view.View;

/**
 * One tactile-feedback owner for the IME, emoji query and draft preview.
 * The core decides when (a press, a release after a 200 ms hold, a tick per
 * cursor step or deleted word); this class decides how, in one of the
 * styles (Settings › Vibration style):
 *
 * - phone: the view's KEYBOARD_PRESS / KEYBOARD_RELEASE constants, which
 *   One UI routes to Samsung's own tuned keyboard effect (and which follow
 *   the phone's keyboard-vibration setting);
 * - soft and deep: lighter and heavier press primitives.
 * - hyvel: hex's pair (KeyHaptics.kt, MIT): a click on press scaled by the
 *   strength setting, a tick on release. A composition primitive where the
 *   vibrator has it, else the predefined effect, and a raw one-shot pulse
 *   only where the vibrator says it has neither.
 */
final class Haptics {
    interface Driver {
        boolean enabled();
        boolean primitive(int primitive);
        /** False only when the vibrator says it lacks the predefined effect. */
        boolean predefined(int effect);
        void compose(int primitive, float scale);
        void predefinedEffect(int effect);
        void pulse(int durationMs, int amplitude);
    }

    private final Driver driver;

    Haptics(Context context) { this(new AndroidDriver(context)); }
    Haptics(Driver driver) { this.driver = driver; }

    boolean play(View source, String kind, int percent, String style, boolean sound) {
        if (source == null || !source.isAttachedToWindow() || !source.isShown()) return false;
        if (sound) {
            // Android's own key click, which follows the phone's touch-sound setting.
            android.media.AudioManager audio = source.getContext().getSystemService(android.media.AudioManager.class);
            if (audio != null) audio.playSoundEffect(android.media.AudioManager.FX_KEYPRESS_STANDARD);
        }
        if (percent <= 0 || "off".equals(style)) return false;
        if ("phone".equals(style)) {
            int constant = phoneConstant(kind);
            return constant >= 0 && source.performHapticFeedback(constant);
        }
        return source.isHapticFeedbackEnabled() && play(kind, percent, style);
    }

    /** The phone's keyboard feedback for each event, or -1. */
    static int phoneConstant(String kind) {
        switch (kind) {
            case "press": return HapticFeedbackConstants.KEYBOARD_PRESS;
            case "release": return HapticFeedbackConstants.KEYBOARD_RELEASE;
            case "tick": return HapticFeedbackConstants.TEXT_HANDLE_MOVE;
            case "hold": return HapticFeedbackConstants.LONG_PRESS;
            default: return -1;
        }
    }

    /** Hyvel's click: bounded touch feedback, no repeating vibration or bypass of system policy. */
    boolean play(String kind, int percent, String style) {
        if (percent <= 0 || percent > 100 || !driver.enabled()) return false;
        int primitive, effect, pulseMs;
        String shape = "press".equals(kind) ? switch (style) {
            case "soft" -> "tick";
            case "deep" -> "hold";
            default -> kind;
        } : kind;
        switch (shape) {
            case "press": primitive = VibrationEffect.Composition.PRIMITIVE_CLICK;
                effect = VibrationEffect.EFFECT_CLICK; pulseMs = 20; break;
            case "release": case "tick": primitive = VibrationEffect.Composition.PRIMITIVE_TICK;
                effect = VibrationEffect.EFFECT_TICK; pulseMs = 12; break;
            case "hold": primitive = VibrationEffect.Composition.PRIMITIVE_THUD;
                effect = VibrationEffect.EFFECT_HEAVY_CLICK; pulseMs = 30; break;
            default: return false;
        }
        float scale = percent / 100f;
        String path;
        if (driver.primitive(primitive)) {
            driver.compose(primitive, scale);
            path = "primitive";
        } else if (driver.predefined(effect)) {
            driver.predefinedEffect(effect);
            path = "predefined";
        } else {
            driver.pulse(pulseMs, Math.max(1, Math.round(255 * scale)));
            path = "pulse";
        }
        lastRequest = new Request(path, kind, percent);
        return true; // request made, not proof of a physically felt effect
    }

    record Request(String path, String kind, int percent) {}
    private static volatile Request lastRequest;
    static void clearDiagnostics() { lastRequest = null; }

    org.json.JSONObject diagnostics() throws org.json.JSONException {
        org.json.JSONObject result = new org.json.JSONObject()
                .put("touch_feedback_enabled_and_available", driver.enabled())
                .put("click_primitive", driver.primitive(VibrationEffect.Composition.PRIMITIVE_CLICK))
                .put("tick_primitive", driver.primitive(VibrationEffect.Composition.PRIMITIVE_TICK));
        Request request = lastRequest;
        if (request != null) result.put("last_request", new org.json.JSONObject()
                .put("path", request.path()).put("kind", request.kind()).put("strength_percent", request.percent()));
        return result;
    }

    private static final class AndroidDriver implements Driver {
        private final Context context;
        private final Vibrator vibrator;
        private final boolean amplitude;

        AndroidDriver(Context context) {
            this.context = context;
            vibrator = context.getSystemService(Vibrator.class);
            amplitude = vibrator != null && vibrator.hasAmplitudeControl();
        }

        @Override public boolean enabled() {
            return vibrator != null && vibrator.hasVibrator()
                    && Settings.System.getInt(context.getContentResolver(),
                            Settings.System.HAPTIC_FEEDBACK_ENABLED, 1) != 0;
        }

        @Override public boolean primitive(int primitive) {
            return vibrator != null && vibrator.arePrimitivesSupported(primitive)[0];
        }

        @Override public boolean predefined(int effect) {
            return vibrator != null
                    && vibrator.areEffectsSupported(effect)[0] != Vibrator.VIBRATION_EFFECT_SUPPORT_NO;
        }

        @Override public void compose(int primitive, float scale) {
            vibrate(VibrationEffect.startComposition().addPrimitive(primitive, scale).compose());
        }

        @Override public void predefinedEffect(int effect) { vibrate(VibrationEffect.createPredefined(effect)); }

        @Override public void pulse(int durationMs, int amplitude) {
            vibrate(VibrationEffect.createOneShot(durationMs,
                    this.amplitude ? amplitude : VibrationEffect.DEFAULT_AMPLITUDE));
        }

        // Touch usage lets Android apply its intensity and interruption policy.
        private void vibrate(VibrationEffect effect) {
            if (android.os.Build.VERSION.SDK_INT >= 33) Touch33.vibrate(vibrator, effect);
            else vibrator.vibrate(effect, new AudioAttributes.Builder()
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .setUsage(AudioAttributes.USAGE_ASSISTANCE_SONIFICATION).build());
        }
    }

    @android.annotation.TargetApi(33)
    private static final class Touch33 {
        private static final VibrationAttributes TOUCH = new VibrationAttributes.Builder()
                .setUsage(VibrationAttributes.USAGE_TOUCH).build();
        static void vibrate(Vibrator vibrator, VibrationEffect effect) { vibrator.vibrate(effect, TOUCH); }
    }
}
