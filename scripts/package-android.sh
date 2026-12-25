#!/usr/bin/env bash
# Builds the Android app. Without a key it is signed for tests, like every build on a computer.
# Usage: scripts/package-android.sh [arm64-v8a|x86_64] [output file]
# With RIPLET_ANDROID_UNSIGNED=1 it stays unsigned, so that the release can sign it.
set -euo pipefail

cd "$(dirname "$0")/.."
ABI="${1:-arm64-v8a}"
VERSION="$(node -p "require('./package.json').version")"
OUTPUT="${2:-src-tauri/target/android-release/Riplet_${VERSION}_android.apk}"
case "$ABI" in
  arm64-v8a) TARGET=aarch64 ;;
  x86_64) TARGET=x86_64 ;;
  *) echo "Unknown ABI: $ABI" >&2; exit 1 ;;
esac
TOOLS="$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)"
GRADLE=src-tauri/gen/android/app

# One app holds the engines for one kind of processor. They are only built again if something changed.
BUILT=src-tauri/target/android-engines.txt
WANTED="$ABI $(sha256sum < scripts/android-engines.sh)"
if [ "$(cat "$BUILT" 2>/dev/null)" != "$WANTED" ] || [ ! -d "$GRADLE/src/main/jniLibs/$ABI" ]; then
  rm -rf "$GRADLE/src/main/jniLibs"
  scripts/android-engines.sh "$ABI"
  mkdir -p src-tauri/target
  echo "$WANTED" > "$BUILT"
fi
# Android ends the page when memory runs out. Without an answer it would end the keyboard, too.
# wry puts this into its own class for the page.
export WRY_RUSTWEBVIEWCLIENT_CLASS_EXTENSION='
    override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
        Host.window?.recreate()
        return true
    }'
# Tauri's own Gradle file uses an old Android function. Only that message is left out.
npm run tauri -- android build --ci --apk --target "$TARGET" 2>&1 | grep --line-buffered -vE \
  -e '^w: .*/tauri-[^/]*/mobile/android/build\.gradle\.kts:.* is deprecated\.' \
  -e '^This class is not used for the public extensions in AGP when android\.newDsl=true'

mkdir -p "$(dirname "$OUTPUT")"
"$TOOLS/zipalign" -f -P 16 4 "$GRADLE/build/outputs/apk/universal/release/app-universal-release-unsigned.apk" "$OUTPUT"
[ -z "${RIPLET_ANDROID_UNSIGNED:-}" ] || exit 0
KEY="$HOME/.android/debug.keystore"
if [ ! -f "$KEY" ]; then
  mkdir -p "$(dirname "$KEY")"
  keytool -genkeypair -keystore "$KEY" -storepass android -keypass android -alias androiddebugkey \
    -keyalg RSA -keysize 2048 -validity 10000 -dname 'CN=Android Debug,O=Android,C=US'
fi
"$TOOLS/apksigner" sign --ks "$KEY" --ks-pass pass:android "$OUTPUT"
rm -f "$OUTPUT.idsig"
echo "$OUTPUT"
