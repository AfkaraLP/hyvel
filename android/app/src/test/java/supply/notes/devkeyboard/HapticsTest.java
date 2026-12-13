package supply.notes.devkeyboard;

import android.os.VibrationEffect;
import android.view.HapticFeedbackConstants;
import org.junit.Test;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import static org.junit.Assert.*;

public class HapticsTest {
    static final class Device implements Haptics.Driver {
        boolean enabled = true;
        final Set<Integer> primitives = new HashSet<>();
        final Set<Integer> missingEffects = new HashSet<>();
        final List<String> played = new ArrayList<>();
        @Override public boolean enabled() { return enabled; }
        @Override public boolean primitive(int p) { return primitives.contains(p); }
        @Override public boolean predefined(int effect) { return !missingEffects.contains(effect); }
        @Override public void compose(int primitive, float scale) { played.add("primitive " + primitive + " " + scale); }
        @Override public void predefinedEffect(int effect) { played.add("effect " + effect); }
        @Override public void pulse(int ms, int amplitude) { played.add("pulse " + ms + " " + amplitude); }
    }

    @Test public void offDisabledOrUnknownNeverVibrates() {
        Device device = new Device();
        Haptics h = new Haptics(device);
        assertFalse(h.play("press", 0));
        assertFalse(h.play("press", 101));
        assertFalse(h.play("unexpected", 50));
        device.enabled = false; // system touch feedback off, or no vibrator
        for (String kind : new String[] {"press", "release", "tick", "hold"}) assertFalse(h.play(kind, 100));
        assertTrue(device.played.isEmpty());
    }

    @Test public void hyvelClickIsAScaledClickPrimitiveOnPressAndATickOnRelease() {
        Device device = new Device();
        device.primitives.addAll(Set.of(VibrationEffect.Composition.PRIMITIVE_CLICK,
                VibrationEffect.Composition.PRIMITIVE_TICK));
        Haptics h = new Haptics(device);
        assertTrue(h.play("press", 40));
        assertTrue(h.play("release", 40));
        assertTrue(h.play("tick", 100));
        assertEquals(List.of("primitive " + VibrationEffect.Composition.PRIMITIVE_CLICK + " 0.4",
                "primitive " + VibrationEffect.Composition.PRIMITIVE_TICK + " 0.4",
                "primitive " + VibrationEffect.Composition.PRIMITIVE_TICK + " 1.0"), device.played);
    }

    @Test public void withoutPrimitivesThePredefinedEffectAndRawPulsesOnlyLast() {
        Device device = new Device();
        Haptics h = new Haptics(device);
        h.play("press", 50);
        h.play("release", 50);
        device.missingEffects.add(VibrationEffect.EFFECT_CLICK);
        h.play("press", 50);
        assertEquals(List.of("effect " + VibrationEffect.EFFECT_CLICK, "effect " + VibrationEffect.EFFECT_TICK,
                "pulse 20 128"), device.played);
    }

    @Test public void phoneStyleUsesTheKeyboardFeedbackConstants() {
        assertEquals(HapticFeedbackConstants.KEYBOARD_PRESS, Haptics.phoneConstant("press"));
        assertEquals(HapticFeedbackConstants.KEYBOARD_RELEASE, Haptics.phoneConstant("release"));
        assertEquals(HapticFeedbackConstants.TEXT_HANDLE_MOVE, Haptics.phoneConstant("tick"));
        assertEquals(-1, Haptics.phoneConstant("unexpected"));
    }
}
