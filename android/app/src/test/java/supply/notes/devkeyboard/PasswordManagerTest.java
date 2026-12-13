package supply.notes.devkeyboard;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import java.util.Set;

import org.junit.Test;

/** A password field's button opens the user's own password manager, else 1Password, else the settings. */
public class PasswordManagerTest {
    @Test public void theAutofillServicesAppComesFirst() {
        Set<String> installed = Set.of("com.bitwarden", PasswordManager.ONE_PASSWORD);
        assertEquals("com.bitwarden", PasswordManager.choose("com.bitwarden", installed::contains));
        // Google's autofill has no app to open: 1Password if it is there.
        assertEquals(PasswordManager.ONE_PASSWORD, PasswordManager.choose("com.google.android.gms", installed::contains));
        assertEquals(PasswordManager.ONE_PASSWORD, PasswordManager.choose(null, installed::contains));
        assertNull("Android's autofill settings", PasswordManager.choose(null, Set.of("com.other")::contains));
    }
}
