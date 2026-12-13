[Hex for Android](https://github.com/anomalyco/hex/tree/6019293ef704560bc7084c242cd75e63eba5f10b/android/app/src/main/cpp)
provides the two JNI speech engines in `cpp/`. We disable automatic compiler cache discovery in both builds so a Mise shim cannot masquerade as an installed compiler cache.
Its CMake project pins the two native dependencies by revision and SHA-256.
Keep the Native API declarations and notices in sync when updating.
