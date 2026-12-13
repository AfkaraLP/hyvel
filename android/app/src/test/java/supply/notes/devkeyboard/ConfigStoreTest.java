package supply.notes.devkeyboard;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;

import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;

/** The settings file, the one-time carry-over from the old configuration file, and bounded reads. */
public class ConfigStoreTest {
    @Rule public TemporaryFolder dir = new TemporaryFolder();

    private void write(String name, String text) throws IOException {
        Files.write(new File(dir.getRoot(), name).toPath(), text.getBytes(StandardCharsets.UTF_8));
    }

    @Test
    public void theOldFileCarriesOverOnceAndIsDeleted() throws Exception {
        assertEquals("a fresh install has the defaults", "{}",
                new ConfigStore(dir.newFolder(), old -> "unused").read());
        write("config.toml", "version = 26\n[typing]\nautocorrect = false\n");
        write("config.last-good.toml", "version = 26\n");
        ConfigStore store = new ConfigStore(dir.getRoot(), old -> old.contains("autocorrect = false")
                ? "{\"autocorrect\":false}" : "{}");
        assertEquals("{\"autocorrect\":false}", store.read());
        assertFalse(new File(dir.getRoot(), "config.toml").exists());
        assertFalse(new File(dir.getRoot(), "config.last-good.toml").exists());
        // Later starts read what is stored; nothing carries over again.
        assertNull(store.save("{\"swipe\":false}"));
        assertEquals("{\"swipe\":false}", new ConfigStore(dir.getRoot(), old -> "{}").read());
    }
}
