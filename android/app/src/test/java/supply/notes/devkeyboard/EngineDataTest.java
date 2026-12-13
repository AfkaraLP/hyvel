package supply.notes.devkeyboard;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertThrows;

import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.FileNotFoundException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.util.HashMap;
import java.util.Map;

import org.junit.Test;

/** The typing models are unpacked only when they match their SHA256SUMS; a bad copy is never loaded. */
public class EngineDataTest {
    private static String sha(byte[] b) throws Exception {
        StringBuilder sb = new StringBuilder();
        for (byte x : MessageDigest.getInstance("SHA-256").digest(b)) sb.append(String.format("%02x", x & 0xff));
        return sb.toString();
    }

    private static EngineData.Source source(Map<String, byte[]> a) {
        return p -> {
            byte[] b = a.get(p);
            if (b == null) throw new FileNotFoundException(p);
            return new ByteArrayInputStream(b);
        };
    }

    @Test
    public void typingModelsInstallOnceVerifiedAndABadCopyLeavesNothing() throws Exception {
        File root = Files.createTempDirectory("typing").toFile();
        File old = new File(root, "0123456789abcdef");
        old.mkdirs();
        byte[] model = "model".getBytes(StandardCharsets.UTF_8);
        Map<String, byte[]> a = new HashMap<>();
        a.put("en.hextm", model);
        a.put("SHA256SUMS", (sha(model) + "  en.hextm\n").getBytes(StandardCharsets.UTF_8));
        File dir = EngineData.install(source(a), root, "SHA256SUMS");
        assertArrayEquals(model, Files.readAllBytes(new File(dir, "en.hextm").toPath()));
        assertFalse("older version removed", old.exists());
        // Installed: a second start reads nothing but the sums.
        a.remove("en.hextm");
        assertEquals(dir, EngineData.install(source(a), root, "SHA256SUMS"));

        a.put("en.hextm", "other".getBytes(StandardCharsets.UTF_8));
        a.put("SHA256SUMS", (sha(model) + " *en.hextm\n").getBytes(StandardCharsets.UTF_8));
        File other = Files.createTempDirectory("typing").toFile();
        assertThrows(java.io.IOException.class, () -> EngineData.install(source(a), other, "SHA256SUMS"));
        String[] left = other.list();
        assertEquals(0, left == null ? 0 : left.length);
    }
}
