import { t } from './i18n';
import type { Settings } from './ipc';
import { isMac, macKey, onWindows } from './platform';
import { Icon } from './ui/Icon';

export function howToWords(settings: Settings | null) {
  return settings?.shortcut_mode === 'toggle'
    ? { hold: t('Press and speak'), release: t('Press again when done') }
    : { hold: t('Hold and speak'), release: t('Let go when done') };
}

// Every key looks like the one on the keyboard. The Windows key is drawn, because "Win" is not printed on any.
function KeyFace({ name }: { name: string }) {
  if (isMac && macKey(name)) return <>{macKey(name)[0]}<small>{macKey(name)[1]}</small></>;
  if (name !== 'Win') return name;
  return onWindows ? <Icon name="windows" size={24} /> : 'Super';
}

export function Keys({ settings, down = false }: { settings: Settings | null; down?: boolean }) {
  const shortcut = settings?.shortcut ?? 'Ctrl+Win';
  return <span className={`keys ${down ? 'down' : ''}`} role="img" aria-label={isMac ? shortcut.split('+').map((key) => macKey(key)?.[1] ?? key).join(' + ') : shortcut.replace('Win', onWindows ? t('Windows key') : 'Super')}>
    {shortcut.split('+').map((key) => <span key={key} className="key"><KeyFace name={key} /></span>)}
  </span>;
}
