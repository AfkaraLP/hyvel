package supply.notes.devkeyboard;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.concurrent.atomic.AtomicLong;

import ly.anoma.hex.speech.Parakeet;
import ly.anoma.hex.speech.Whisper;

/** Optional weights are immutable and private. The packaged Tiny model works on first launch. */
record SpeechModel(String id, String label, int size, String digest, String path) {
    static final SpeechModel SMALL = new SpeechModel("whisper", "Whisper Small", 190085487,
            "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
            "ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q5_1.bin");
    static final SpeechModel ENGLISH = new SpeechModel("parakeet", "Parakeet", 135373280,
            "7dd44c74a331d788a4e5f8b16913b3feb29ced22cf5613aad0e0f6cd30516296",
            "handy-computer/parakeet-tdt_ctc-110m-gguf/resolve/1c3f0d5378fdd358905cc410a93ed9e64f52d170/parakeet-tdt_ctc-110m-Q8_0.gguf");

    File file(File dir) { return new File(dir, id + "-" + digest.substring(0, 12)); }
    boolean ready(File dir) { return file(dir).length() == size; }

    /** One download at a time, independent of activity recreation. Never holds an activity or any audio. */
    static final class Download {
        static volatile Download latest;
        final SpeechModel model;
        volatile int percent;
        volatile boolean cancelled, complete;
        volatile String error;

        Download(SpeechModel model) { this.model = model; }

        static synchronized void start(SpeechModel model, File dir) {
            if (latest != null && !latest.complete) return;
            Download job = new Download(model);
            latest = job;
            new Thread(() -> job.fetch(dir), "hyvel-model").start();
        }

        private void fetch(File dir) {
            try {
                HttpURLConnection c = (HttpURLConnection) new URL("https://huggingface.co/" + model.path).openConnection();
                try {
                    c.setConnectTimeout(15000);
                    c.setReadTimeout(30000);
                    c.setUseCaches(false);
                    if (c.getResponseCode() != 200 || !"https".equals(c.getURL().getProtocol())) throw new IOException();
                    try (InputStream in = c.getInputStream()) { install(in, dir); }
                } finally { c.disconnect(); }
            } catch (IOException | SecurityException e) {
                if (!cancelled) error = "Download failed. Check your connection and free space, then try again.";
            } finally { complete = true; }
        }

        void install(InputStream in, File dir) throws IOException {
            File tmp = new File(dir, model.id + ".part");
            try {
                MessageDigest hash = MessageDigest.getInstance("SHA-256");
                byte[] buf = new byte[65536];
                int total = 0;
                try (FileOutputStream out = new FileOutputStream(tmp)) {
                    for (int n; !cancelled && (n = in.read(buf)) != -1;) {
                        total += n;
                        if (total > model.size) throw new IOException();
                        hash.update(buf, 0, n);
                        out.write(buf, 0, n);
                        percent = (int) (100L * total / model.size);
                    }
                }
                if (cancelled) return;
                if (total != model.size || !EngineData.hex(hash.digest()).equals(model.digest)) throw new IOException();
                Files.move(tmp.toPath(), model.file(dir).toPath(), StandardCopyOption.ATOMIC_MOVE);
            } catch (NoSuchAlgorithmException e) { throw new AssertionError(e); }
            finally { tmp.delete(); }
        }
    }

    private static final AtomicLong JOBS = new AtomicLong();

    /** Hex's JNI engines share process state. Serialize even across an IME restart. */
    static synchronized String transcribe(VoiceClient.Call call, android.content.res.AssetManager assets,
            File dir, String engine, String language, short[] audio) {
        if (call.cancelled()) return "";
        SpeechModel model = switch (engine) {
            case "tiny" -> null;
            case "whisper" -> SMALL;
            case "parakeet" -> ENGLISH;
            default -> throw new IllegalArgumentException("Unknown offline model");
        };
        if (model != null && !model.ready(dir)) throw new IllegalArgumentException("Download the model in Dictation");
        String path = model == null ? null : model.file(dir).getPath();
        long job = JOBS.incrementAndGet();
        int threads = Math.min(4, Runtime.getRuntime().availableProcessors());
        boolean english = model == ENGLISH;
        try {
            long handle = english ? Parakeet.load(path, threads) : Whisper.load(assets, path);
            if (handle == 0) throw new IllegalArgumentException("Could not open the speech model");
            try {
                if (!call.onAbort(() -> { if (english) Parakeet.abort(job); else Whisper.abort(job); })) return "";
                byte[] decoded = english ? Parakeet.decode(handle, audio, audio.length, null, job)
                        : Whisper.decode(handle, model == SMALL, audio, audio.length, threads,
                                language.replace('_', ','), false, null, job);
                if (decoded == null) throw new IllegalArgumentException("Offline transcription failed");
                try {
                    int end = decoded.length;
                    // Parakeet appends word timings after the first line.
                    if (english) for (int i = 0; i < end; i++) if (decoded[i] == '\n') end = i;
                    return new String(decoded, 0, end, java.nio.charset.StandardCharsets.UTF_8).trim();
                } finally { java.util.Arrays.fill(decoded, (byte) 0); }
            } finally {
                call.onAbort(null);
                if (english) Parakeet.free(handle); else Whisper.free(handle);
            }
        } catch (LinkageError e) { throw new IllegalArgumentException("Offline transcription unavailable"); }
    }
}
