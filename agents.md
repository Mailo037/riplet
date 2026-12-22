# Notes for AI agents

- Stack: Tauri 2, Rust, React, plain CSS. Keep it. Windows first, then Linux, macOS and Android.
- Read `design.md` before changing anything the user sees, and `docs/ICONS.md` before adding an icon.
- For icon changes, update `src/ui/iconCatalog.ts`, rebuild with `npm run icons:catalog` and verify with `npm run icons:check`.
- `src/ipc.ts` is the only place that talks to Rust. `src/hooks.ts` holds shared state.
- Everything that differs between Windows, Linux, macOS and Android lives in `src-tauri/src/platform/`, one folder per system with the same functions. The rest of the Rust code never asks which system it runs on. The interface asks `src/platform.ts`.
- Three windows share one page: main, `#/overlay`, `#/scratchpad`. On Android there is only the main one, and `#/keyboard` runs inside the keyboard.
- Android has no interface of its own. Kotlin only registers the keyboard and passes calls on (`src-tauri/gen/android`). The phone layout of the pages is in `src/phone.css`. A change to colours, texts or icons must never need a second place.
- `shell.rs` says where a dictation shows its progress and puts its text, so `DictationManager` works for the windows and for the keyboard.
- The small bar must use `toggleDictationHere`, so the text goes into the app in front.
- The pill grows inside a window of fixed size. `set_overlay_area` tells the system which part takes clicks. Sizes live in `src/Overlay.tsx` and `dock.rs`, which also knows the eight places on the screen. The resting pill is always in the middle of the window, so changing its place needs no jump. Keep it that way. Shrink that area only after the movement ends, or Windows cuts the pill off.
- Save settings through `useSettings().save`. It reads the stored settings first, so a finished download is not lost.
- Riplet works offline by default. Only `remote.rs` may send dictations away, and only after the person chose a server. API keys stay in `secrets.rs`.
- Checks: `npm run build`, `npm run test:native`. Look at every changed page in light and dark, and at 760 x 560.
- When changing lists or menus, check expanded raw dictations and long microphone names at the minimum window size.
- Write interface text in English with short, plain words, and wrap it in `t()` from `src/i18n`. The English text is the key. Add the translation to every file in `src/i18n`; `npm run build` names the missing ones. Text that comes from Rust stays English there and also goes into `src/i18n/messages.ts`.
- German is about a third longer than English. Check new text in German at the minimum window size.
