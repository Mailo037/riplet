# Developing Riplet

Riplet uses Tauri 2, Rust, React, and plain CSS. It runs on Windows, Linux, Macs with Apple silicon and Android from the same code.

## Run on Windows

Install Node.js with npm, Rust with the MSVC toolchain, Visual Studio C++ build tools, the Windows SDK, and the WebView2 Runtime. From the project root, run

```powershell
npm ci
npm run desktop
```

The Windows helper locates the compiler and SDK. Follow [first-time setup](getting-started.md) to install the engines and models. Run `npm run setup:runtimes` for automatic GPU detection or `npm run setup:runtimes -- -Backend cpu` for CPU only. The script checks pinned SHA-256 hashes for NeMo-Speech.cpp v0.3.1 and llama.cpp b13550 before extraction. It records the selected devices in `%LOCALAPPDATA%\app.riplet.desktop\runtimes\runtimes.json`. Scripted installation leaves model downloads to Settings.

## Run on a Mac

Install Node.js with npm, Rust and the Xcode command line tools. Then run `npm ci` and `npm run tauri -- dev`. For the finished app and its disk image, install CMake too and run `scripts/package-macos.sh`. It also builds `whisper-cli` into the app, because there is no official macOS build to download. The files land in `src-tauri/target/macos-release`.

The app is signed without a certificate (`signingIdentity: "-"`). macOS ties permissions to that signature, so every new build has to be allowed again under **Privacy & Security → Accessibility**. An Apple Developer ID and notarization would solve this and the warning at the first start.

The [macOS workflow](../.github/workflows/macos.yml) runs the Rust tests, installs the real engines, builds the app and starts it. GitHub’s Macs cannot run models on Metal, so try a dictation on a real Mac.

## Run on Linux

Install Node.js with npm and Rust, then run `scripts/linux-packages.sh` for the libraries on Ubuntu or Debian. After that, `npm ci` and `npm run tauri -- dev` start Riplet. `npm run tauri -- build` makes the `.deb` and the AppImage in `src-tauri/target/release/bundle`. Without the signing key add `--config '{"bundle":{"createUpdaterArtifacts":false}}'`. Build a release on the oldest supported Ubuntu, because the files don’t run on systems older than the one that built them.

There are two ways to reach other apps. On X11 Riplet reads the keyboard with XInput 2 and types with XTEST. On Wayland its own windows run through XWayland, because only that lets the pill choose its place. The shortcut and the paste keys go through the desktop portals (`platform/linux/portal.rs`), so the desktop asks for permission. Riplet can’t see which app is in front on Wayland, so App styles don’t apply there.

The [Linux workflow](../.github/workflows/linux.yml) runs the Rust tests, installs the real engines, builds both packages and starts them. With an empty text field in focus, `cargo test --manifest-path src-tauri/Cargo.toml --lib typing_and_pasting -- --ignored` checks typing on X11. For Wayland, KWin can run in a window with `kwin_wayland --x11-display :0 --xwayland`, together with `xdg-desktop-portal` and `xdg-desktop-portal-kde`.

## Build for Android

You need Node.js, Rust, Java 21, CMake, Ninja and the Android SDK, with `ANDROID_HOME` set. `scripts/android-tools.sh` adds the rest and names the folder for `NDK_HOME`. Then:

```sh
npm ci
scripts/package-android.sh
```

The app is `src-tauri/target/android-release/Riplet_<version>_android.apk`, signed for tests.

- The pages, the Rust core, the models and the engines are the same as on a computer. `src/phone.css` adapts the layout, `src-tauri/src/platform/android` answers what differs, and `src-tauri/gen/android` holds the small Kotlin part.
- Riplet types as a keyboard. `Keyboard.kt` shows `src/Keyboard.tsx` in a web view, and `src/keyboardBridge.ts` takes the place of Tauri there. The keyboard page comes from the built app, so it stays empty with `tauri android dev`.
- During a download `Working.kt` keeps the app awake. Otherwise Android cuts its network when the screen goes off.
- `scripts/android-engines.sh` builds NeMo-Speech.cpp for Android and downloads llama.cpp. Both are programs that are named like libraries, because Android only starts programs from the library folder of an app.
- There is no Scratchpad, pill, shortcut, voice editing, translation or Whisper engine on Android yet, so Afrikaans does not work there.
- The [Android workflow](../.github/workflows/android.yml) builds the app and uses it once in an emulator, with real models. It keeps pictures and a video.
- Releases are signed with the secret `ANDROID_SIGNING_KEY` of the environment `release`: a PKCS12 file as Base64, with the password `riplet`. Phones refuse an update with another key, so keep a copy. Without the secret a release has no Android app.

