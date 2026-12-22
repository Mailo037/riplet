# Riplet icons

[Open the offline catalogue](riplet-icons.html) to compare the drawings, see their uses and sizes, or save a single SVG. Each tile uses the same component as the app.

## Choosing an icon

| Area | Names |
| --- | --- |
| Dictation and playback | `mic`, `stop`, `pause`, `play`, `redo`, `check` |
| Navigation | `clock`, `book`, `note`, `popout`, `sliders`, `sidebar` |
| History and dictionary | `search`, `text`, `more`, `copy`, `pencil`, `arrow`, `trash` |
| Settings | `chip`, `sun`, `monitor`, `server`, `download`, `windows`, `chevron` |
| Model makers | `nvidia`, `openai`, `qwen`, `groq` |
| Phone keyboard | `keyboard`, `backspace`, `enter` |
| Window | `pin`, `pinned`, `minimize`, `maximize`, `restore`, `close` |

Use the same action and label in a row and its menu. Recording changes from `mic` to `stop`, playback from `play` to `stop`. Reserve `pause` for audio that can resume. Copy changes briefly to `check`. The topmost switch and pinned notes use `pin` and `pinned`. A maximized window offers `restore`.

## Drawing rules

- All icons are in `src/ui/Icon.tsx`. No icon library. The marks of the model makers are the one exception to the line style: they are filled, in one colour, and come from [LobeHub Icons](https://github.com/lobehub/lobe-icons) (MIT). Use them only for that maker's models or service.
- 24 x 24 grid, 1.9 line, round ends and corners, centred.
- Play, stop, the three dots, the Windows key and the active pin use a single solid fill with rounded corners and `stroke="none"`. Draw touching lines as subpaths of one path. Separate layers make intersections brighter in dark mode and darker in light mode.
- Sizes: 18 in the sidebar, 17 in buttons, 16 in menus.
- To change an icon, change its `name` on the same element. It animates by itself. Do not swap two elements.
- The app icon and the logo come from `scripts/icons.mjs`.

## Updating the set

1. Reuse an existing symbol when the action matches. For a new action, add a drawing in [Icon.tsx](../src/ui/Icon.tsx) and record its group, use and pixel sizes in [iconCatalog.ts](../src/ui/iconCatalog.ts). An empty size list marks a reserved drawing.
2. Run `npm run icons:catalog` to rebuild the offline sheet. Edit [the template](../scripts/icon-catalog.html) for layout changes.
3. Compare the icon with its neighbours at 16, 24 and 36 px in both themes. Check weight, centring, rounded tips and state changes in the actual control at 760 × 560.
4. Run `npm run icons:check`. TypeScript checks that every drawing has exactly one entry. The generator checks the saved sheet against the current drawings, descriptions, template and theme tokens.
