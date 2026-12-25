import { useAppUpdate } from './hooks';
import { useCallback, useEffect, useRef, useState, type MouseEvent as ReactMouseEvent } from 'react';
import { useDictation, useModelDownloads, useSettings, useShowCards, useTheme, useWelcome } from './hooks';
import { t, type Text } from './i18n';
import { Onboarding } from './Onboarding';
import { useSetup } from './Setup';
import { api, desktopAvailable, errorMessage, isCancelled, type Review } from './ipc';
import { phaseDetails } from './phase';
import { commandKey, onPhone, tintBars } from './platform';
import { DictionaryPage } from './pages/Dictionary';
import { HistoryPage } from './pages/History';
import { HomePage } from './pages/Home';
import { InsightsPage } from './pages/Insights';
import { SettingsPage, type SettingsSection } from './pages/Settings';
import { useSidebarHover } from './sidebarHover';
import { Titlebar } from './Titlebar';
import { Button, IconButton, Notice, Scroll } from './ui/base';
import { Icon, type IconName } from './ui/Icon';
import { useLayers } from './ui/layers';
import './workflow.css';
import './setup.css';

type Page = 'home' | 'history' | 'insights' | 'dictionary' | 'settings';
const SIDEBAR_KEY = 'riplet.sidebarCollapsed';
const pages: { id: Page; label: Text; icon: IconName }[] = [
  { id: 'home', label: 'Home', icon: 'mic' },
  { id: 'history', label: 'History', icon: 'clock' },
  { id: 'insights', label: 'Insights', icon: 'chart' },
  { id: 'dictionary', label: 'Dictionary', icon: 'book' },
];

const reviewLabels: Record<Review['kind'], [Text, Text, Text]> = {
  edit: ['Review voice edit', 'Selected text', 'Edited text'],
  translate: ['Review translation', 'Original', 'Translation'],
  retry: ['Review new transcript', 'Previous text', 'New transcript'],
  import: ['Review imported audio', 'Raw transcript', 'Transcript'],
};

function ReviewDialog({ review }: { review: Review }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const { toast } = useLayers();
  const [title, original, result] = reviewLabels[review.kind];
  const edit = review.kind === 'edit';
  const translation = review.kind === 'translate';
  const compare = review.kind !== 'import' || review.original !== review.result;
  const action = edit ? t('Replace selection') : review.inserts ? t('Insert translation') : t('Save to History');
  useEffect(() => {
    const element = dialog.current!;
    element.showModal();
    return () => element.close();
  }, []);
  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 1400);
    return () => window.clearTimeout(timer);
  }, [copied]);
  async function copy() {
    try { await api.copyText(review.result); setCopied(true); }
    catch (cause) { setError(errorMessage(cause)); }
  }
  async function finish(accept: boolean) {
    setBusy(true);
    setError(null);
    try {
      await api.finishReview(review.id, accept);
      if (accept && !review.inserts) toast(t('Saved to History'));
    } catch (cause) {
      // Insertion can succeed even if saving its history entry fails.
      if (dialog.current?.open) setError(errorMessage(cause));
      else toast(errorMessage(cause));
    }
    finally { setBusy(false); }
  }
  return <dialog ref={dialog} className="review-dialog" aria-labelledby="review-title" aria-describedby="review-hint" onCancel={(event) => event.preventDefault()}>
    <header className="section-heading">
      <h2 id="review-title">{t(title)}</h2>
      {(edit || translation) && <span className="badge">{t('Beta')}</span>}
    </header>
    <p id="review-hint" className={edit ? 'warning' : ''}>
      {edit ? t('This will replace the selection in your app. Check both versions before continuing.')
        : translation ? t('Check names, numbers and meaning before you use the translation.')
        : review.kind === 'retry' ? t('Saving creates a new entry. The original recording and text stay in History.')
        : t('Save the text to History or copy it. Your audio file stays where it is.')}
    </p>
    <div className="review-columns">
      {compare && <section className="tile"><h3>{t(original)}</h3><p tabIndex={0}>{review.original}</p></section>}
      <section className="tile"><h3>{t(result)}</h3><p tabIndex={0}>{review.result}</p></section>
    </div>
    <Notice danger message={error} />
    <div className="actions">
      <Button disabled={busy} icon={copied ? 'check' : 'copy'} onClick={() => void copy()}>{copied ? t('Copied') : t('Copy result')}</Button>
      <Button disabled={busy} onClick={() => void finish(false)}>{t('Discard')}</Button>
      <Button disabled={busy || !review.result.trim()} icon="check" kind="main" onClick={() => void finish(true)}>{busy ? t('Working') : action}</Button>
    </div>
  </dialog>;
}

