// The system Riplet runs on. The web view names it, so the first text on screen is already right.
export type Platform = 'windows' | 'macos' | 'linux' | 'android';

const agent = navigator.userAgent;
// Android also calls itself Linux.
export const platform: Platform = /Android/.test(agent) ? 'android' : /Windows/.test(agent) ? 'windows' : /Mac OS X/.test(agent) ? 'macos' : /Linux|X11/.test(agent) ? 'linux' : 'windows';
export const onWindows = platform === 'windows';
export const isMac = platform === 'macos';
// One window, no shortcuts and no pill. Riplet types as a keyboard instead, see `Keyboard.tsx`.
export const onPhone = platform === 'android';
// These ask the person before Riplet may type into other apps.
export const asksToType = isMac || onPhone;

// The bars of the phone cover the edges of the page. `MainActivity.kt` measures them.
export function followBars() {
  const app = window as { RipletBars?: { get: () => string }; ripletBars?: (sizes: number[]) => void };
  app.ripletBars = ([above, below]) => {
    document.documentElement.style.setProperty('--bar-above', `${above}px`);
    document.documentElement.style.setProperty('--bar-below', `${below}px`);
  };
  app.ripletBars(JSON.parse(app.RipletBars?.get() ?? '[0, 0]') as number[]);
}

// Clock and battery of the phone are light on a dark page. The introduction is always dark.
export function tintBars() {
  const app = window as { RipletBars?: { dark?: (on: boolean) => void } };
  app.RipletBars?.dark?.(document.documentElement.dataset.theme === 'dark' || !!document.querySelector('.onboarding'));
}

// Riplet stores shortcuts the way Windows writes them. Everything visible goes through here.
const macKeys: Record<string, [sign: string, name: string]> = {
  Ctrl: ['⌃', 'control'], Alt: ['⌥', 'option'], Shift: ['⇧', 'shift'], Win: ['⌘', 'command'],
};
export const macKey = (key: string) => macKeys[key];
export function shortcutLabel(shortcut: string) {
  if (isMac) return shortcut.split('+').map((key) => macKeys[key]?.[0] ?? ` ${key}`).join('').trim();
  return onWindows ? shortcut : shortcut.replace('Win', 'Super');
}
// Ctrl+B on Windows and Linux is Cmd+B on a Mac.
export const commandKey = (event: KeyboardEvent) => isMac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
