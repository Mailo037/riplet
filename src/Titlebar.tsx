import { getCurrentWindow } from '@tauri-apps/api/window';
import { useEffect, useState, type MouseEvent, type ReactNode } from 'react';
import { t } from './i18n';
import { desktopAvailable, errorMessage } from './ipc';
import { isMac } from './platform';
import { useLayers } from './ui/layers';
import { Icon } from './ui/Icon';

export function Titlebar({ title, children, leading, notes = false }: { title?: string; children?: ReactNode; leading?: ReactNode; notes?: boolean }) {
  const { toast } = useLayers();
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    if (!desktopAvailable) return;
    const window = getCurrentWindow();
    let mounted = true;
    let stop: (() => void) | undefined;
    const update = () => { window.isMaximized().then((value) => { if (mounted) setMaximized(value); }).catch(() => { /* Only the icon depends on it. */ }); };
    update();
    window.onResized(update).then((unlisten) => { if (mounted) stop = unlisten; else unlisten(); }).catch(() => { /* Same. */ });
    return () => { mounted = false; stop?.(); };
  }, []);

  async function control(action: 'minimize' | 'toggleMaximize' | 'close' | 'hide' | 'startDragging') {
    if (!desktopAvailable) return;
    try { await getCurrentWindow()[action](); }
    catch (cause) { toast(t('That did not work: {reason}', { reason: errorMessage(cause) })); }
  }
  function drag(event: MouseEvent) {
    if (event.button !== 0 || (event.target as Element).closest('button')) return;
    // A double click makes the window big; a single press moves it.
    if (event.detail !== 2) void control('startDragging');
    else void control('toggleMaximize');
  }
  return <header className="titlebar" onMouseDown={drag}>
    {/* macOS draws its own buttons on the left, see adapt_window in src-tauri/src/platform/macos. */}
    {isMac ? <span className="traffic-lights" /> : !notes && <><img src="/icon.svg" width={20} height={20} alt="" draggable={false} /><span>{title}</span></>}{leading}<div className="titlebar-actions">{children}</div>
    {!isMac && <div className="window-buttons">
      {!notes && <button type="button" aria-label={t('Minimize')} onClick={() => void control('minimize')}><Icon name="minimize" size={16} /></button>}
      <button type="button" aria-label={maximized ? t('Restore') : t('Maximize')} onClick={() => void control('toggleMaximize')}><Icon name={maximized ? 'restore' : 'maximize'} size={16} /></button>
      <button type="button" aria-label={t('Close')} onClick={() => void control('close')}><Icon name="close" size={16} /></button>
    </div>}
  </header>;
}
