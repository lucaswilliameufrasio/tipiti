#!/usr/bin/env bash
# Stage the same files for makepkg and AppImage, from the repository root.
set -euo pipefail
prefix="${2:?missing staging directory}/usr"
install -Dm755 "$1" "$prefix/bin/tipiti"
install -Dm644 packaging/linux/app.tipiti.desktop -t "$prefix/share/applications"
install -Dm644 packaging/linux/app.tipiti.svg -t "$prefix/share/icons/hicolor/scalable/apps"
licenses="$prefix/share/licenses/tipiti"
engine=third_party/transcribe.cpp
install -Dm644 LICENSE -t "$licenses"
install -Dm644 desktop/assets/AdwaitaSans-LICENSE.txt "$licenses/adwaita-sans.txt"
install -Dm644 desktop/assets/rune-LICENSE.txt "$licenses/rune.txt"
install -Dm644 src/assets/fonts/JetBrainsMono-OFL.txt "$licenses/jetbrains-mono.txt"
install -Dm644 "$engine/LICENSE" "$licenses/transcribe.cpp.txt"
install -Dm644 "$engine/ggml/LICENSE" "$licenses/ggml.txt"
install -Dm644 "$engine/src/third_party/miniz/LICENSE" "$licenses/miniz.txt"
install -Dm644 "$engine/src/third_party/silero_vad/LICENSE" "$licenses/silero-vad.txt"
