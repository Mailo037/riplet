import type { IconName } from './Icon';

// Review data only. The app ships the SVGs in Icon.tsx without this catalogue.
type Group = 'Dictation & playback' | 'Navigation' | 'History & dictionary' | 'Settings' | 'Window' | 'Phone keyboard';
type Spec = { group: Group; use: string; sizes: number[] };

export const iconCatalog = {
  mic:      { group: 'Dictation & playback', use: 'Start dictation, test the microphone or open Home and Recording.', sizes: [16, 17, 18] },
  stop:     { group: 'Dictation & playback', use: 'Finish dictation or stop playback. Play starts over.', sizes: [16, 17] },
  play:     { group: 'Dictation & playback', use: 'Play a saved recording or resume dictation.', sizes: [16, 17] },
  redo:     { group: 'Dictation & playback', use: 'Retry a recording or clean up text again.', sizes: [16, 17] },
  check:    { group: 'Dictation & playback', use: 'Mark copied text, finished dictation, a selection or a ready model.', sizes: [16, 17] },
  pause:    { group: 'Dictation & playback', use: 'Pause a dictation without ending it.', sizes: [16, 17] },

  clock:    { group: 'Navigation', use: 'Open History.', sizes: [18] },
  chart:    { group: 'Navigation', use: 'Open Insights.', sizes: [18] },
  book:     { group: 'Navigation', use: 'Open Dictionary.', sizes: [18] },
  note:     { group: 'Navigation', use: 'Open Scratchpad.', sizes: [18] },
  popout:   { group: 'Navigation', use: 'Open a note in its own Scratchpad window.', sizes: [16] },
  sliders:  { group: 'Navigation', use: 'Open Settings.', sizes: [18] },
  sidebar:  { group: 'Navigation', use: 'Expand or collapse the sidebar. The inner line moves with it.', sizes: [17] },

  keyboard: { group: 'Phone keyboard', use: 'Switch to another keyboard.', sizes: [22] },
  backspace: { group: 'Phone keyboard', use: 'Delete the character before the cursor.', sizes: [22] },
  enter:    { group: 'Phone keyboard', use: 'Send, search or start a new line.', sizes: [22] },

  search:   { group: 'History & dictionary', use: 'Find dictations in History.', sizes: [18] },
  text:     { group: 'History & dictionary', use: 'Open or close a transcript from its menu.', sizes: [16] },
  copy:     { group: 'History & dictionary', use: 'Copy text or a replacement. A check confirms a copied dictation.', sizes: [16, 17] },
  pencil:   { group: 'History & dictionary', use: 'Edit a dictionary entry.', sizes: [16, 17] },
  arrow:    { group: 'History & dictionary', use: 'Point to a replacement, follow an Insights link or open Models from Home.', sizes: [14, 15, 16] },
  plus:     { group: 'History & dictionary', use: 'Add a dictionary word, snippet or app writing style.', sizes: [16, 17] },
  trash:    { group: 'History & dictionary', use: 'Ask before deleting a dictation or dictionary entry.', sizes: [16, 17] },

  chip:     { group: 'Settings', use: 'Open Models.', sizes: [18] },
  sun:      { group: 'Settings', use: 'Open Look to change the theme.', sizes: [18] },
  moon:     { group: 'Settings', use: 'Choose the dark theme.', sizes: [16] },
  monitor:  { group: 'Settings', use: 'Use the Windows theme setting.', sizes: [16] },
  download: { group: 'Settings', use: 'Import audio from the sidebar.', sizes: [18] },
  windows:  { group: 'Settings', use: 'Show the Windows key in a shortcut.', sizes: [18] },
  chevron:  { group: 'Settings', use: 'Open a list or expand settings. Turn up when expanded.', sizes: [16, 17] },

  pin:      { group: 'Window', use: 'Keep Scratchpad on top, or a note at the top of the list. The outline means it is off.', sizes: [16, 17] },
  pinned:   { group: 'Window', use: 'Scratchpad or a note stays on top. Select again to release it.', sizes: [16, 17] },
  minimize: { group: 'Window', use: 'Minimize the main window.', sizes: [16] },
  maximize: { group: 'Window', use: 'Maximize the main window.', sizes: [16] },
  restore:  { group: 'Window', use: 'Restore the previous window size.', sizes: [16] },
  close:    { group: 'Window', use: 'Close a window or the bar, hide feature cards, cancel dictation or clear a search.', sizes: [14, 16, 17] },
} satisfies Record<IconName, Spec>;
