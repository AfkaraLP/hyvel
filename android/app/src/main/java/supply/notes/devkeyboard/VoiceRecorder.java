package supply.notes.devkeyboard;

import android.Manifest;
import android.content.Context;
import android.content.pm.PackageManager;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioFormat;
import android.media.AudioManager;
import android.media.AudioRecord;
import android.media.MediaRecorder;

import java.io.IOException;
import java.util.Arrays;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;

/**
 * Records 16 kHz mono PCM16 on its own thread, handing each chunk to the
 * listener (the encrypted journal); nothing is kept in memory. One recording
 * holds the microphone at a time in the whole process: a new one waits until
 * the previous one released it and its listener finished. The microphone is
 * released whenever a recording stops, is cancelled, fails, reaches its limit
 * or is silenced by the system.
 *
 * Android 10+ shares the microphone by policy, not by error: while a call
 * (Discord, a phone call) captures, another app's ordinary capture keeps
 * running but receives silence. An input method gets no exception for
 * VoIP calls (only the current IME during an RTT call, with
 * VOICE_RECOGNITION). So the recording asks the platform every half second
 * whether it is silenced, and ends with `silenced` instead of recording zeros
 * that would be transcribed as "no speech".
 */
final class VoiceRecorder {
    interface Listener {
        /** The microphone is open. */
        default void ready() {}
        /** The latest window's loudness (dBFS). */
        default void loudness(float db) {}
        /** The next `count` samples of `chunk` (reused: copy them). */
        void chunk(short[] chunk, int count) throws IOException;
        /**
         * Capture ended without a cancel: `how` is stopped | limit | silenced
         * | failed (`failure` says why).
         */
        void ended(String how, String failure);
    }

    /** Where audio comes from: the microphone, or a fake in tests. */
    interface Source {
        boolean permitted();
        /** Opens and starts the input, or throws. */
        Stream open();
    }

    interface Stream {
        /** Blocking read; negative on failure. */
        int read(short[] buf);
        /** Stops the input without releasing it: a blocked read returns. */
        void halt();
        /** Stops and releases the input. */
        void close();
        /** The system gives this capture silence (another app, such as a call, has the microphone). */
        default boolean silenced() { return false; }
    }

    static final int READ_SAMPLES = VoiceSignal.RATE / 20;
    /** Held from before the microphone opens until the listener heard the end. */
    private static final Semaphore MIC = new Semaphore(1);
    private static final long WAIT_MS = 3000;

    /** One recording. Stop keeps what was captured; cancel ends it silently. */
    static final class Take {
        final long ticket;
        private boolean stopped, cancelled, released;
        private Stream stream;

        Take(long ticket) { this.ticket = ticket; }

        void stop() { end(false); }
        void cancel() { end(true); }

        private synchronized void end(boolean cancel) {
            cancelled |= cancel;
            stopped = true;
            Stream s = released ? null : stream;
            if (s != null) new Thread(s::halt, "hyvel-voice-halt").start(); // unblock a stalled read
        }

        synchronized boolean stopped() { return stopped; }
        synchronized boolean cancelled() { return cancelled; }

        /** False if cancelled while the input opened. */
        private synchronized boolean publish(Stream s) {
            stream = s;
            return !cancelled;
        }

        /** Exactly once per opened input. */
        private synchronized void release() {
            if (stream == null || released) return;
            released = true;
            stream.close();
        }
    }

    private final Source source;

    VoiceRecorder(Context context) { this(new MicSource(context)); }

    VoiceRecorder(Source source) { this.source = source; }

    /** Records up to `limit` samples on a new thread. */
    Take start(long ticket, int limit, Listener listener) {
        Take take = new Take(ticket);
        new Thread(() -> record(take, limit, listener), "hyvel-voice-record").start();
        return take;
    }

    /** Waits until no recording holds the microphone or is still saving its end. */
    static boolean awaitIdle() throws InterruptedException {
        if (!MIC.tryAcquire(WAIT_MS, TimeUnit.MILLISECONDS)) return false;
        MIC.release();
        return true;
    }

    private void record(Take take, int limit, Listener listener) {
        boolean held = false;
        String how = "stopped", failure = null;
        short[] chunk = new short[READ_SAMPLES];
        try {
            held = MIC.tryAcquire(WAIT_MS, TimeUnit.MILLISECONDS);
            if (!held) failure = "Microphone busy: the previous recording did not stop";
            else if (!source.permitted()) failure = "Microphone permission is needed: open Hyvel settings › Voice";
            if (failure != null || take.cancelled()) return;
            Stream in;
            try {
                in = source.open();
            } catch (SecurityException e) {
                failure = "Microphone permission is needed";
                return;
            } catch (RuntimeException e) {
                failure = "Microphone unavailable";
                return;
            }
            try {
                if (!take.publish(in)) return;
                listener.ready();
                for (int n = 0, reads = 0; !take.stopped(); ) {
                    if (n >= limit) { how = "limit"; break; }
                    if (reads++ % 10 == 0 && in.silenced()) { how = "silenced"; break; }
                    int r = in.read(chunk);
                    if (take.cancelled()) return;
                    if (r < 0) {
                        if (!take.stopped()) failure = "Microphone read failed";
                        break;
                    }
                    r = Math.min(r, limit - n);
                    if (r == 0) continue;
                    listener.loudness(VoiceSignal.loudness(chunk, r));
                    listener.chunk(chunk, r);
                    n += r;
                }
            } catch (IOException e) {
                failure = "Recording paused: recovery storage unavailable";
            } catch (RuntimeException e) {
                failure = "Microphone unavailable";
            } finally {
                take.release();
            }
        } catch (InterruptedException e) {
            failure = "Microphone busy: the previous recording did not stop";
        } finally {
            Arrays.fill(chunk, (short) 0);
            try {
                if (!take.cancelled()) listener.ended(failure != null ? "failed" : how, failure);
            } finally {
                if (held) MIC.release();
            }
        }
    }

    /** The device microphone with transient exclusive audio focus. */
    private static final class MicSource implements Source {
        private final Context context;

        MicSource(Context context) { this.context = context; }

        @Override public boolean permitted() {
            return context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED;
        }

        @Override public Stream open() {
            AudioManager am = context.getSystemService(AudioManager.class);
            AudioFocusRequest focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_EXCLUSIVE)
                    .setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ASSISTANT)
                            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
                    .build();
            am.requestAudioFocus(focus);
            AudioRecord rec = null;
            try {
                // Rechecked on the capture thread: the catch also releases focus.
                if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED)
                    throw new SecurityException("microphone permission missing");
                int min = AudioRecord.getMinBufferSize(VoiceSignal.RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT);
                rec = new AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION, VoiceSignal.RATE,
                        AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, Math.max(min, VoiceSignal.RATE));
                if (rec.getState() != AudioRecord.STATE_INITIALIZED) throw new IllegalStateException("uninitialized");
                rec.startRecording();
            } catch (RuntimeException e) {
                if (rec != null) rec.release();
                am.abandonAudioFocusRequest(focus);
                throw e;
            }
            AudioRecord r = rec;
            return new Stream() {
                @Override public int read(short[] b) { return r.read(b, 0, b.length); }

                @Override public boolean silenced() {
                    android.media.AudioRecordingConfiguration c = r.getActiveRecordingConfiguration();
                    return c != null && c.isClientSilenced();
                }


                @Override public void halt() {
                    try { r.stop(); } catch (IllegalStateException ignored) { /* released or never started */ }
                }

                @Override public void close() {
                    halt();
                    r.release();
                    am.abandonAudioFocusRequest(focus);
                }
            };
        }
    }
}
