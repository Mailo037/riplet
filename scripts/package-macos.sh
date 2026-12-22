#!/bin/bash
# Builds Riplet.app and the disk image on a Mac with Apple silicon. Run it from the project folder.
# The app brings its own small program for Whisper models, because there is no official one to download.
# More options go to Tauri, for example --config.
set -euo pipefail
export MACOSX_DEPLOYMENT_TARGET=13.3
whisper=306c88f4d1286aec1bf96e544632897886af5501 # v1.9.2
target=aarch64-apple-darwin
program="src-tauri/binaries/whisper-cli-$target"
work="src-tauri/target/whisper.cpp"

if [ ! -x "$program" ]; then
  if [ ! -d "$work/.git" ]; then
    git init -q "$work"
    git -C "$work" remote add origin https://github.com/ggml-org/whisper.cpp
  fi
  git -C "$work" fetch -q --depth 1 origin "$whisper"
  git -C "$work" checkout -q "$whisper"
  cmake -S "$work" -B "$work/build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_ARCHITECTURES=arm64 \
    -DBUILD_SHARED_LIBS=OFF -DGGML_NATIVE=OFF -DGGML_OPENMP=OFF -DGGML_METAL_EMBED_LIBRARY=ON \
    -DWHISPER_BUILD_TESTS=OFF -DWHISPER_BUILD_SERVER=OFF -DWHISPER_SDL2=OFF
  cmake --build "$work/build" --parallel --target whisper-cli
  mkdir -p src-tauri/binaries
  cp "$work/build/bin/whisper-cli" "$program"
  cp "$work/LICENSE" src-tauri/binaries/LICENSE-whisper.cpp.txt
fi

npm run tauri -- build --ci --target "$target" \
  --config '{"bundle":{"externalBin":["binaries/whisper-cli"],"resources":{"binaries/LICENSE-whisper.cpp.txt":"LICENSE-whisper.cpp.txt"}}}' "$@"
