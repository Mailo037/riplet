import type { Settings } from './ipc';
import { Icon } from './ui/Icon';

export function howToWords(settings: Settings | null) {
  return settings?.shortcut_mode === 'toggle'
    ? { hold: 'Press and speak', release: 'Press again when done' }
    : { hold: 'Hold and speak', release: 'Let go when done' };
}

// The Windows key is drawn, because "Win" is not printed on any keyboard.
export function Keys({ settings, down = false }: { settings: Settings | null; down?: boolean }) {
  const shortcut = settings?.shortcut ?? 'Ctrl+Win';
  return <span className={`keys ${down ? 'down' : ''}`} role="img" aria-label={shortcut.replace('Win', 'Windows key')}>
    {shortcut.split('+').map((key) => <span key={key} className="key">{key === 'Win' ? <Icon name="windows" size={24} /> : key}</span>)}
  </span>;
}
