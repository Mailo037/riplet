import { useEffect, useState } from 'react';
import { demoModels } from './demoData';
import { formatBytes } from './format';
import type { ModelDownloads, SettingsStore } from './hooks';
import { t } from './i18n';
import { api, desktopAvailable, errorMessage, type ModelOption } from './ipc';
import { onPhone } from './platform';
import { Button, Reveal } from './ui/base';
import { useLayers } from './ui/layers';

// The recommended engines and models as one job. The introduction, Home and Settings all show this state.
export function useSetup(store: SettingsStore, downloads: ModelDownloads) {
  const [models, setModels] = useState<ModelOption[]>(desktopAvailable ? [] : demoModels);
  const [loadedVersion, setLoadedVersion] = useState(-1);
  const [error, setError] = useState<string | null>(null);
  const { confirm } = useLayers();
  const { settings, engines, ready } = store;
  const { active, progress, completedVersion } = downloads;

  useEffect(() => {
    if (!desktopAvailable) return;
    let current = true;
    setError(null);
    api.listModels().then((items) => { if (current) setModels(items); })
      .catch((cause: unknown) => { if (current) setError(t('Could not load models: {reason}', { reason: errorMessage(cause) })); })
      .finally(() => { if (current) setLoadedVersion(completedVersion); });
    return () => { current = false; };
  }, [completedVersion]);

  // A phone in Fast mode only needs the speech model.
  const alone = onPhone && !!settings?.fast_mode;
  const pair = models.filter((model) => model.recommended && !(alone && model.kind === 'text'));
  const complete = pair.length === (alone ? 1 : 2);
  const enginesReady = Boolean(engines?.speech.available && engines.text.available);
  const custom = !!settings && (!/^nemo-speech(\.exe)?$/.test(settings.asr_binary) || !/^llama-(server|cli)(\.exe)?$/.test(settings.llama_binary));
  const selected = (model: ModelOption) => settings?.[model.kind === 'speech' ? 'speech_model_path' : 'text_model_path'] === model.path;
  const inUse = enginesReady && complete && pair.every((model) => selected(model) && model.installed && ready?.[model.kind as 'speech' | 'text']);
  // A server does the work of the local engine and model.
  const works = (kind: 'speech' | 'text') => !!ready?.[kind] && (!!settings?.[`${kind}_server`].on || !!engines?.[kind].available);
  const usable = works('speech') && (!!settings?.fast_mode || works('text'));
  const running = active === 'pair';
  // Right after a download the old answers are still here. Wait for the new ones.
  const fresh = !desktopAvailable || (!!engines && store.checkedVersion === completedVersion && loadedVersion === completedVersion);
  const stage = running ? 'running' : !fresh ? 'checking' : usable ? 'ready' : 'needed';

  // The text model may still be on its way. Until then there is no cleanup.
  const canDictate = stage === 'ready' || (running && works('speech'));

  const speechDone = running && progress?.kind === 'text';
  const checking = running && !!progress && /verif|complete/i.test(progress.stage);
  const loaded = (model: ModelOption) => {
    if (model.installed || (model.kind === 'speech' && speechDone)) return model.size;
    return running && progress?.kind === model.kind ? checking ? model.size : Math.min(progress.downloaded, model.size) : 0;
  };
  const size = pair.reduce((bytes, model) => bytes + model.size, 0);
  const done = pair.reduce((bytes, model) => bytes + loaded(model), 0);
  const remaining = pair.reduce((bytes, model) => bytes + (model.installed ? 0 : model.size), 0);
  // The engine setup does not report its size, so there is no number until the models start.
  const percent = running && progress && size ? Math.floor(100 * done / size) : null;

  const status = !running ? '' : !progress ? t('Preparing') : checking ? t('Checking') : t('Downloading');

  async function start(cpuOnly = false) {
    const changing = pair.some((model) => !selected(model) && settings?.[model.kind === 'speech' ? 'speech_model_path' : 'text_model_path']);
    if (changing && !await confirm({
      title: t('Switch to the recommended models?'),
      text: t('Riplet will use {models} after checking both files. Your current files stay where they are.', { models: pair.map((model) => model.label).join(' + ') }),
      action: t('Switch models'),
    })) return;
    await downloads.install(cpuOnly, store.save);
  }

  return {
    models, pair, complete, stage, canDictate, percent, status, remaining, enginesReady, custom, inUse, error, start,
    canStart: stage === 'needed' && active === null && downloads.listening && complete && (!custom || enginesReady),
    canUseCpu: stage === 'needed' && !enginesReady && !custom && /engine setup failed/i.test(downloads.cause ?? ''),
  } as const;
}

export type Setup = ReturnType<typeof useSetup>;

export function setupAction(setup: Setup) {
  if (setup.stage === 'checking') return t('Checking');
  return setup.remaining ? t('Download {size}', { size: formatBytes(setup.remaining) }) : t('Finish setup');
}

export function SetupProgress({ setup, downloads }: { setup: Setup; downloads: ModelDownloads }) {
  const { percent, status } = setup;
  return <div className="setup-progress">
    <div className="setup-line">
      <span role="status">{status}</span>
      <span className="setup-percent">{percent !== null && `${percent}%`}</span>
      <Button disabled={downloads.canceling} onClick={() => void downloads.cancel()}>{downloads.canceling ? t('Stopping') : t('Cancel')}</Button>
    </div>
    <div className="progress" role="progressbar" aria-label={t('Setup')} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent ?? undefined}>
      <span className={percent === null ? 'unknown' : ''} style={{ width: `${percent ?? 100}%` }} />
    </div>
  </div>;
}

// One card for the whole job, so the offer and its download never stand below each other.
export function SetupCard({ setup, downloads, photo }: { setup: Setup; downloads: ModelDownloads; photo: boolean }) {
  const running = setup.stage === 'running';
  const open = running || (setup.stage === 'needed' && setup.complete && downloads.active === null);
  return <Reveal open={open}>
    <section className={photo ? 'nature-card setup-card' : 'tile setup-card'} aria-label={t('Recommended setup')}>
      {photo && <>
        <img className="nature-card-media" src="/cards/card-moss.jpg" alt="" />
        <img className="nature-card-media blurred" src="/cards/card-moss.jpg" alt="" style={{ opacity: running ? 1 - (setup.percent ?? 0) / 100 : 0 }} />
      </>}
      <h2>{running ? t('Setting up Riplet') : t('Get Riplet ready')}</h2>
      {!running && <p>{t('One download, then you can start.')}</p>}
      {running ? <SetupProgress setup={setup} downloads={downloads} />
        : <div className="nature-card-actions"><Button kind="main" disabled={!setup.canStart} onClick={() => void setup.start()}>{setupAction(setup)}</Button></div>}
    </section>
  </Reveal>;
}
