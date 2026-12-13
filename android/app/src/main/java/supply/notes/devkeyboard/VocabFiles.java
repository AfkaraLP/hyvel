package supply.notes.devkeyboard;

import android.util.AtomicFile;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;

/** IO-only import persistence. JNI calls save under its revision/publication lock.
 * Never calls NativeCore: backup and replacement precede native publication. */
final class VocabFiles {
    interface Store {
        String read() throws IOException;
        void write(String value) throws IOException;
    }
    private final Store current, backup;

    VocabFiles(Store current, Store backup) { this.current = current; this.backup = backup; }
    VocabFiles(AtomicFile current, AtomicFile backup) { this(atomic(current), atomic(backup)); }

    private static Store atomic(AtomicFile file) {
        return new Store() {
            public String read() throws IOException { return new String(file.readFully(), StandardCharsets.UTF_8); }
            public void write(String value) throws IOException {
                FileOutputStream out = file.startWrite();
                try {
                    out.write(value.getBytes(StandardCharsets.UTF_8));
                    // AtomicFile logs some finish failures rather than throwing.
                    out.getFD().sync();
                } catch (IOException e) { file.failWrite(out); throw e; }
                file.finishWrite(out);
                if (!value.equals(read())) throw new IOException("Write verification failed");
            }
        };
    }

    String readBackup() throws IOException { return backup.read(); }

    /** Public for JNI; null means verified durable success, otherwise no publication. */
    public String save(String before, String after) {
        try { backup.write(before); } catch (IOException e) { return "Backup could not be saved. Import was not applied."; }
        try { current.write(after); return null; } catch (IOException e) {
            try {
                current.write(before);
                return "Import could not be saved. Previous vocabulary restored; backup retained.";
            } catch (IOException rollback) {
                return "Import was not applied in memory. Storage recovery failed; restore the retained previous-import backup before restarting.";
            }
        }
    }
}
