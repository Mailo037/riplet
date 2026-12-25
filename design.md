# Riplet design

## Design language
- **Feel**: calm and quiet. A neutral tool with one orange thing to press.
- **Surface**: use solid fills for groups. Separate rows with a faint 1 px line inset 16 px. Underline the active settings tab. Only menus have a shadow.
- **Shape**: one radius, 12 px. 6 px for tiny things (badge, key, tooltip). Round only for the switch knob.
- **Colour**: grey layers, one text colour at 4 strengths. Orange only for the main action, the sound wave, progress, and a switch that is on.
- **Deleting**: red. In menus a faint line sits above it. Menu entries and buttons with words are always red, small bin icons turn red under the pointer.
- **Type**: Figtree, 14 px. It is soft and round like the icons. It ships with the app.
- **Motion**: 150 ms for small things, 240 ms for big ones, ease-out. Nothing pops, everything fades or slides. Icons never switch hard: the old one shrinks and blurs out while the new one grows and gets sharp, as in Glyph but without turning (built into `Icon`). Reduced motion is respected.
- **Sound**: short, soft and low notes made in `sounds.rs`: one warm chord for the microphone, higher for on and lower for off, and two muffled taps for a problem. No high notes and no effects. Nothing else makes a sound, and one switch turns them all off.
- **Signature**: the orange microphone button and the orange wave.
- **Focus**: a slightly stronger fill, never a line around the element.
- **Never**: outlines around anything, pill buttons, ALL CAPS, filler text, browser menus or browser drop-downs.

## Tokens
Shared values live in `src/tokens.css`. Use the 4, 8, 12, 16, 24 and 32 px spacing steps. Controls are 36 px tall and list rows start at 48 px. Use 13 px for details, 14 px for body text, 16 px for transcripts, 17 px for status headings, 20 px for counts and 22 px for page titles.

## Alignment
- Keep the microphone, status, wave and cancel button on one line. Counts can move below the status in a narrow window.
- Keep time, text and actions in separate columns, even with a raw transcript open. Line up dictionary replacements across rows.
- An open dictation shows its two main actions. The rarer ones and Delete are behind the three dots.
- Drop-downs show one short line per choice. A longer explanation goes in the tooltip beside the menu. Models and services carry the mark of their maker, and a small arrow before the size means it still has to be downloaded.
- Let long device names wrap in the menu. Fade a scroll edge only while more items are hidden there.

## Nature
- The feature photos are one series: calm woods and water in low morning light, no people, dark on the left. New photos must fit in.
- In the introduction a photo fills the window. Everywhere else it stays inside a card.
- Blur means not done yet, sharp means done. In the introduction and the setup card the photo gets sharp with real progress: the download, the microphone test, the first dictation. New words come out of the blur (480 ms).
- The introduction shows one thing at a time: a title of up to four words, one visual and one orange button. No paragraphs, no lists, no explanations. If a step needs more words, change the step.
- No model names, engines or CPU in the introduction or on Home. Those belong in Settings → Models. Draw the Windows key, because "Win" is not printed on keyboards.

## Words
- Short, plain words in every language, and the friendly “you” (du, tú, tu, ты).
- Leave room: German, Polish and Russian need about a third more than English. Steps in the bar have up to 18 letters.

## Parts
- `src/Setup.tsx`: the one setup state for the introduction, Home and Settings, with its progress and card.
- `src/HowTo.tsx`: the shortcut as keys and the words for it.
- `src/ui/base.tsx`: button, icon button, select, switch, segments, setting row, notice, empty state, scroll frame, wave.
- `src/ui/layers.tsx`: the one menu (right click, long press, drop-down), the delete question, the toast.
- `src/ui/Icon.tsx` contains the rounded 24 × 24 drawings. Pick by action from the [Riplet icon catalogue](docs/riplet-icons.html). Use outlines with filled play, stop and active pin shapes.

Build pages from these. If something is missing, add a prop, not a copy.

## Drawn Insights
Insights is drawn, not photographed. Every day is a tree, and streak, time of day, tidied words, frequent words and languages each have a small nature drawing. A drawing always shows a measured number and has its words beside it or in a tooltip. Shapes live in `src/ui/Nature.tsx`, colours for light and dark in `insights.css`. Orange marks today and the strongest value. Movement stays slow and uses only transform and opacity. On a phone the drawings stand still.

## Exceptions
- The small bar is a real pill (22 px corners, round buttons). It is always dark, without an outline. A fill darker than most dark apps and a soft shadow make it visible. Live text is italic.
  - **Scratchpad**: a dictation in a Scratchpad window shows only there, and the bar keeps resting. If that window is closed or minimized meanwhile, the bar takes over.
  - **Shape**: it rests as five dots and grows with the spoken text up to 4 lines, with a small bounce. With text it has two widths only, so lines stay still. Older lines fade out at the top.
  - **Orange**: the stop button is filled only while the microphone is on. Starting, paused and working use the pale version.
  - **Wave**: the voice starts in the middle and runs outwards. While Riplet works, soft waves run out from the dot in the same way.
  - **Waiting**: if the engine needs longer than a moment, or the words come only at the end, the bar says so in upright, dimmed text. An empty bar looks broken.
  - **Place**: hold it and drag it to an edge or corner. It turns while you drag. At the top the buttons stay at the edge and the text opens below them. At the left and right edge it stands upright: buttons in a column at the edge, text beside it, step names turned. Problems stay level.
  - **Words**: say the step in the middle ("Paused", "Cleaning up"). Steps have a few playful versions in `src/sayings.ts`, picked at random. Each one still names the step, and screen readers always hear the plain one. A dictation that becomes a prompt shows "AI" in place of the timer. The transcript stays, but dimmed. After typing, only a small check and "Done" are left. A problem shows its text first, then retry and close on the right.
- The app icon has a soft fade. Feature photos fade behind text for contrast. Show at most one photo per page and hide it while editing the dictionary.

## Scratchpad
Scratchpad is a sheet of its own, not a page of the main window. No logo, no title, no cards.
- **Photo**: it fills the window. It is sharp while the sheet is empty and blurs away as soon as there is text. An empty sheet is dark in both themes, a written one follows the theme.
- **Words**: they appear at the cursor in italics while you speak, blur while Riplet works and come back sharp in their final form. Improved and translated text does the same.
- **Bar**: one bar with the orange button in the middle. Its neighbours change with it: copy and delete, or pause and cancel. Alone, the button has no bar behind it.
- **Above the bar**: one thing at a time, either a message or what can be done with the selected text. Only problems of a dictation that began in this window are shown.
- **Notes**: the list lies on the blurred photo and replaces the sheet. In a wide window both fit next to each other. What can be done with a note appears on its row, and a set pin stays visible.
- **Windows**: every note can have its own window. A note is open in one window only.
- **Smoothness**: never blur or fade the whole window live. The blurred photo is a small file, and only its opacity changes. The introduction does the same, for its words too: a soft copy hands over to the sharp one. It has no live blur, no live gradient and no round corners clipped around moving layers.
