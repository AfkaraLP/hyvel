#!/usr/bin/env bash
# Build the pinned Hex JNI engines separately so JVM tests need no CMake or NDK.
set -euo pipefail
cd "$(dirname "$0")/.."
sdk=${ANDROID_HOME:-"$HOME/Android/Sdk"}
ndk=${ANDROID_NDK_HOME:-"$sdk/ndk/28.2.13676358"}
bin="$sdk/cmake/3.22.1/bin"
export CMAKE_BUILD_PARALLEL_LEVEL=${CMAKE_BUILD_PARALLEL_LEVEL:-2}
for abi in arm64-v8a x86_64; do
    build="target/speech/$abi"
    "$bin/cmake" -S third_party/hex/cpp -B "$build" -G Ninja -DCMAKE_MAKE_PROGRAM="$bin/ninja" \
        -DCMAKE_TOOLCHAIN_FILE="$ndk/build/cmake/android.toolchain.cmake" -DCMAKE_BUILD_TYPE=Release -DGGML_CCACHE=OFF \
        -DANDROID_ABI="$abi" -DANDROID_PLATFORM=android-31 -DANDROID_STL=c++_static -DANDROID_SUPPORT_FLEXIBLE_PAGE_SIZES=ON
    "$bin/cmake" --build "$build" --target hexspeech hexenglish
    mkdir -p "android/app/src/main/jniLibs/$abi"
    for lib in libhexspeech.so libhexenglish.so; do
        "$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip" --strip-unneeded \
            -o "android/app/src/main/jniLibs/$abi/$lib" "$build/$lib"
    done
done

# Same pinned, offline starter model as Hex. Keep it out of Git.
dir=android/app/build/generated/whisper/assets
mkdir -p "$dir"
file="$dir/whisper-tiny.bin"
hash=818710568da3ca15689e31a743197b520007872ff9576237bda97bd1b469c3d7
verify() { printf '%s  %s\n' "$hash" "$1" | sha256sum --status -c -; }
if [[ ! -f $file ]] || ! verify "$file"; then
    tmp=$(mktemp "$dir/.tiny.XXXXXXXX")
    trap 'rm -f -- "$tmp"' EXIT
    curl -fsSL --proto '=https' --retry 2 --connect-timeout 20 --max-time 180 \
        https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-tiny-q5_1.bin -o "$tmp"
    verify "$tmp" || { echo "Whisper Tiny checksum mismatch" >&2; exit 1; }
    mv "$tmp" "$file"
fi
