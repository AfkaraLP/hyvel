[Hex for Android](https://github.com/anomalyco/hex/tree/6019293ef704560bc7084c242cd75e63eba5f10b/android/app/src/main/cpp)
provides the Whisper and Parakeet JNI libraries in `cpp/`. CMake pins
both native dependencies by revision and SHA-256. Hyvel disables automatic
compiler cache detection in both builds because a Mise shim can exist
without the cache program.

When updating the libraries, check the Java native method declarations
and update the third-party notices.
