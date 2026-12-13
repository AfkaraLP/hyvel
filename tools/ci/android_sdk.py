"""Pinned SDK provisioning invoked only by `mise run setup:android`."""
import os
import subprocess
from pathlib import Path

sdk = Path(os.environ["ANDROID_HOME"]).resolve()
sdk.mkdir(parents=True, exist_ok=True)
command = ["sdkmanager", f"--sdk_root={sdk}"]
# sdkmanager reads multiple prompts; avoid the SIGPIPE status of `yes | ...`.
subprocess.run(command + ["--licenses"], input="y\n" * 100, text=True, check=True)
subprocess.run(command + ["platforms;android-36", "build-tools;36.0.0", "ndk;28.2.13676358", "cmake;3.22.1"], check=True)
