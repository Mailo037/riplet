import type { Settings } from './ipc';
import { Icon } from './ui/Icon';

export const defaultShortcut = 'Ctrl+Win';

// The Windows key is drawn, because "Win" is not printed on any keyboard.
export function Keys({ shortcut, down = false }: { shortcut: string; down?: boolean }) {
  return <span className={`keys ${down ? 'down' : ''}`} role="img" aria-label={shortcut.replace('Win', 'Windows key')}>
    {shortcut.split('+').map((key) => <span key={key} className="key">{key === 'Win' ? <Icon name="windows" size={18} /> : key}</span>)}
  </span>;
}

// Three short steps for people who dictate for the first time. `at` marks the current one.
export function HowTo({ settings, at, inApp = false }: { settings: Settings | null; at?: number; inApp?: boolean }) {
  const shortcut = settings?.shortcut ?? defaultShortcut;
  const toggle = settings?.shortcut_mode === 'toggle';
  const steps = [
    ...inApp ? ['Click where you want to write.'] : [],
    toggle ? 'Press these keys once.' : 'Hold these keys.',
    'Say a sentence.',
    toggle ? 'Press them again. Riplet types it.' : 'Let go. Riplet types it.',
  ];
  return <div className="tile how-to">
    <div className="how-to-keys">
      <Keys shortcut={shortcut} down={at === 1 && !toggle} />
      {shortcut === defaultShortcut && <small>Bottom left on most keyboards</small>}
    </div>
    <ol>{steps.map((step, index) => <li key={step} aria-current={at === index ? 'step' : undefined}>{step}</li>)}</ol>
  </div>;
}
