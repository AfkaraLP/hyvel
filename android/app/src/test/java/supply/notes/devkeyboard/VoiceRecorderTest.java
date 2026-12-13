package supply.notes.devkeyboard;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

import java.util.Arrays;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.function.BooleanSupplier;

/**
 * The microphone is always released, wherever a recording is stopped or
 * cancelled; one recording holds it at a time; a stop or the length limit
 * reports the end once, after every captured chunk. Synthetic audio only.
 */
public class VoiceRecorderTest {
    private final List<String> log = new CopyOnWriteArrayList<>();

    /** One scripted input per open(): optionally gated, stalling after `stallAfter` reads. */
    private class Mic implements VoiceRecorder.Source {
        volatile CountDownLatch gate;
        volatile int stallAfter = Integer.MAX_VALUE;
        volatile int opens;

        @Override public boolean permitted() { return true; }

        @Override public VoiceRecorder.Stream open() {
            int id = ++opens;
            log.add("open " + id);
            if (gate != null) await(gate);
            return new VoiceRecorder.Stream() {
                int reads;
                volatile boolean halted, closed;

                @Override public int read(short[] buf) {
                    if (++reads > stallAfter) {
                        while (!halted) sleep(2); // a stalled device until halted
                        return -3;
                    }
                    sleep(2);
                    Arrays.fill(buf, (short) 1);
                    return buf.length;
                }

                @Override public void halt() { halted = true; }

                @Override public void close() {
                    halted = true;
                    if (!closed) log.add("closed " + id);
                    closed = true;
                }
            };
        }
    }

    /** Records each chunk's size and the end. */
    private final class Listener implements VoiceRecorder.Listener {
        final List<String> events = new CopyOnWriteArrayList<>();

        @Override public void chunk(short[] chunk, int count) { events.add("chunk " + count); }

        @Override public void ended(String how, String failure) { events.add(how); }
    }

    private static void await(CountDownLatch l) {
        try { assertTrue("timed out", l.await(5, TimeUnit.SECONDS)); }
        catch (InterruptedException e) { throw new AssertionError(e); }
    }

    private static void sleep(long ms) {
        try { Thread.sleep(ms); } catch (InterruptedException ignored) { /* test */ }
    }

    private static boolean eventually(BooleanSupplier c) {
        long end = System.currentTimeMillis() + 3000;
        while (!c.getAsBoolean() && System.currentTimeMillis() < end) sleep(5);
        return c.getAsBoolean();
    }

    @Test public void aCancelReleasesTheMicrophoneWhereverTheRecordingIsAndReportsNothing() throws Exception {
        for (String where : new String[] {"opening", "reading"}) {
            Mic mic = new Mic();
            if (where.equals("opening")) mic.gate = new CountDownLatch(1);
            else mic.stallAfter = 0;
            Listener l = new Listener();
            VoiceRecorder.Take take = new VoiceRecorder(mic).start(1, 16000, l);
            assertTrue(eventually(() -> log.contains("open 1")));
            take.cancel();
            if (mic.gate != null) mic.gate.countDown();
            assertTrue(where, eventually(() -> log.contains("closed 1")));
            assertTrue(VoiceRecorder.awaitIdle());
            assertTrue(where + ": " + l.events, l.events.stream().noneMatch(e -> !e.startsWith("chunk")));
            log.clear();
        }
        // Waiting for the microphone: a cancel then means it never opens.
        Mic busy = new Mic(), next = new Mic();
        busy.stallAfter = 0;
        VoiceRecorder.Take first = new VoiceRecorder(busy).start(2, 16000, new Listener());
        assertTrue(eventually(() -> busy.opens == 1));
        new VoiceRecorder(next).start(3, 16000, new Listener()).cancel();
        first.stop();
        assertTrue(VoiceRecorder.awaitIdle());
        sleep(50);
        assertEquals("a cancelled recording never opened the microphone", 0, next.opens);
    }

    @Test public void stopReleasesAStalledReadAndEndsOnceAfterEveryChunk() {
        Mic mic = new Mic();
        mic.stallAfter = 3; // three chunks, then the input stalls
        Listener l = new Listener();
        VoiceRecorder.Take take = new VoiceRecorder(mic).start(1, 16000, l);
        assertTrue(eventually(() -> l.events.size() == 3));
        take.stop();
        assertTrue(eventually(() -> l.events.contains("stopped") && log.contains("closed 1")));
        sleep(50);
        String chunk = "chunk " + VoiceRecorder.READ_SAMPLES;
        assertEquals(List.of(chunk, chunk, chunk, "stopped"), l.events);
    }

    @Test public void theLengthLimitStopsTheRecordingAndTheNextWaitsForTheMicrophone() throws Exception {
        Mic mic = new Mic();
        Listener l = new Listener();
        new VoiceRecorder(mic).start(1, VoiceRecorder.READ_SAMPLES * 2 + 10, l);
        assertTrue(eventually(() -> l.events.contains("limit")));
        assertTrue(VoiceRecorder.awaitIdle());
        String chunk = "chunk " + VoiceRecorder.READ_SAMPLES;
        assertEquals(List.of(chunk, chunk, "chunk 10", "limit"), l.events);
        assertTrue(log.contains("closed 1"));
    }

    /** A call takes the microphone: the recording ends as silenced, not as silence to transcribe. */
    @Test public void aRecordingTheSystemSilencesEndsAndSaysSo() throws Exception {
        Mic mic = new Mic() {
            @Override public VoiceRecorder.Stream open() {
                VoiceRecorder.Stream real = super.open();
                return new VoiceRecorder.Stream() {
                    int reads;
                    @Override public int read(short[] buf) { reads++; return real.read(buf); }
                    @Override public void halt() { real.halt(); }
                    @Override public void close() { real.close(); }
                    @Override public boolean silenced() { return reads >= 12; }
                };
            }
        };
        Listener l = new Listener();
        new VoiceRecorder(mic).start(1, 16000 * 60, l);
        assertTrue(eventually(() -> l.events.contains("silenced")));
        assertTrue(VoiceRecorder.awaitIdle());
        assertEquals("the audio before it was kept", 20, l.events.size() - 1);
        assertTrue(log.contains("closed 1"));
    }

}