## Build and test

| Command | Purpose |
| --- | --- |
| `npm run dev` | Run the frontend without desktop features |
| `npm run build` | Check TypeScript and build the frontend |
| `npm run test:native` | Run Rust tests |
| `npm run build:desktop` | Build frontend and native code without an installer |
| `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/native.ps1 compile` | Compile native code only |
| `node scripts/icons.mjs` | Regenerate the icons in `src-tauri/icons` and `public/icon.svg` |

Run the debug executable with `--diagnostics` to inspect the local setup without opening a window. Check changed pages in light and dark themes at 760 × 560. Verify microphone capture, both models, and insertion into Notepad on a Windows machine. Automated tests do not cover the full dictation flow.

Pull requests build the frontend and run the Rust tests on [Windows](../.github/workflows/test.yml), [macOS](../.github/workflows/macos.yml) and [Linux](../.github/workflows/linux.yml). To check main without a pull request, start only the Windows tests with `gh workflow run test.yml --ref main`.

Languages marked `extra` in `src/languages.ts` use Whisper through `src-tauri/src/whisper.rs` instead of the main speech engine. Its engine and model are pinned there and in `model_config.rs`. `.github/workflows/afrikaans.yml` builds both and publishes them as a prerelease when an `afrikaans-*` tag is created. Never mark that release as latest, because the updater reads the latest one. The Windows workflow transcribes a real Afrikaans clip with them. Selected Whisper models use the same engine.

The interface texts live in `src/i18n`. `t('English text')` looks up the translation, and the English text is the key. `de.ts` lists every text, and the build fails if another language misses one. Texts with a number can have several forms, picked by `count`. Rust sends its messages in English; the ones people see are listed in `messages.ts`, and `translate` turns them into the app language. The words for the tray and the file picker are in `src-tauri/src/words.rs`. To add a language, copy `de.ts`, translate it, and add its code to `src/i18n/index.ts` and `words.rs`. The Rust tests check that both lists match.

`speech_engine` in `model_config.rs` picks how a speech model gets its audio, by file name. Nemotron hears the microphone directly. Parakeet reads finished audio only, so `src-tauri/src/pieces.rs` cuts the recording at pauses after 20 seconds and reads the open piece again for the live words. `speech_languages` lists what a model knows.

For the optional streaming and cleanup test, set `RIPLET_TEST_AUDIO` to a German WAV containing the words “Anna” and “Donnerstag”. Install the recommended models first. In a configured MSVC shell run `cargo test --manifest-path src-tauri/Cargo.toml --lib german_dictation_with_real_engines -- --ignored --nocapture`. Set `RIPLET_TEST_LIVE=1` to feed the WAV in real time and measure the delay between the last frame and the corrected text. Set `RIPLET_TEST_SPEECH_MODEL` to a GGUF file to test another speech model. The test prints both transcripts, so use a non-sensitive sample. The test `an_engine_that_is_kept_ready_listens_at_once` checks **Keep models loaded → Always**.

To compare a cold and a preloaded text engine, set `RIPLET_TEST_LLAMA` to a `llama-server` path and `RIPLET_TEST_TEXT_MODEL` to a GGUF file. Then run `cargo test --manifest-path src-tauri/Cargo.toml --lib preloaded_text -- --ignored --nocapture`.

## How dictation works

The microphone streams audio to NeMo-Speech.cpp over loopback. Partial transcripts arrive through `dictation-state`. Audio meters listen separately for `microphone-level`. Riplet saves the raw text to SQLite before sending structured chat messages to the local llama.cpp server. A configured `llama-cli.exe` path resolves to its sibling `llama-server.exe`.

