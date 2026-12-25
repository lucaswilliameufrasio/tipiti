#!/usr/bin/env bash
# Builds libtipiti_jni.so (engine + transcribe.cpp + ggml, static libc++) for
# the Android ABIs and drops them where the module's Gradle picks them up.
#
#   scripts/build-engine-android.sh            # arm64-v8a and x86_64
#   ABIS="x86_64" scripts/build-engine-android.sh
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
sdk="${ANDROID_HOME:-$HOME/Android/Sdk}"
ndk="${ANDROID_NDK_HOME:-$sdk/ndk/27.0.12077973}"
abis="${ABIS:-arm64-v8a x86_64}"
out="$root/Modules/Tipiti/android/jniLibs"

if [ ! -f "$ndk/build/cmake/android.toolchain.cmake" ]; then
  echo "NDK não encontrado em $ndk (defina ANDROID_NDK_HOME)" >&2
  exit 1
fi

for abi in $abis; do
  build="$root/build/android-$abi"
  extra=()
  case "$abi" in
    arm64-v8a)
      # ARMv8.2 with dotprod and fp16: every mainstream phone core since
      # Cortex-A55/A75 (2017). Older cores would crash with SIGILL.
      extra+=(-DGGML_NATIVE=OFF "-DGGML_CPU_ARM_ARCH=armv8.2-a+dotprod+fp16")
      ;;
    x86_64)
      # Emulator only. Conservative ISA so any host CPU runs it.
      extra+=(-DGGML_NATIVE=OFF -DTRANSCRIBE_X86_CONSERVATIVE=ON)
      ;;
  esac
  cmake -S "$root/engine" -B "$build" -G Ninja \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_TOOLCHAIN_FILE="$ndk/build/cmake/android.toolchain.cmake" \
    -DANDROID_ABI="$abi" -DANDROID_PLATFORM=android-26 -DANDROID_STL=c++_static \
    -DTIPITI_BUILD_TOOLS=OFF -DTIPITI_BUILD_JNI=ON \
    -DTRANSCRIBE_METAL=OFF -DGGML_OPENMP=OFF "${extra[@]}"
  cmake --build "$build" --target tipiti_jni
  mkdir -p "$out/$abi"
  cp "$build/libtipiti_jni.so" "$out/$abi/"
  "$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip" --strip-unneeded "$out/$abi/libtipiti_jni.so"
  ls -la "$out/$abi/libtipiti_jni.so"
done
