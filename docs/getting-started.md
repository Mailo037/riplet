# Get started

## Install on Windows

Download the x64 setup executable from the [latest release](https://github.com/Mailo037/riplet/releases/latest) and run it. Windows may show an unknown publisher warning. For later releases, go to **Settings → General → Check for updates**. Choose **Install and restart** to download the update. Riplet verifies its signature before installation.

## Install on a Mac

This version is in beta. You need a Mac with Apple silicon (M1 or newer) and macOS 13.3 or newer. Download the `.dmg` file from the [latest release](https://github.com/Mailo037/riplet/releases/latest), open it and drag Riplet into **Applications**.

Riplet has no Apple certificate yet, so macOS stops the first start:

1. Open Riplet once and close the warning.
2. Open **System Settings → Privacy & Security**, scroll down and click **Open Anyway** next to Riplet.

The introduction then asks for two permissions. **Microphone** lets Riplet hear you. **Accessibility** lets it notice the shortcut and type into other apps. After an update macOS may ask for Accessibility again. If the switch is already on but Riplet can’t type, remove Riplet from the list with **−** and allow it again.

The shortcut is **⌃ control + ⌘ command**. Riplet lives in the menu bar near the clock.

## Install on Linux

This version is in beta. You need a 64-bit Intel or AMD computer with Ubuntu 22.04, Debian 12, Fedora 38 or anything newer. The [latest release](https://github.com/Mailo037/riplet/releases/latest) has two files:

- **`.deb`** for Ubuntu, Debian and Linux Mint. Open it with the software center or run `sudo apt install ./Riplet_*_amd64.deb`.
- **`.AppImage`** for every other system. Allow it to run in the file properties or with `chmod +x`, then open it. Some systems need the package `libfuse2` or `fuse-libs` for it.

Both update under **Settings → General → Check for updates**. The `.deb` asks for your password.

The shortcut depends on the desktop. **Settings → Recording** shows only what works on yours:

- **X11**, for example Linux Mint and Xfce: **Ctrl+Super**, as on Windows.
- **Wayland** with KDE Plasma 6, GNOME 48 or newer: **Ctrl+Alt+Space**. The desktop asks once whether Riplet may register its shortcuts and, after your first dictation, whether it may control input devices. Riplet types your text with that. Allow both.
- **Older Wayland desktops**, for example Ubuntu 24.04 and KDE Plasma 5: apps can’t listen for shortcuts there. Add one in the keyboard settings of your desktop that runs `riplet --toggle`. For an AppImage, use its full path instead of `riplet`. Press it to start and again to finish.

## Install on Android

This version is in beta and was not yet tried with a real microphone. You need a phone from about 2019 or newer with Android 9 or newer, 6 GB of memory and 2 GB of free space. Download the `.apk` file from the [latest release](https://github.com/Mailo037/riplet/releases/latest) and open it. Android asks once whether your browser may install apps.

On a phone Riplet is a keyboard. The introduction opens the right settings for you: turn on **Riplet**, then choose it. After that, tap the orange button in any app and speak. Tap again when you are done. The key on the left goes back to your other keyboard.

New versions: **Settings → General → Check for updates**, then **Install**. Riplet downloads and installs them itself. The first time Android asks whether Riplet may install apps. Your history and models stay.

## Set up

You’ll need a microphone and an internet connection for the initial downloads. If you’re starting from source, follow the [build instructions](development.md) to launch Riplet.

Riplet opens with a short introduction. It downloads what Riplet needs, tests your microphone and lets you try a first dictation. You can continue while it downloads. If you stop, the next try continues from there. Leave the introduction at any time and open it again under **Settings → General → Introduction**.

To do the same in Settings:

1. Open **Settings → Models** and click **Set up** next to **Recommended**. Riplet installs missing engines, checks existing files and selects both models together. If the pair already shows **In use**, skip this step.
2. Expand **Engines** to check your hardware. Automatic setup tries Vulkan for speech and text on compatible GPUs with at least 4 GB of memory. On a Mac it uses Metal, on Linux the same Vulkan engines as on Windows. Each engine can run on CPU. A CUDA text engine from an earlier version stays in use. GPU support is in beta. If dictation stalls, select **Use CPU**. **Detect GPU** tries automatic setup again.
3. Open **Settings → Recording**. Choose a microphone and click **Test**. Speak for three seconds. Riplet discards the test audio.

The recommended models are Nemotron 3.5 ASR 0.6B (742 MB) and Qwen3.5 0.8B (533 MB). Allow about 1.27 GB for the models plus engine files. The GPU setup downloads about 54 MB of engines and the CPU setup about 36 MB. Allow about 2 GB of free space in total.

For a smaller setup choose **Engines → CPU only** before downloading models. Open **Model library** to choose individual models. You can install Nemotron by itself and enable **Settings → Writing → Fast mode** for speech-only dictation. For more complex edits or translation, try Qwen3.5 2B (1.28 GB). The 4B and 9B versions are also available. The user guide [compares the speech models](usage.md#choose-a-speech-model). Select **Use** to switch to an installed model or enter compatible paths under **Own files**. Switching keeps your other files.

## Try your first dictation

Open Notepad, or TextEdit on a Mac, and click in a blank document. Double-tap the shortcut, **Ctrl+Win** or **⌃⌘**, say “Remember to call Maya tomorrow,” then press it once more. Keep that window in front until the text appears.

If the text doesn’t appear, open **History** and copy your dictation. See the [user guide](usage.md) for shortcuts and recovery options.
