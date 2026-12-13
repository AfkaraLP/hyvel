package supply.notes.devkeyboard;

import android.content.Context;

import java.io.File;
import java.io.IOException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.Consumer;

/**
 * The pinned clips on this phone (the core's list, `save_clips`): sealed
 * with AES-GCM under a Keystore key in no-backup storage, so no backup,
 * transfer or export carries them. Read once as the keyboard starts, then
 * written in order off the main thread (as hex's dd50a9f2 keeps clipboard
 * writes off keystrokes).
 */
final class PinnedClips {
    private static final String AAD = "hyvel-pinned-clips-v1";
    private static final ExecutorService IO = Executors.newSingleThreadExecutor(r -> new Thread(r, "hyvel-clips"));
    private final VoiceRecoveryFiles.Key key = () -> SecretStore.key(AAD);
    private final VoiceRecoveryFiles.Metadata file;

    PinnedClips(Context context) {
        file = VoiceRecoveryFiles.stored(new File(context.getNoBackupFilesDir(), "pinned-clips.enc"), 4 << 20);
    }

    /** The saved list ("[]" when none; an unreadable one is set aside, never overwritten). */
    void load(Consumer<String> loaded) {
        IO.execute(() -> {
            String list = "[]";
            try { list = VoiceRecoveryFiles.readList(file, key, AAD); }
            catch (IOException unreadable) { /* set aside */ }
            loaded.accept(list);
        });
    }

    /** A failed write leaves the clips pinned in memory; the next change writes again. */
    void save(String list) {
        IO.execute(() -> {
            try { VoiceRecoveryFiles.saveList(file, key, AAD, list); }
            catch (IOException failed) { /* kept in memory */ }
        });
    }
}
