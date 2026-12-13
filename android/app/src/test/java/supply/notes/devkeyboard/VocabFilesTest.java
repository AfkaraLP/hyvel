package supply.notes.devkeyboard;

import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import static org.junit.Assert.*;

/** Saving personal words keeps a backup first and never leaves a half-written vocabulary. */
public class VocabFilesTest {
    @Rule public TemporaryFolder dir = new TemporaryFolder();

    /** Real disk boundary with injected partial writes; AtomicFile is Android-only. */
    private static final class Disk implements VocabFiles.Store {
        final Path path;
        int writes, failAt = -1;
        Disk(Path path, String value) throws IOException { this.path = path; Files.write(path, value.getBytes(StandardCharsets.UTF_8)); }
        public String read() throws IOException { return new String(Files.readAllBytes(path), StandardCharsets.UTF_8); }
        public void write(String value) throws IOException {
            writes++;
            Files.write(path, value.getBytes(StandardCharsets.UTF_8));
            if (writes == failAt) throw new IOException("Injected partial write");
        }
    }

    @Test public void theBackupPrecedesReplacementAndAFailedWriteRollsBack() throws Exception {
        Path root = dir.getRoot().toPath();
        Disk current = new Disk(root.resolve("current"), "before");
        Disk backup = new Disk(root.resolve("backup"), "older");
        VocabFiles files = new VocabFiles(current, backup);
        assertNull(files.save("before", "after"));
        assertEquals("before", files.readBackup()); assertEquals("after", current.read());
        assertNull(files.save("after", files.readBackup())); // restore keeps what it replaced
        assertEquals("before", current.read()); assertEquals("after", files.readBackup());

        backup.failAt = backup.writes + 1;
        assertTrue(files.save("before", "x").contains("Backup could not be saved"));
        assertEquals("before", current.read());
        backup.failAt = -1; current.failAt = current.writes + 1;
        assertTrue(files.save("before", "x").contains("Previous vocabulary restored"));
        assertEquals("before", current.read()); assertEquals("before", files.readBackup());
    }
}
