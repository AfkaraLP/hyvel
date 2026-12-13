#!/usr/bin/env bash
# Confirm APKs are signed with the upgrade identity an installed build already
# trusts (an APK signed with any other key cannot upgrade it in place). The
# digest is the public signer certificate's: by default the maintainer's
# development identity; set HYVEL_UPGRADE_CERT_SHA256 to check your own.
# Usage: scripts/check-signer.sh APK...
set -euo pipefail
UPGRADE_CERT_SHA256=${HYVEL_UPGRADE_CERT_SHA256:-610fc6dc7aab71b3bb10055b4934b653fdabdc9107f94c907103282eb4f22970}
SDK=${ANDROID_HOME:-$HOME/Android/Sdk}
APKSIGNER=${APKSIGNER:-$SDK/build-tools/36.0.0/apksigner}
[[ -x $APKSIGNER ]] || { echo "apksigner not found at $APKSIGNER (mise run setup:android)" >&2; exit 2; }
(($#)) || { echo "usage: $0 APK..." >&2; exit 64; }
bad=0
for apk in "$@"; do
  digest=$("$APKSIGNER" verify --print-certs "$apk" 2>/dev/null \
    | sed -n 's/^Signer #1 certificate SHA-256 digest: //p' | head -1)
  if [[ $digest == "$UPGRADE_CERT_SHA256" ]]; then
    echo "ok   $apk: upgrade identity"
  else
    echo "FAIL $apk: ${digest:-unsigned or unverifiable} (want $UPGRADE_CERT_SHA256)"
    bad=1
  fi
done
exit $bad
