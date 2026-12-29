#!/usr/bin/env bash
# Builds Tipiti.app for this Mac: scripts/build-macos-app.sh [folder]
# (default: build/macos). Needs macOS 14.4 or later, Xcode, Rust and CMake.
#
# The signature is ad hoc unless TIPITI_SIGN_IDENTITY names a certificate. With
# an ad hoc one macOS sees each build as another app, and asks again for the
# microphone and for the computer's sound.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out="${1:-$root/build/macos}"
app="$out/Tipiti.app"
target="${CARGO_TARGET_DIR:-$root/desktop/target}"

(cd "$root/desktop" && cargo build --release --locked)
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/desktop/Cargo.toml" | head -1)"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licenses"
cp "$target/release/tipiti-desktop" "$app/Contents/MacOS/tipiti"
sed "s/@VERSION@/$version/" "$root/packaging/macos/Info.plist" > "$app/Contents/Info.plist"

icons="$(mktemp -d)/tipiti.iconset"
mkdir "$icons"
for size in 16 32 128 256 512; do
  for scale in 1 2; do
    suffix=$([ "$scale" = 2 ] && echo "@2x" || true)
    sips -z $((size * scale)) $((size * scale)) "$root/packaging/macos/app.tipiti.png" \
      --out "$icons/icon_${size}x${size}$suffix.png" > /dev/null
  done
done
iconutil -c icns -o "$app/Contents/Resources/tipiti.icns" "$icons"
rm -r "$(dirname "$icons")"

licenses="$app/Contents/Resources/licenses"
cp "$root/LICENSE" "$licenses/tipiti.txt"
cp "$root/desktop/assets/AdwaitaSans-LICENSE.txt" "$licenses/adwaita-sans.txt"
cp "$root/desktop/assets/rune-LICENSE.txt" "$licenses/rune.txt"
cp "$root/src/assets/fonts/JetBrainsMono-OFL.txt" "$licenses/jetbrains-mono.txt"
engine="$root/third_party/transcribe.cpp"
cp "$engine/LICENSE" "$licenses/transcribe.cpp.txt"
cp "$engine/ggml/LICENSE" "$licenses/ggml.txt"
cp "$engine/src/third_party/miniz/LICENSE" "$licenses/miniz.txt"
cp "$engine/src/third_party/silero_vad/LICENSE" "$licenses/silero-vad.txt"

codesign --force --sign "${TIPITI_SIGN_IDENTITY:--}" "$app"
codesign --verify --strict "$app"
echo "$app"
