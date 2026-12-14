"""Verify Android can map the packaged native libraries on 16 KB pages."""
import os
from pathlib import Path
import subprocess
import sys
from zipfile import ZIP_STORED, ZipFile


def check_alignment(apk):
    sdk = Path(os.environ["ANDROID_HOME"])
    ndk = Path(os.environ.get("ANDROID_NDK_HOME") or sdk / "ndk/28.2.13676358")
    readelf = ndk / "toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-readelf"
    subprocess.run([sdk / "build-tools/36.0.0/zipalign", "-c", "-P", "16", "4", apk], check=True)
    with ZipFile(apk) as archive:
        for abi in ("arm64-v8a", "x86_64"):
            if f"lib/{abi}/libkeyboardcore.so" not in archive.namelist():
                raise SystemExit(f"Missing keyboard library for {abi}")
        for entry in archive.infolist():
            if not entry.filename.startswith("lib/") or not entry.filename.endswith(".so"):
                continue
            if entry.compress_type != ZIP_STORED:
                raise SystemExit(f"Compressed native library: {entry.filename}")
            headers = subprocess.check_output([readelf, "-lW", "-"], input=archive.read(entry))
            alignments = [
                int(line.split()[-1], 16) for line in headers.splitlines()
                if line.lstrip().startswith(b"LOAD ")
            ]
            if not alignments or min(alignments) < 16384:
                raise SystemExit(f"Expected 16 KB ELF alignment in {entry.filename}, got {alignments}")
    print(f"16 KB ZIP and ELF alignment verified for {apk}")


if __name__ == "__main__":
    check_alignment(sys.argv[1])
