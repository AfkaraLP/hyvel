"""Give artifacts a stable layout independent of AGP's build-tree paths."""
import shutil
from pathlib import Path

from check_apk import check_alignment

out = Path(".reports/apks")
out.mkdir(parents=True, exist_ok=True)
source = Path("android/app/build/outputs/apk/release/app-release-unsigned.apk")
if not source.is_file():
    raise SystemExit(f"Unsigned CI APK missing: {source}")
check_alignment(source)
shutil.copyfile(source, out / source.name)
print("Collected the keyboard APK")
