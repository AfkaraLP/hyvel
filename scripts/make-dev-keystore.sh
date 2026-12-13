#!/usr/bin/env bash
# Create the local development signing identity. Never commit .signing/ and
# never use this key as a public release/update identity.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p .signing
chmod 700 .signing
KS=.signing/dev.p12
[[ -e $KS ]] && { echo "$KS already exists"; exit 0; }
PASS=$(head -c 24 /dev/urandom | base64 | tr -d '/+=')
keytool -genkeypair -storetype PKCS12 -keystore "$KS" -storepass "$PASS" \
  -alias hyvel-dev -keyalg RSA -keysize 3072 -validity 3650 \
  -dname "CN=Hyvel development - not for release, O=Hyvel"
cat > .signing/dev-signing.properties <<P
storeFile=.signing/dev.p12
storePassword=$PASS
keyAlias=hyvel-dev
keyPassword=$PASS
P
chmod 600 .signing/*
keytool -list -v -keystore "$KS" -storepass "$PASS" | grep -E 'Owner|SHA256'
