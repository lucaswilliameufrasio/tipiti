#!/usr/bin/env bash
set -euo pipefail
out=${1:?output AppImage path}
stage=$(mktemp -d "${TMPDIR:-/tmp}/tipiti.XXXXXXXX")
cleanup() {
  if ! findmnt -rno TARGET | grep -F "$stage/"; then
    rm -r --one-file-system -- "$stage"
  fi
}
trap cleanup EXIT
app="$stage/Tipiti.AppDir"

# Both projects reuse the "continuous" tag. Pin the assets and verify before use.
fetch() {
  curl -fsSL --retry 3 -H 'Accept: application/octet-stream' \
    "https://api.github.com/repos/AppImage/$1/releases/assets/$2" -o "$stage/$1"
  echo "$3  $stage/$1" | sha256sum --check
}
fetch appimagetool 715388534 e8c1169c4af66c3184d7ee110713d4be04befe671fa358e2c1591ee840553b03
fetch type2-runtime 657374641 617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46
chmod +x "$stage/appimagetool"
bash scripts/install-linux.sh "${CARGO_TARGET_DIR:-desktop/target}/release/tipiti-desktop" "$app"
ln -s usr/bin/tipiti "$app/AppRun"
cp packaging/linux/app.tipiti.desktop packaging/macos/app.tipiti.png "$app/"
ARCH=x86_64 "$stage/appimagetool" --appimage-extract-and-run \
  --mksquashfs-opt=-processors --mksquashfs-opt=2 \
  --runtime-file "$stage/type2-runtime" "$app" "$out"
"$out" --appimage-extract-and-run --version
