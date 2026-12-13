package supply.notes.devkeyboard;

import static org.junit.Assert.*;

import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.security.MessageDigest;
import org.junit.Test;

public class SpeechModelTest {
    @Test public void onlyCompleteVerifiedWeightsBecomeAvailable() throws Exception {
        File dir = Files.createTempDirectory("speech").toFile();
        byte[] bytes = {1, 2, 3};
        SpeechModel model = new SpeechModel("test", "Test", 3,
                EngineData.hex(MessageDigest.getInstance("SHA-256").digest(bytes)), "");
        SpeechModel.Download job = new SpeechModel.Download(model);
        try {
            for (byte[] bad : new byte[][]{{1, 2}, {1, 2, 3, 4}, {1, 2, 4}}) {
                assertThrows(IOException.class, () -> job.install(new ByteArrayInputStream(bad), dir));
                assertFalse(model.ready(dir));
                assertEquals(0, dir.list().length);
            }
            job.cancelled = true;
            job.install(new ByteArrayInputStream(bytes), dir);
            assertFalse(model.ready(dir));
            job.cancelled = false;
            job.install(new ByteArrayInputStream(bytes), dir);
            assertTrue(model.ready(dir));
            assertArrayEquals(bytes, Files.readAllBytes(model.file(dir).toPath()));
        } finally { EngineData.deleteTree(dir); }
    }
}
