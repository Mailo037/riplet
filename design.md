# Riplet design

## Design language
- **Feel**: calm and quiet. A neutral tool with one orange thing to press.
- **Surface**: use solid fills for groups. Separate rows with a faint 1 px line inset 16 px. Underline the active settings tab. Only menus have a shadow.
- **Shape**: one radius, 12 px. 6 px for tiny things (badge, key, tooltip). Round only for the switch knob.
- **Colour**: grey layers, one text colour at 4 strengths. Orange only for the main action, the sound wave, progress, a switch that is on, and focus.
- **Type**: Figtree, 14 px. It is soft and round like the icons. It ships with the app.
- **Motion**: 150 ms for small things, 240 ms for big ones, ease-out. Nothing pops, everything fades or slides. Icons never switch hard: the old one shrinks and blurs out while the new one grows and gets sharp, as in Glyph but without turning (built into `Icon`). Reduced motion is respected.
- **Signature**: the orange microphone button and the orange wave.
- **Never**: outlines around cards, pill buttons, ALL CAPS, filler text, browser menus or browser drop-downs.

## Tokens
Shared values live in `src/tokens.css`. Use the 4, 8, 12, 16, 24 and 32 px spacing steps. Controls are 36 px tall and list rows start at 48 px. Use 13 px for details, 14 px for body text, 16 px for transcripts, 17 px for status headings, 20 px for counts and 22 px for page titles.

## Alignment
- Keep the microphone, status, wave and cancel button on one line. Counts can move below the status in a narrow window.
- Keep time, text and actions in separate columns, even with a raw transcript open. Line up dictionary replacements across rows.
- Let long device names wrap in the menu. Fade a scroll edge only while more items are hidden there.

## Parts
- `src/ui/base.tsx`: button, icon button, select, switch, segments, setting row, notice, empty state, scroll frame, wave.
- `src/ui/layers.tsx`: the one menu (right click, long press, drop-down), the delete question, the toast.
- `src/ui/Icon.tsx` contains the rounded 24 × 24 drawings. Pick by action from the [Riplet icon catalogue](docs/riplet-icons.html). Use outlines with filled play, stop and active pin shapes.

Build pages from these. If something is missing, add a prop, not a copy.

## Exceptions
- The small bar above the taskbar is a real pill (22 px corners, round buttons). It rests as five dots, grows with the spoken text up to 4 lines and bounces a little. It is always dark and has a thin line, so it can be seen on any app. Live text is italic.
- The app icon has a soft fade. Feature photos fade behind text for contrast. Show at most one photo per page and hide it while editing the dictionary.

## Scratchpad
Scratchpad is a sheet of its own, not a page of the main window. No logo, no title, no cards.
- **Photo**: it fills the window. It is sharp while the sheet is empty and blurs away as soon as there is text. An empty sheet is dark in both themes, a written one follows the theme.
- **Words**: they appear at the cursor in italics while you speak, blur while Riplet works and come back sharp in their final form. Improved and translated text does the same.
- **Bar**: one bar with the orange button in the middle. Its neighbours change with it: copy and delete, or pause and cancel. Alone, the button has no bar behind it.
- **Above the bar**: one thing at a time, either a message or what can be done with the selected text. Only problems of a dictation that began in this window are shown.
- **Notes**: the list lies on the blurred photo and replaces the sheet. In a wide window both fit next to each other. What can be done with a note appears on its row, and a set pin stays visible.
- **Windows**: every note can have its own window. A note is open in one window only.
- **Smoothness**: never blur or fade the whole window live. The blurred photo is a small file, and only its opacity changes.
