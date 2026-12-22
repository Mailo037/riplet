import './keyboardBridge';
import React from 'react';
import { createRoot } from 'react-dom/client';
import '@fontsource-variable/figtree/wght.css';
import '@fontsource-variable/figtree/wght-italic.css';
import App from './App';
import { applyTheme } from './hooks';
import { loadLanguage, useLanguage } from './i18n';
import { api, desktopAvailable } from './ipc';
import { Overlay } from './Overlay';
import { Scratchpad } from './Scratchpad';
import { Keyboard } from './Keyboard';
import { followBars, isMac, onPhone, platform } from './platform';
import { useStickyTooltips } from './stickyTooltips';
import { LayersProvider } from './ui/layers';
import './tokens.css';
import './styles.css';
import './phone.css';

// Each window opens its own address, so the view never changes while it runs.
const view = window.location.hash.slice(2);
const bar = view === 'overlay' || view === 'keyboard';
document.documentElement.dataset.platform = platform;
if (bar) document.documentElement.dataset.view = view;
else if (onPhone) followBars();
// The small bar and the keyboard are always dark, so they can be seen on any app.
if (bar) document.documentElement.dataset.theme = 'dark';
else applyTheme();

// Riplet is an app surface, not a browser. Keep browser navigation, reload,
// zoom, printing and developer tools out of every window, including WebViews
// that do not provide a native accelerator setting.
const blockBrowserShortcuts = (event: KeyboardEvent) => {
  const key = event.key.toLowerCase();
  // Cmd+W and Cmd+H belong to every window on a Mac.
  if (isMac && event.metaKey && !event.shiftKey && (key === 'w' || key === 'h')) return;
  const modifier = event.ctrlKey || event.metaKey;
  const blocked = event.key === 'F12'
    || (modifier && (key === 'r' || key === 'f' || key === 'p' || key === 's' || key === 'o' || key === 'l' || key === 'u' || key === 'w' || key === 'h' || key === 'd'))
    || (modifier && event.shiftKey && ['i', 'j', 'c', 'r', 'w', 'b', 'delete'].includes(key))
    || (modifier && (key === '+' || key === '=' || key === '-' || key === '0'))
    || (event.altKey && (event.key === 'ArrowLeft' || event.key === 'ArrowRight' || event.key === 'Home'))
    || event.key === 'F5';
  if (blocked) {
    event.preventDefault();
    event.stopPropagation();
  }
};
window.addEventListener('keydown', blockBrowserShortcuts, true);
window.addEventListener('contextmenu', (event) => event.preventDefault(), true);

// The web view itself always reports English, so Rust says which language to use.
// A hidden window sleeps and may have missed a change, so it asks again when it wakes up.
const readLanguage = () => (desktopAvailable ? api.getAppLanguage() : Promise.resolve(navigator.language))
  .then(loadLanguage).catch(() => { /* The texts stay in the language they have. */ });
if (desktopAvailable) {
  api.onSettingsChange(() => void readLanguage()).catch(() => { /* It still asks on waking up. */ });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) void readLanguage(); });
}

function Window() {
  useStickyTooltips();
  useLanguage();
  return <LayersProvider>{view === 'scratchpad' ? <Scratchpad /> : <App />}</LayersProvider>;
}

function Bar() {
  useLanguage();
  return view === 'keyboard' ? <Keyboard /> : <Overlay />;
}

void readLanguage().finally(() => createRoot(document.getElementById('root')!).render(
  <React.StrictMode>{bar ? <Bar /> : <Window />}</React.StrictMode>,
));
