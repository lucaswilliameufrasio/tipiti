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

# Prefer public downloads: shared runners can get 403 from the anonymous API.
# Both projects reuse "continuous"; fall back to the pinned ID if it moved.
fetch() {
  local repo=$1 file=$2 id=$3 digest=$4
  local dest="$stage/$repo"
  if curl -fsSL --retry 3 "https://github.com/AppImage/$repo/releases/download/continuous/$file" -o "$dest" &&
     echo "$digest  $dest" | sha256sum --check; then
    return 0
  fi
  echo "Retrying $repo with asset ID $id" >&2
  curl -fsSL --retry 3 -H 'Accept: application/octet-stream' \
    "https://api.github.com/repos/AppImage/$repo/releases/assets/$id" -o "$dest"
  echo "$digest  $dest" | sha256sum --check
}
fetch appimagetool appimagetool-x86_64.AppImage 715388534 e8c1169c4af66c3184d7ee110713d4be04befe671fa358e2c1591ee840553b03
fetch type2-runtime runtime-x86_64 657374641 617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46
chmod +x "$stage/appimagetool"
bash scripts/install-linux.sh "${CARGO_TARGET_DIR:-desktop/target}/release/tipiti-desktop" "$app"
ln -s usr/bin/tipiti "$app/AppRun"
cp packaging/linux/app.tipiti.desktop packaging/macos/app.tipiti.png "$app/"
ARCH=x86_64 "$stage/appimagetool" --appimage-extract-and-run \
  --mksquashfs-opt=-processors --mksquashfs-opt=2 \
  --runtime-file "$stage/type2-runtime" "$app" "$out"
"$out" --appimage-extract-and-run --version
