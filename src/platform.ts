// The system Riplet runs on. The web view names it, so the first text on screen is already right.
export type Platform = 'windows' | 'macos' | 'linux';

const agent = navigator.userAgent;
export const platform: Platform = /Windows/.test(agent) ? 'windows' : /Mac OS X/.test(agent) ? 'macos' : /Linux|X11/.test(agent) ? 'linux' : 'windows';
export const onWindows = platform === 'windows';
export const isMac = platform === 'macos';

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
