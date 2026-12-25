# Using Riplet

[Set up the engines and models](getting-started.md) before your first dictation.

This guide names the keys of a Windows keyboard. On a Mac, **Win** is **⌘ command** and **Alt** is **⌥ option**. **Ctrl+B** in the window is **⌘B**. On Linux **Win** is **Super**, and some desktops need [another shortcut](getting-started.md#install-on-linux).

## Record in any app

Place the cursor in your document. Press **Ctrl+Win** to start and again to finish. You can also use the small bar above the taskbar. The microphone on **Home** saves the result in History for you to copy. If you dictate again in the same window without typing in between, Riplet puts a space in front.

In **Settings → Recording**, choose a microphone and language. **Auto-detect** recognizes every language in the list except Afrikaans. If words come out in another language or alphabet, choose yours instead. Accuracy differs: Italian, German, English and French work best, while Danish, Croatian and Estonian need more corrections.

**Afrikaans** needs one more download of about 600 MB, offered right below the language. It uses a second speech engine, so your words appear after you stop speaking. The engine uses your graphics card if it can. Without one, a sentence can take from several seconds to most of a minute. Expect more corrections than in English or German. The Afrikaans model writes without capitals and punctuation. The text cleanup adds them, so leave **Fast mode** off.

You can switch to **Ctrl+Alt+Space** or **Ctrl+Shift+Space** and choose how the shortcut works.

- **Tap to toggle** starts and stops recording on separate presses.
- **Hold to talk** records until you release the shortcut.
- **Tap or hold** accepts both. A press of at least 300 milliseconds counts as a hold.

Press **Esc** to cancel during recording. Pause and resume from the small bar or Scratchpad. Hold the small bar and drag it to any edge or corner of the screen; it stays there and stands upright on the left and right. You can also pick its place under **Settings → Recording → Bar position**. Right-click it to open the main window, switch to the compact bar or quit Riplet. The live transcript appears in the small bar. On Home, the start button changes to **Stop dictation**. Each recording can contain up to 30 minutes of audio. The timer stops while paused. **Lower other audio** turns down active playback on the default output while recording. Playback returns to its previous volume on pause or stop, unless you adjusted it yourself. **Play sounds** gives a short, quiet sound when recording starts or stops and when something goes wrong. It is on by default.

While the speech model is still loading, the small bar tells you to keep talking, for example **Getting ready. Keep talking.** Nothing you say in that time is lost.

If the speech engine stops during a recording, Riplet restarts it and transcribes the whole recording again.

## Choose a speech model

Pick one under **Settings → Models → Speech recognition**.

| Model | Size | Languages | Words while you speak |
| --- | --- | --- | --- |
| Nemotron 3.5 ASR 0.6B · Recommended | 742 MB | All in the list except Afrikaans | Yes |
| Parakeet TDT 0.6B v3 | 714 MB | 25 European languages, detected by itself. Adds punctuation. | On a fast graphics card |
| Nemotron English 0.6B | 700 MB | English | Yes |
| Whisper small | 264 MB, plus the Whisper engine | All in the list, with more mistakes | No |
| Whisper large v3 turbo | 574 MB, plus the Whisper engine | All in the list | No |

Whisper uses your graphics card if it can. Without one, Turbo can take longer than you spoke. If your model does not know the chosen dictation language, Riplet tells you before it records.

## Use a server or an API

Riplet works without the internet. If your PC is slow, another computer can do the work. Open **Settings → Models → Servers and APIs** and choose who does it, separately for speech recognition and text cleanup:

- **OpenAI** or **Groq**: paste your API key. The provider may charge you.
- **Own server**: enter the address of a PC or server that runs the models, for example `http://192.168.1.20:8080`. Every program with the OpenAI format works, such as llama.cpp, Ollama or LocalAI. For speech it needs `/v1/audio/transcriptions`, for text `/v1/chat/completions`.

Press **Connect** and choose a model. **This device** switches back.

Recordings or text then leave your PC and go to that server, and to no other. With text cleanup that includes text you select for voice editing. Your history stays on your PC. The system stores the API key encrypted, and Riplet sends it only to the server it was entered for. Addresses outside your own network need `https://`.

Your words appear after you stop. Long recordings are sent in pieces while you speak. If the server cannot be reached, the recording waits in History under **Not finished**. There you can try again or discard it.

## Write and insert text

**Settings → Writing** controls the following options.

| Action | How to use it |
| --- | --- |
| Paste last dictation | Place the cursor where the text belongs and press **Ctrl+Alt+Shift+V**. |
| Fast mode | Dictate with just the speech model. You can clean up the text in History later with a text model. On Android this is on from the start, because the cleanup takes a phone too long. |
| Insert text | Choose direct typing or a temporary clipboard paste. Clipboard paste requires empty or plain-text contents. Riplet tries to restore those contents unless you copied something else. **Paste and keep** leaves your text there, so you can paste it again. |
| App styles · Beta | Enter an executable name such as `outlook.exe`. Default, Formal and Chat use the text model even in Fast mode. Verbatim skips cleanup. |
| Translation · Beta | Speak any supported language and choose English or German for the result. Press **Ctrl+Alt+Shift+T** to start and again to finish. Check names, numbers and meaning before inserting. Ordinary dictation keeps the spoken language. |
| Voice editing · Beta | Enable it, select up to 4,000 characters in a supported app and press **Ctrl+Alt+Shift+E**. Say how to change the selection and press the shortcut again. |
| AI prompts · Beta | Enable it, then hold **Shift** together with your shortcut, for example **Ctrl+Win+Shift**. With **Ctrl+Shift+Space** the extra key is **Alt**. Riplet writes what you said as a prompt for an AI: the task first, then your details as a list. |

**Voice editing can replace text in another app.** Compare both versions. Riplet checks the selected text again before replacing it. If the selection changed or the app does not expose it to other programs, use **Copy result** when available. Discarding a preview leaves the document unchanged.

**AI prompts** go straight into the app in front, without a preview. You can press the extra key at the start, while you speak or when you stop, and the small bar then shows **AI**. On Linux with Wayland, press it at the start. It also works in Fast mode, but needs a text model. The clear structure needs Qwen3.5 4B or larger, or a server. Smaller models mostly just tidy up your words and can get details wrong. Under **Model for prompts** you can keep the model of the text cleanup or choose and download another one only for prompts. It runs on your PC, even if a server does the text cleanup. Your own words stay in History.

Riplet never presses Enter alone for a line break, because that would send the message in a chat. Even with direct typing it pastes a text with several lines and then restores the clipboard. On Windows, if the clipboard holds an image, files or formatted text, Riplet types the text with Shift+Enter instead and leaves the clipboard alone. Tabs are typed as Tab.

**Lists** appear when you name three or more things or steps in a row. This needs Qwen3.5 4B or larger, or a server. Counting with "erstens, zweitens" or "firstly, secondly" makes a numbered list with every model, also in Fast mode.

**Numbers** you say in German or English are written as digits, also in Fast mode: "fünfundzwanzig" becomes 25. Words that do not count anything, such as "one of them", stay words. The Verbatim style keeps every number as a word.

## Words, snippets and notes

- **Dictionary → Words** pairs spoken phrases with preferred spellings, also in Fast mode.
- **Dictionary → Snippets** stores exact text up to 10,000 characters. Say the trigger alone, for example “my signature”. Links and line breaks stay intact.
- **Scratchpad** keeps your notes and saves them as you write. Open the list to switch or search (**Ctrl+F**), and press **+** or **Ctrl+N** for a new note. Move over a note in the list to pin it to the top, delete it or open it in a window of its own. **Ctrl+Shift+N** opens one more blank window. A note is open in one window at a time. A deleted note can be brought back for a few seconds. Dictated words appear at the cursor while you speak. Select text and choose **Improve** to correct and smooth it. With **Translate to** turned on in Settings, you can translate the selection too, and the small arrow next to it offers more languages. Check translations into a language you do not speak: small text models get some of them wrong. Both run on your PC and can be undone. Pin the window to keep it above others. In **Settings → Privacy**, enable **Learn from corrections** (Beta) for single-word suggestions inside Scratchpad. You decide whether to add each suggestion to the dictionary.

## Review and recover text

**History** lets you search, copy, replay and delete dictations. Open an entry to compare its raw and cleaned text. Use the three dots for more: **Clean up again** uses the stored words. **Transcribe again** uses saved audio and lets you change the language. Review the new version before saving it as a separate entry.

Use **Import audio** or drop one file onto the main window. Choose WAV, MP3, FLAC, M4A with AAC, or OGG with Vorbis. Files can be up to 250 MB and 30 minutes. Review the text, then copy, save or discard it. The source file stays in place.

If the system blocks insertion, copy the result from History. If ordinary speech recognition fails, look for a recovery recording under **Not finished**. When cleanup fails, Riplet inserts your words without it and says why. **Clean up again** in History does it later. If the microphone disconnects, Riplet finishes with everything it heard until then. During long ordinary recordings it saves unfinished words locally every few seconds. After an interruption they can appear in History as raw text.

## Storage and startup

In **Settings → Privacy**, set separate time limits for text and audio. Shortening a limit can delete existing items immediately. Expiring a dictation removes its attached audio too. Turning off **Save audio** stops saving new successful recordings. Failed dictations still keep recovery audio until a successful retry or the audio limit. **Forever** disables that expiry limit. Cleanup runs on startup, when limits change and hourly while running.

In **Settings → Models → Engines**, **Keep models loaded** (Beta) can shorten repeat starts. It uses additional memory for 2, 5 or 10 idle minutes. **Always** also loads the models when Riplet starts and keeps them until you quit, so the first dictation does not wait either. Whisper models are not kept loaded. The text model stays loaded only on a supported GPU and up to 1.5 GB in size, which includes Qwen3.5 0.8B and 2B. On Android it stays loaded without a GPU too, and both models load as soon as the keyboard opens.

Riplet speaks English, German, Spanish, French, Italian, Polish, Portuguese, Russian, Japanese and Chinese. It follows the system until you pick one under **Settings → General → App language**. This changes menus, buttons and messages, not the language you dictate in.

**Settings → General** also controls the theme and whether Riplet opens at sign-in. Closing the main window leaves Riplet in the notification area, or in the menu bar of a Mac. Click its icon to reopen it or right-click and choose **Quit Riplet**. Press **Ctrl+B** to collapse or expand the sidebar.