export default function App() {
  const { toast, openMenu } = useLayers();
  const [page, setPage] = useState<Page>('home');
  const [section, setSection] = useState<SettingsSection | 'appStyles'>('recording');
  const [historyQuery, setHistoryQuery] = useState('');
  const [collapsed, setCollapsed] = useState(() => {
    try { return localStorage.getItem(SIDEBAR_KEY) === 'true'; } catch { return false; }
  });
  const [theme, setTheme] = useTheme();
  const [showCards, setShowCards] = useShowCards();
  const changeCards = (show: boolean) => {
    setShowCards(show);
    if (!show) toast(t('Feature cards hidden. Turn them back on in Settings.'));
  };
  const hideCards = () => changeCards(false);
  const dictation = useDictation();
  const appUpdate = useAppUpdate();
  const [importing, setImporting] = useState(false);
  const { snapshot } = dictation;
  const { mode, label } = phaseDetails(snapshot);
  const dictationActive = snapshot?.phase === 'Starting' || snapshot?.phase === 'Recording';
  const fileActive = mode === 'processing' && (snapshot?.mode === 'import' || snapshot?.mode === 'retry');
  const canImport = desktopAvailable && !snapshot?.review && !importing && !dictation.busy && (mode === 'idle' || mode === 'error');
  const importAudio = useCallback(async (path?: string) => {
    setImporting(true);
    try { await api.importAudio(path); }
    catch (cause) { if (!isCancelled(cause)) toast(errorMessage(cause)); }
    finally { setImporting(false); }
  }, [toast]);
  useEffect(() => {
    if (!desktopAvailable) return;
    let active = true;
    const subscription = api.onAudioDrop((paths) => {
      if (!active) return;
      if (paths.length !== 1) return toast(t('Drop one audio file at a time.'));
      void importAudio(paths[0]);
    });
    void subscription.catch(() => { if (active) toast(t('Use Import audio to open a file.')); });
    return () => { active = false; void subscription.then((stop) => stop()).catch(() => {}); };
  }, [importAudio, toast]);
  const downloads = useModelDownloads();
  const store = useSettings(downloads.completedVersion);
  const setup = useSetup(store, downloads);
  const welcome = useWelcome(store);
  const sidebar = useRef<HTMLElement>(null);
  useSidebarHover(sidebar, welcome.open !== false);
  useEffect(tintBars, [welcome.open]);

  useEffect(() => { try { localStorage.setItem(SIDEBAR_KEY, String(collapsed)); } catch { /* Storage may be unavailable. */ } }, [collapsed]);
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (commandKey(event) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'b') { event.preventDefault(); setCollapsed((value) => !value); }
    };
    window.addEventListener('keydown', key);
    return () => { window.removeEventListener('keydown', key); };
  }, []);

  const openAppMenu = (event: ReactMouseEvent<HTMLDivElement>) => {
    if (event.defaultPrevented || (event.target as Element).closest('.menu')) return;
    event.preventDefault();
    openMenu([
      { label: dictationActive ? t('Stop dictation') : t('Start dictation'), detail: t('Record into the app in front'), icon: dictationActive ? 'stop' : 'mic', disabled: dictation.busy, run: () => { void dictation.toggle(); } },
      { label: t('Open scratchpad'), icon: 'note', run: () => { api.openScratchpad().catch((cause: unknown) => toast(errorMessage(cause))); } },
      { label: t('Compact layout'), detail: t('Collapse the sidebar'), icon: 'sidebar', checked: collapsed, run: () => setCollapsed((value) => !value) },
      { label: t('Minimize window'), icon: 'minimize', run: () => { void api.minimizeWindow().catch((cause: unknown) => toast(t('That did not work: {reason}', { reason: errorMessage(cause) }))); } },
      { label: t('Close Riplet'), icon: 'close', danger: true, run: () => { void api.closeWindow().catch((cause: unknown) => toast(t('That did not work: {reason}', { reason: errorMessage(cause) }))); } },
    ], { x: event.clientX, y: event.clientY });
  };

  const openPage = (next: Page) => {
    if (next !== 'history') setHistoryQuery('');
    setPage(next);
  };
  const link = (id: Page, label: string, icon: IconName) => <button key={id} type="button" className="nav-link" aria-label={label} data-tooltip={label} aria-current={page === id ? 'page' : undefined} onClick={() => openPage(id)}><Icon name={icon} /><span>{label}</span></button>;
  const importButton = { disabled: !canImport, 'aria-label': t('Import audio'), onClick: () => void importAudio() };
  return <div className={`frame ${collapsed ? 'sidebar-collapsed' : ''}`} onContextMenu={welcome.open === false && !onPhone ? openAppMenu : undefined}>
    {(!onPhone || fileActive) && <Titlebar title="Riplet" leading={welcome.open === false && !onPhone && <IconButton className="titlebar-sidebar" icon="sidebar" size={16} label={collapsed ? t('Open sidebar') : t('Close sidebar')} aria-expanded={!collapsed} onClick={() => setCollapsed(!collapsed)} />}>
      {fileActive && <div className="file-progress fade"><span role="status">{label}</span><Button disabled={dictation.busy} onClick={() => void dictation.cancel()}>{t('Cancel')}</Button></div>}
      {!onPhone && <IconButton icon="sun" size={16} className="theme-button" label={t('Choose theme')} aria-haspopup="menu" onClick={(event) => {
      const box = event.currentTarget.getBoundingClientRect();
      openMenu([
        { label: t('Like the system'), icon: 'monitor', checked: theme === 'system', run: () => setTheme('system') },
        { label: t('Light'), icon: 'sun', checked: theme === 'light', run: () => setTheme('light') },
        { label: t('Dark'), icon: 'moon', checked: theme === 'dark', run: () => setTheme('dark') },
      ], box);
    }} />}</Titlebar>}
    {welcome.open && <Onboarding dictation={dictation} store={store} downloads={downloads} setup={setup} start={welcome.start} onFinish={() => { openPage('home'); welcome.finish(); }} />}
    {welcome.open === false && <div className="body">
      <aside ref={sidebar} className="sidebar">
        <nav aria-label={t('Pages')}>{pages.map(({ id, label, icon }) => link(id, t(label), icon))}</nav>
        <div>
          {desktopAvailable && !onPhone && <button type="button" className="nav-link" {...importButton} data-tooltip={t('Import audio or drop a file here')}><Icon name="download" /><span>{t('Import audio')}</span></button>}
          {desktopAvailable && !onPhone && <button type="button" className="nav-link" aria-label={t('Scratchpad')} data-tooltip={t('Scratchpad')} onClick={() => { api.openScratchpad().catch((cause: unknown) => toast(errorMessage(cause))); }}><Icon name="note" /><span>{t('Scratchpad')}</span></button>}
          {link('settings', t('Settings'), 'sliders')}
        </div>
      </aside>
      <main key={page}><Scroll><div className="page">
        {page === 'home' && <HomePage dictation={dictation} store={store} setup={setup} onSetup={() => welcome.show(1)} showCards={showCards} onHideCards={hideCards} onOpen={(next) => { if (next === 'models') { setSection('models'); openPage('settings'); } else openPage(next); }} />}
        {page === 'history' && <HistoryPage action={onPhone && <Button icon="download" {...importButton}>{t('Import audio')}</Button>} dictation={dictation} initialQuery={historyQuery} learnCorrections={store.settings?.learn_corrections ?? !desktopAvailable} />}
        {page === 'insights' && <InsightsPage dictation={dictation} onSearchHistory={(word) => { setHistoryQuery(word); setPage('history'); }} />}
        {page === 'dictionary' && <DictionaryPage showCards={showCards} onHideCards={hideCards} />}
        {page === 'settings' && <SettingsPage appUpdate={appUpdate} canInstall={canImport} section={section} onSection={setSection} store={store} downloads={downloads} setup={setup} onIntroduction={() => welcome.show(0)} theme={theme} onTheme={setTheme} showCards={showCards} onShowCards={changeCards} />}
      </div></Scroll></main>
    </div>}
    {snapshot?.review && <ReviewDialog key={snapshot.review.id} review={snapshot.review} />}
  </div>;
}
