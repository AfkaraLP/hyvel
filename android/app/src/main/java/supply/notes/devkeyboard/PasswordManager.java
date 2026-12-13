package supply.notes.devkeyboard;

import java.util.function.Predicate;

/**
 * Which app the strip's password-field button opens: the one behind
 * Android's chosen autofill service (the user's password manager), else
 * 1Password, else none (the button opens Android's autofill settings).
 */
final class PasswordManager {
    static final String ONE_PASSWORD = "com.onepassword.android";

    private PasswordManager() {}

    /** `autofill`: the autofill service's package, or null; `launchable`: an app that can be opened. */
    static String choose(String autofill, Predicate<String> launchable) {
        if (autofill != null && launchable.test(autofill)) return autofill;
        return launchable.test(ONE_PASSWORD) ? ONE_PASSWORD : null;
    }
}
