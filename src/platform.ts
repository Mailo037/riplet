// The system Riplet runs on. The web view names it, so the first text on screen is already right.
export type Platform = 'windows' | 'macos' | 'linux';

const agent = navigator.userAgent;
export const platform: Platform = /Windows/.test(agent) ? 'windows' : /Mac OS X/.test(agent) ? 'macos' : /Linux|X11/.test(agent) ? 'linux' : 'windows';
export const onWindows = platform === 'windows';
