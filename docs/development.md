# Developing Riplet

Riplet uses Tauri 2, Rust, React, and plain CSS. The primary target is Windows.

## Run on Windows

Install Node.js with npm, Rust with the MSVC toolchain, Visual Studio C++ build tools, the Windows SDK, and the WebView2 Runtime. From the project root, run

```powershell
npm ci
npm run desktop
```

The Windows helper locates the compiler and SDK. Follow [first-time setup](getting-started.md) to install the engines and models. Run `npm run setup:runtimes` for automatic GPU detection or `npm run setup:runtimes -- -Backend cpu` for CPU only. The script checks pinned SHA-256 hashes for NeMo-Speech.cpp v0.3.1 and llama.cpp b13550 before extraction. It records the selected devices in `%LOCALAPPDATA%\app.riplet.desktop\runtimes\runtimes.json`. Scripted installation leaves model downloads to Settings.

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

For the optional streaming and cleanup test, set `RIPLET_TEST_AUDIO` to a German WAV containing the words “Anna” and “Donnerstag”. Install the recommended models first. In a configured MSVC shell run `cargo test --manifest-path src-tauri/Cargo.toml --lib german_dictation_with_real_engines -- --ignored --nocapture`. Set `RIPLET_TEST_LIVE=1` to feed the WAV in real time and measure the delay between the last frame and the corrected text. The test prints both transcripts, so use a non-sensitive sample.

## How dictation works

The microphone streams audio to NeMo-Speech.cpp over loopback. Partial transcripts arrive through `dictation-state`. Audio meters listen separately for `microphone-level`. Riplet saves the raw text to SQLite before sending structured chat messages to the local llama.cpp server. A configured `llama-cli.exe` path resolves to its sibling `llama-server.exe`.

With the recommended Nemotron and Qwen3.5 0.8B pair on CUDA, Riplet loads only the speech model during live recognition. The text model starts after the recording ends, so a recording does not keep both models in memory at once. Only the completed transcript is submitted for cleanup. Fast mode skips this step. Larger text models, CPU engines and file imports load sequentially. Ordinary recordings keep mono 16-bit PCM at up to 16 kHz. A failed speech recognition attempt preserves recovery audio under the audio retention policy. Cancellation stops local inference processes. The speech model can stay loaded for a limited time when **Keep speech model loaded** is enabled.

Catalog downloads are verified with SHA-256. Model availability checks the GGUF header. Win32 input sends Unicode text and line breaks to the remembered window. Windows focus and elevation rules can prevent insertion.

## Interface

The main window, `#/overlay`, and `#/scratchpad` share one React entry point. Desktop calls go through `src/ipc.ts`. Shared state lives in `src/hooks.ts`, reusable controls in `src/ui`, and pages in `src/pages`. Home requests eight entries and word counts for the latest 200 dictations.

The window and taskbar icons follow Windows app mode. The in-app logo follows the selected theme. The executable uses the dark icon.

## Known limits and references

CPU speed depends on load. GPU support is in beta. The hardware probe checks device availability at setup time and does not guarantee every model fits. Automatic microphone replacement is pending. Voice editing requires an explicit Windows UI Automation text selection. See the [user guide](usage.md) for recording modes, retention, startup and clipboard behavior.

- [Design guide](../design.md)
- [Icon rules](ICONS.md)

## Publish a Windows release

Set the same stable version in package.json, src-tauri/tauri.conf.json and src-tauri/Cargo.toml. Run npm install --package-lock-only and npm run test:native to refresh both lockfiles. Run npm run build and commit the tested source before tagging it.

In PowerShell, load the original private key from protected storage and build the signed update.

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content "$HOME/.tauri/riplet.key" -Raw
try { npm run package:windows } finally { Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY }
```

Keep a secure backup of this key. Existing installations trust the matching public key in the Tauri configuration. The updater signature is separate from Windows Authenticode.

Push the commit and matching v-prefixed tag. Create a draft GitHub release for that tag and attach the x64 setup executable, its .sig and latest.json from src-tauri/target/release/bundle/nsis. Publish all three together as the latest stable release. Verify that https://github.com/Mailo037/riplet/releases/latest/download/latest.json returns the new version and the installer URL works without signing in.
