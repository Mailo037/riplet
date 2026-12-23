#!/usr/bin/env bash
# Collects the engines of the desktop app for Android. Both get a name like a library,
# because Android only lets an app start programs from its library folder.
# NeMo-Speech.cpp has no Android build, so it is built here. llama.cpp offers one for phones,
# but not for the emulator (x86_64).
# Usage: scripts/android-engines.sh <arm64-v8a|x86_64> [output folder]
set -euo pipefail

ABI="$1"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUTPUT="$(realpath -m "${2:-$ROOT/src-tauri/gen/android/app/src/main/jniLibs/$ABI}")"
VERSION=v0.3.1
COMMIT_SENTENCEPIECE=31646a467d2051eb904e0b45de3a73e91fe1c1e3
NDK="${NDK_HOME:-${ANDROID_NDK_HOME:?Set NDK_HOME to the Android NDK}}"
WORK="${RIPLET_ENGINE_WORK:-$ROOT/src-tauri/target/android-engines}"
SOURCE="$WORK/nemo-speech-$VERSION"
DEPENDENCIES="$WORK/$ABI/sentencepiece"

# Every phone chip since 2018 has these instructions. Without them recognition is far too slow.
case "$ABI" in
  arm64-v8a) CPU=(-DGGML_CPU_ARM_ARCH=armv8.2-a+dotprod+fp16) ;;
  x86_64) CPU=(-DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_BMI2=ON) ;;
  *) echo "Unknown ABI: $ABI" >&2; exit 1 ;;
esac

ANDROID=(-G Ninja -DCMAKE_TOOLCHAIN_FILE="$NDK/build/cmake/android.toolchain.cmake"
  -DANDROID_ABI="$ABI" -DANDROID_PLATFORM=android-28 -DANDROID_STL=c++_static
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_FIND_ROOT_PATH_MODE_LIBRARY=BOTH -DCMAKE_FIND_ROOT_PATH_MODE_INCLUDE=BOTH)

# Warnings in the code of other projects would only hide our own.
QUIET=(-Wno-dev -Wno-deprecated -DCMAKE_C_FLAGS=-w -DCMAKE_CXX_FLAGS=-w)

mkdir -p "$WORK"
if [ ! -d "$SOURCE" ]; then
  git init --quiet "$SOURCE"
  git -C "$SOURCE" fetch --quiet --depth 1 https://github.com/NVIDIA/NeMo-Speech.cpp "refs/tags/$VERSION:refs/tags/$VERSION"
  git -C "$SOURCE" checkout --quiet "$VERSION"
  git -C "$SOURCE" submodule update --quiet --init --depth 1 llama.cpp third_party/cpp-httplib
fi
if [ ! -d "$WORK/sentencepiece" ]; then
  git init --quiet "$WORK/sentencepiece"
  git -C "$WORK/sentencepiece" fetch --quiet --depth 1 https://github.com/google/sentencepiece.git "$COMMIT_SENTENCEPIECE"
  git -C "$WORK/sentencepiece" checkout --quiet FETCH_HEAD
fi

# The same settings as scripts/build_sentencepiece_static.sh of NeMo-Speech.cpp.
cmake -S "$WORK/sentencepiece" -B "$WORK/$ABI/sentencepiece-build" "${QUIET[@]}" "${ANDROID[@]}" \
  -DSPM_BUILD_TEST=OFF -DSPM_ENABLE_SHARED=OFF -DSPM_ENABLE_TCMALLOC=OFF
cmake --build "$WORK/$ABI/sentencepiece-build" --target sentencepiece-static
install -D -m 0644 "$WORK/$ABI/sentencepiece-build/src/libsentencepiece.a" "$DEPENDENCIES/lib/libsentencepiece.a"
install -D -m 0644 "$WORK/sentencepiece/src/sentencepiece_processor.h" "$DEPENDENCIES/include/sentencepiece_processor.h"

# The program and its library both contain ggml. Each has to use its own copy, because Android stops
# a program that cleans up the same lock twice.
cmake -S "$SOURCE" -B "$WORK/$ABI/engine" "${QUIET[@]}" "${ANDROID[@]}" "${CPU[@]}" \
  -DNEMO_SPEECH_DEPENDENCY_PREFIX="$WORK/$ABI" -DBUILD_SHARED_LIBS=OFF -DNEMO_SPEECH_GGML_PATCHED=ON \
  -DNEMO_SPEECH_BUILD_TTS=OFF -DNEMO_SPEECH_BUILD_HTTP=ON -DNEMO_SPEECH_BUILD_MIC_CAPTURE=OFF \
  -DGGML_NATIVE=OFF -DGGML_OPENMP=OFF -DGGML_CCACHE=OFF \
  "-DCMAKE_CXX_STANDARD_LIBRARIES=-latomic -lm -llog -Wl,-Bsymbolic-non-weak"
cmake --build "$WORK/$ABI/engine" --target nemo-speech

STRIP="$(echo "$NDK"/toolchains/llvm/prebuilt/*/bin/llvm-strip)"
mkdir -p "$OUTPUT"
"$STRIP" -o "$OUTPUT/libnemo-speech.so" "$WORK/$ABI/engine/bin/nemo-speech"
"$STRIP" -o "$OUTPUT/libnemo_speech_asr.so" "$WORK/$ABI/engine/bin/libnemo_speech_asr.so"

LLAMA=b13550
if [ "$ABI" != arm64-v8a ]; then
  [ -d "$WORK/llama.cpp" ] || git clone --quiet --depth 1 --branch "$LLAMA" https://github.com/ggml-org/llama.cpp "$WORK/llama.cpp"
  cmake -S "$WORK/llama.cpp" -B "$WORK/$ABI/llama" "${QUIET[@]}" "${ANDROID[@]}" "${CPU[@]}" -DBUILD_SHARED_LIBS=OFF \
    -DGGML_NATIVE=OFF -DGGML_OPENMP=OFF -DGGML_CCACHE=OFF -DLLAMA_OPENSSL=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_UI=OFF -DLLAMA_USE_PREBUILT_UI=OFF
  cmake --build "$WORK/$ABI/llama" --target llama-server
  "$STRIP" -o "$OUTPUT/libllama-server.so" "$WORK/$ABI/llama/bin/llama-server"
  exit
fi
LLAMA_SHA256=d03888fcb088c886dbbbbd23fe9cbaca9b1fd1f2fe69c6d17c2c40728d89a961
ARCHIVE="$WORK/llama-$LLAMA.tar.gz"
if [ ! -f "$ARCHIVE" ]; then
  curl -fsSL --retry 3 -o "$ARCHIVE.part" \
    "https://github.com/ggml-org/llama.cpp/releases/download/$LLAMA/llama-$LLAMA-bin-android-arm64.tar.gz"
  mv "$ARCHIVE.part" "$ARCHIVE"
fi
echo "$LLAMA_SHA256  $ARCHIVE" | sha256sum --check --quiet
rm -rf "$WORK/llama" && mkdir "$WORK/llama"
tar -xzf "$ARCHIVE" -C "$WORK/llama" --strip-components=1
"$STRIP" -o "$OUTPUT/libllama-server.so" "$WORK/llama/llama-server"
for file in "$WORK/llama"/lib{llama-server-impl,llama-common,llama,mtmd,ggml,ggml-base,ggml-cpu-*}.so; do
  "$STRIP" -o "$OUTPUT/$(basename "$file")" "$file"
done
