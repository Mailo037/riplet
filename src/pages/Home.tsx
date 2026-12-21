import { memo, useCallback, useEffect, useState } from 'react';
import { EntryList } from '../Entries';
import { demoHomeHistory } from '../demoData';
import { HowTo } from '../HowTo';
import type { Setup } from '../Setup';
import { useHistoryVersion, type Dictation, type SettingsStore } from '../hooks';
import { api, desktopAvailable, errorMessage, type HomeHistory } from '../ipc';
import { phaseDetails } from '../phase';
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
    api.homeHistory().then(setRecent).catch((cause: unknown) => setError(`Could not load your dictations: ${errorMessage(cause)}`));
  }, []);
  // Keep the existing history visible while a new dictation is recording or processing.
  // The list is safe to load before the current dictation settles, and waiting here made
  // Home look empty whenever Riplet was opened during an active recording.
  useEffect(() => { load(); }, [historyVersion, load]);

  const needsEngines = store.engines && (!store.engines.speech.available || (!store.settings?.fast_mode && !store.engines.text.available));
  const running = setup.stage === 'running';
  const missing = running && store.ready && !store.ready.speech ? `Getting Riplet ready. ${setup.percent === null ? 'You can keep using your PC.' : `${setup.percent}% done.`}`
    : needsEngines ? 'Riplet needs one download before you can start.'
    : store.ready && !store.ready.speech ? 'Riplet needs one download before you can start.'
    : store.ready && !store.settings?.fast_mode && !store.ready.text ? 'Add a text model or turn on Fast mode to dictate.'
    : null;
  const displayRecent = recent?.entries.length ? recent : !desktopAvailable ? demoHomeHistory : recent ?? { entries: [], counts: [] };
  const shortcut = store.settings?.shortcut ?? 'Ctrl+Win';
  const modelsReady = Boolean(store.engines && store.ready && !missing);
  const keys = <kbd aria-label={`Global shortcut ${shortcut}`}>{shortcut}</kbd>;
  const openSetup = <Button kind="main" onClick={() => setup.custom || (store.ready?.speech && !needsEngines) ? onOpen('models') : onSetup()}>{running ? 'Show progress' : 'Set up'}</Button>;
  const dictate = <Button kind="main" icon={recording ? 'stop' : 'mic'}
    onClick={() => void dictation.toggle()} disabled={blocked || (!recording && !!missing)}>
    {recording ? 'Stop dictation' : mode === 'processing' ? label : 'Start dictation'}
  </Button>;

  return <>
    <div className="page-heading home-heading">
      <h1>Home</h1>
      {showCards ? !missing && <button type="button" className="models-link" onClick={() => onOpen('models')}>
        {modelsReady ? 'Models ready' : 'Local models'}<Icon name="arrow" size={16} />
      </button> : <div className="heading-actions">{keys}{dictate}</div>}
    </div>
    <Notice danger message={dictation.error || snapshot?.error || error || store.error} />
    <Notice message={!showCards && missing} action={openSetup} />

    <FeatureCard show={showCards} onHide={onHideCards} image="/cards/home-forest.jpg"
      title="Capture ideas before they slip away."
      description={missing ?? 'Speak naturally in any app. Riplet types for you.'}>
      {missing && !recording ? openSetup : <>{dictate}{keys}</>}
    </FeatureCard>

    {displayRecent.entries.length ? <section className="recent-card">
      <div className="section-heading">
        <h2>Recent dictations</h2>
        <button type="button" className="models-link" onClick={() => onOpen('history')}>View all<Icon name="arrow" size={16} /></button>
      </div>
      <RecentEntries learnCorrections={store.settings?.learn_corrections ?? !desktopAvailable} allowTranscription={!blocked && settled} entries={displayRecent.entries} onChange={load} onError={setError} onRemove={load} />
    </section> : modelsReady ? <section className="first-steps fade">
      <h2>Your first dictation</h2>
      <HowTo settings={store.settings} inApp />
    </section> : <Empty title="No dictations yet">What you say shows up here.</Empty>}
  </>;
}
