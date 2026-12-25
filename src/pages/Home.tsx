import { memo, useCallback, useEffect, useState } from 'react';
import { EntryList } from '../Entries';
import { demoHomeHistory } from '../demoData';
import { howToWords, Keys } from '../HowTo';
import { locale, t, translate } from '../i18n';
import type { Setup } from '../Setup';
import { useHistoryVersion, useTypingAllowed, type Dictation, type SettingsStore } from '../hooks';
import { api, desktopAvailable, errorMessage, type HomeHistory } from '../ipc';
import { phaseDetails } from '../phase';
import { asksToType, onPhone, shortcutLabel } from '../platform';
import { Button, Empty, Notice } from '../ui/base';
import { FeatureCard } from '../ui/FeatureCard';
import { Icon } from '../ui/Icon';

const RecentEntries = memo(EntryList);

export function HomePage({ dictation, store, setup, onSetup, showCards, onHideCards, onOpen }: { dictation: Dictation; store: SettingsStore; setup: Setup; onSetup: () => void; showCards: boolean; onHideCards: () => void; onOpen: (page: 'history' | 'models') => void }) {
  const [recent, setRecent] = useState<HomeHistory | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { snapshot } = dictation;
  const { mode, label } = phaseDetails(snapshot);
  const recording = mode === 'recording';
  const blocked = !desktopAvailable || dictation.busy || mode === 'waiting' || mode === 'processing' || !!snapshot?.review;
  const historyVersion = useHistoryVersion();
  const settled = !snapshot || ['idle', 'completed', 'cancelled', 'error'].includes(snapshot.phase);

  const load = useCallback(() => {
    if (!desktopAvailable) return;
    api.homeHistory().then(setRecent).catch((cause: unknown) => setError(t('Could not load your dictations: {reason}', { reason: errorMessage(cause) })));
  }, []);
  // Keep the existing history visible while a new dictation is recording or processing.
  // The list is safe to load before the current dictation settles, and waiting here made
  // Home look empty whenever Riplet was opened during an active recording.
  useEffect(() => { load(); }, [historyVersion, load]);

  const needsEngines = store.engines && (!store.engines.speech.available || (!store.settings?.fast_mode && !store.engines.text.available));
  const running = setup.stage === 'running';
  const missing = running && store.ready && !store.ready.speech ? `${t('Getting Riplet ready.')}${setup.percent === null ? '' : ` ${setup.percent}%`}`
    : needsEngines ? t('One download, then you can start.')
    : store.ready && !store.ready.speech ? t('One download, then you can start.')
    : store.ready && !running && !store.settings?.fast_mode && !store.ready.text ? t('Add a text model or turn on Fast mode to dictate.')
    : null;
  const displayRecent = recent?.entries.length ? recent : !desktopAvailable ? demoHomeHistory : recent ?? { entries: [], counts: [] };
  const shortcut = shortcutLabel(store.settings?.shortcut ?? 'Ctrl+Win');
  const modelsReady = Boolean(store.engines && store.ready && !missing);
  const keys = !onPhone && <kbd aria-label={t('Global shortcut {shortcut}', { shortcut })}>{shortcut}</kbd>;
  const canType = useTypingAllowed(asksToType && modelsReady) !== false;
  const openSetup = <Button kind="main" onClick={() => setup.custom || (store.ready?.speech && !needsEngines) ? onOpen('models') : onSetup()}>{running ? t('Show progress') : t('Set up')}</Button>;
  const dictate = <Button kind="main" icon={recording ? 'stop' : 'mic'}
    onClick={() => void dictation.toggle()} disabled={blocked || (!recording && !!missing)}>
    {recording ? t('Stop dictation') : mode === 'processing' ? label : t('Start dictation')}
  </Button>;

  return <>
    <div className="page-heading home-heading">
      <h1>{t('Home')}</h1>
      {showCards ? !missing && <button type="button" className="models-link" onClick={() => onOpen('models')}>
        {modelsReady ? t('Models ready') : t('Local models')}<Icon name="arrow" size={16} />
      </button> : <div className="heading-actions">{keys}{dictate}</div>}
    </div>
    <Notice danger message={dictation.error || (snapshot?.error && translate(snapshot.error)) || error || store.error} />
    <Notice message={!showCards && missing} action={openSetup} />
    <Notice message={!canType && t('Riplet may not type in other apps yet.')} action={<Button kind="main" onClick={() => { api.askPermission('typing').catch((cause: unknown) => setError(errorMessage(cause))); }}>{t('Allow')}</Button>} />

    <FeatureCard show={showCards} onHide={onHideCards} image="/cards/home-forest.jpg"
      title={t('Capture ideas before they slip away.')}
      description={missing ?? t('Speak naturally in any app. Riplet types for you.')}>
      {missing && !recording ? openSetup : <>{dictate}{keys}</>}
    </FeatureCard>

    {displayRecent.entries.length ? <section className="recent-card">
      <div className="section-heading">
        <h2>{t('Recent dictations')}</h2>
        <button type="button" className="models-link" onClick={() => onOpen('history')}>{t('View all')}<Icon name="arrow" size={16} /></button>
      </div>
      <RecentEntries key={locale()} learnCorrections={store.settings?.learn_corrections ?? !desktopAvailable} allowTranscription={!blocked && settled} entries={displayRecent.entries} onChange={load} onError={setError} onRemove={load} />
    </section> : modelsReady ? <section className="first-steps fade">
      <Keys settings={store.settings} />
      <strong>{howToWords(store.settings).hold}</strong>
    </section> : <Empty title={t('No dictations yet')}>{t('What you say shows up here.')}</Empty>}
  </>;
}
