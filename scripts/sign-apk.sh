#!/usr/bin/env bash
set -euo pipefail
unsigned=android/app/build/outputs/apk/release/app-release-unsigned.apk
apk="dist/tipiti-${TIPITI_VERSION:?}.apk"
tools="${ANDROID_HOME:?}/build-tools/36.0.0"
for abi in arm64-v8a x86_64; do
  unzip -tq "$unsigned" "lib/$abi/libtipiti_jni.so"
done
umask 077
key=$(mktemp)
trap 'rm -f -- "$key"' EXIT
printf '%s' "${ANDROID_KEYSTORE_BASE64:?}" | base64 --decode > "$key"
unset ANDROID_KEYSTORE_BASE64
"$tools/apksigner" sign --ks "$key" --ks-key-alias "${ANDROID_KEY_ALIAS:?}" \
  --ks-pass env:ANDROID_STORE_PASSWORD --key-pass env:ANDROID_KEY_PASSWORD \
  --v4-signing-enabled false --out "$apk" "$unsigned"
"$tools/apksigner" verify --verbose "$apk"
