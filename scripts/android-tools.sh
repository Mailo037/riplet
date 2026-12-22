#!/usr/bin/env bash
# Adds what the Android build needs on a GitHub runner or a computer with the Android SDK.
set -euo pipefail

NDK=29.0.14206865
MANAGER="$(ls -d "$ANDROID_HOME"/cmdline-tools/*/bin/sdkmanager | sort -V | tail -1)"
yes | "$MANAGER" --licenses > /dev/null 2>&1 || true
"$MANAGER" --install "ndk;$NDK" "platforms;android-37.0" "build-tools;37.0.0" > /dev/null
rustup target add aarch64-linux-android x86_64-linux-android
if [ -n "${GITHUB_ENV:-}" ]; then
  echo "NDK_HOME=$ANDROID_HOME/ndk/$NDK" >> "$GITHUB_ENV"
  command -v ninja > /dev/null || sudo apt-get install -y -qq ninja-build
else
  echo "Set NDK_HOME to $ANDROID_HOME/ndk/$NDK"
fi
