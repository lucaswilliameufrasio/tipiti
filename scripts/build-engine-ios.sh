#!/usr/bin/env bash
# Builds TipitiEngine.xcframework (engine + transcribe.cpp + ggml, static) for
# iPhone and for the simulator, where Modules/Tipiti/Package.swift links it.
# Needs macOS with Xcode and CMake.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/Modules/Tipiti/ios-engine/TipitiEngine.xcframework"
headers="$root/build/ios-headers"

rm -rf "$headers"
mkdir -p "$headers"
cp "$root/engine/include/tipiti_engine.h" "$headers/"
printf 'module TipitiEngine {\n  header "tipiti_engine.h"\n  export *\n}\n' > "$headers/module.modulemap"

frameworks=()
for sdk in iphoneos iphonesimulator; do
  build="$root/build/$sdk"
  # ARMv8.2 with dotprod and fp16: iPhone 11 and later. Transcriber.swift
  # refuses to load the engine on older ones. CPU only, because iOS does not
  # let an app use the GPU while it is in the background.
  cmake -S "$root/engine" -B "$build" \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_SYSTEM_NAME=iOS -DCMAKE_OSX_SYSROOT="$sdk" \
    -DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_OSX_DEPLOYMENT_TARGET=16.0 \
    -DTIPITI_BUILD_TOOLS=OFF \
    -DTRANSCRIBE_METAL=OFF -DGGML_OPENMP=OFF \
    -DGGML_NATIVE=OFF "-DGGML_CPU_ARM_ARCH=armv8.2-a+dotprod+fp16"
  cmake --build "$build" --target tipiti_engine -j "$(sysctl -n hw.ncpu)"
  rm -f "$build/libTipitiEngine.a"
  find "$build" -name '*.a' -print0 | xargs -0 xcrun libtool -static -no_warning_for_no_symbols -o "$build/libTipitiEngine.a"
  frameworks+=(-library "$build/libTipitiEngine.a" -headers "$headers")
done

rm -rf "$out"
mkdir -p "$(dirname "$out")"
xcodebuild -create-xcframework "${frameworks[@]}" -output "$out"
