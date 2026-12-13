package supply.notes.devkeyboard;

/** The loudness of the latest PCM window, for display only. Never modifies recorded audio. */
final class VoiceSignal {
    static final int RATE = 16000;

    /** RMS of `count` samples (DC removed) in dBFS, -120 for silence. */
    static float loudness(short[] pcm, int count) {
        if (count < 0 || count > pcm.length) throw new IllegalArgumentException("Invalid audio window");
        if (count == 0) return -120;
        double mean = 0, energy = 0;
        for (int i = 0; i < count; i++) mean += pcm[i];
        mean /= count;
        for (int i = 0; i < count; i++) {
            double v = (pcm[i] - mean) / 32768.0;
            energy += v * v;
        }
        return energy <= 0 ? -120 : (float) Math.max(-120, 10 * Math.log10(energy / count));
    }
}
