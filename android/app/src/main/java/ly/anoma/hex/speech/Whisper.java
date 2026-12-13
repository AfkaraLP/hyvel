package ly.anoma.hex.speech;

import android.content.res.AssetManager;

/** Package and signatures match Hex's JNI exports. */
public final class Whisper {
    static { System.loadLibrary("hexspeech"); }
    private Whisper() {}
    public static native long load(AssetManager assets, String file);
    public static native void free(long handle);
    public static native byte[] decode(long handle, boolean small, short[] pcm, int count, int threads,
            String language, boolean translate, String prompt, long job);
    public static native void abort(long job);
}