Text models up to 1.5 GB on a GPU load while the user is still speaking and read the cleanup instructions in advance. Only the completed transcript is submitted for cleanup. If that early load fails, Riplet stops the idle speech engine and starts the text engine once more. Both models are in memory during such a recording. Fast mode skips the text model. Larger text models, CPU engines and file imports load sequentially. Ordinary recordings keep mono 16-bit PCM at up to 16 kHz. A failed speech recognition attempt preserves recovery audio under the audio retention policy. Cancellation stops local inference processes, but a loaded speech engine stays when it is kept warm. Both models can stay loaded for a limited time or always when **Keep models loaded** is enabled. Changing a model, an engine or this setting stops the idle engines.

Catalog downloads are verified with SHA-256. Model availability checks the GGUF or Whisper header. Win32 input sends Unicode text and line breaks to the remembered window. Windows focus and elevation rules can prevent insertion.

`src-tauri/src/remote.rs` replaces the local engines when **Servers and APIs** is on. It speaks the OpenAI format, follows no redirects and allows plain HTTP only inside the own network. Speech goes out in the pieces from `pieces.rs`, each one once. API keys live in the Windows Credential Manager under the origin of the server (`secrets.rs`), never in SQLite or the web view. To test a real server, set `RIPLET_TEST_SERVER` and, if needed, `RIPLET_TEST_SERVER_KEY` and `RIPLET_TEST_SERVER_MODEL`. Then run `cargo test --manifest-path src-tauri/Cargo.toml --lib a_real_server_answers -- --ignored --nocapture`. With `RIPLET_TEST_AUDIO` it tests speech instead of text.

## Interface

The main window, `#/overlay`, and `#/scratchpad` share one React entry point. Desktop calls go through `src/ipc.ts`. Shared state lives in `src/hooks.ts`, reusable controls in `src/ui`, and pages in `src/pages`. Home requests eight entries and word counts for the latest 200 dictations.

The window and taskbar icons follow Windows app mode. The in-app logo follows the selected theme. The executable uses the dark icon.

## Known limits and references

CPU speed depends on load. GPU support is in beta. The hardware probe checks device availability at setup time and does not guarantee every model fits. Automatic microphone replacement is pending. Voice editing requires an explicit Windows UI Automation text selection. See the [user guide](usage.md) for recording modes, retention, startup and clipboard behavior.

- [Design guide](../design.md)
- [Icon rules](ICONS.md)

## Publish a release

One tag builds and updates every system together.

Set the same stable version in package.json, src-tauri/tauri.conf.json and src-tauri/Cargo.toml. Run `npm install --package-lock-only` and `cargo update --workspace --manifest-path src-tauri/Cargo.toml` to refresh both lockfiles. Neither of them builds anything. Run npm run build and commit the tested source before tagging it.

Push main and a matching stable tag such as `v0.1.1`. The [release workflow](https://github.com/Mailo037/riplet/actions/workflows/release.yml) has one build job per system. Each one runs the native tests and hands over its files as an artifact named `release-<system>`. When all of them are done, the publish job signs the files, verifies the signatures and publishes everything with one `latest.json`. If one system fails, nothing is published. The tag can also come from a release made on GitHub: mark it as a **pre-release**, and the workflow adds the files and then makes it the latest release. Until then the updater keeps offering the previous version. To add a system, add a build job and list it under `needs` of the publish job. If it updates itself, add its file to `updates` in `scripts/update-manifest.mjs` too. Only tag pushes publish. Use **Run workflow** on main to test the full build and signing process without publishing.

The GitHub environment `release` allows main and v-prefixed tags. Its `TAURI_SIGNING_PRIVATE_KEY` secret is passed only to the signing step of the publish job. Keep a secure offline backup of the original key. Existing installations trust the matching public key in the Tauri configuration. Updater signatures are separate from Windows Authenticode.

For local builds, set TAURI_SIGNING_PRIVATE_KEY in the process environment and run `npm run package:windows`. It builds the Windows installer and checks its signature. It writes no `latest.json`, because that file must name every system. Clear the variable afterwards.
