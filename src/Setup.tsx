import { useEffect, useState, type ReactNode } from 'react';
import { demoModels } from './demoData';
import { formatBytes } from './format';
import type { ModelDownloads, SettingsStore } from './hooks';
import { api, desktopAvailable, errorMessage, type ModelOption } from './ipc';
import { Button, Reveal } from './ui/base';
import { Icon } from './ui/Icon';
import { useLayers } from './ui/layers';

type PartState = 'waiting' | 'active' | 'done';
export interface SetupPart { id: 'engines' | 'speech' | 'text'; title: string; detail: string; amount: string; state: PartState }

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
      .catch((cause: unknown) => { if (current) setError(`Could not load models: ${errorMessage(cause)}`); })
      .finally(() => { if (current) setLoadedVersion(completedVersion); });
    return () => { current = false; };
  }, [completedVersion]);

  const pair = models.filter((model) => model.recommended);
  const enginesReady = Boolean(engines?.speech.available && engines.text.available);
  const custom = !!settings && (!/^nemo-speech(\.exe)?$/.test(settings.asr_binary) || !/^llama-(server|cli)(\.exe)?$/.test(settings.llama_binary));
  const selected = (model: ModelOption) => settings?.[model.kind === 'speech' ? 'speech_model_path' : 'text_model_path'] === model.path;
  const inUse = enginesReady && pair.length === 2 && pair.every((model) => selected(model) && model.installed && ready?.[model.kind]);
  const usable = enginesReady && !!ready?.speech && (!!settings?.fast_mode || ready.text);
  const running = active === 'pair';
  // Right after a download the old answers are still here. Wait for the new ones.
  const fresh = !desktopAvailable || (!!engines && store.checkedVersion === completedVersion && loadedVersion === completedVersion);
  const stage = running ? 'running' : !fresh ? 'checking' : usable ? 'ready' : 'needed';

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

  const modelPart = (kind: 'speech' | 'text', title: string, detail: string): SetupPart[] => {
    const model = pair.find((option) => option.kind === kind);
    if (!model) return [];
    const current = running && progress?.kind === kind;
    const complete = model.installed || (kind === 'speech' && speechDone);
    return [{
      id: kind, title, detail,
      state: current && !model.installed ? 'active' : complete ? 'done' : 'waiting',
      amount: current && !model.installed ? checking ? 'Checking' : `${formatBytes(progress.downloaded)} of ${formatBytes(model.size)}` : formatBytes(model.size),
    }];
  };
  const parts: SetupPart[] = pair.length === 2 ? [
    {
      id: 'engines', title: 'Helper programs', detail: 'Let Riplet work on your PC',
      state: enginesReady || (running && progress) ? 'done' : running ? 'active' : 'waiting',
      amount: enginesReady || (running && progress) ? '' : running ? 'Installing' : 'Up to 90 MB',
    },
    ...modelPart('speech', 'Speech recognition', 'Turns your voice into text'),
    ...modelPart('text', 'Text cleanup', 'Adds punctuation and removes “um”'),
  ] : [];
  const current = parts.find((part) => part.state === 'active');
  const status = !running ? '' : !progress ? 'Installing helper programs' : checking || !current ? 'Checking the files' : `Downloading ${current.title.toLowerCase()}`;

  async function start(cpuOnly = false) {
    const changing = pair.some((model) => !selected(model) && settings?.[model.kind === 'speech' ? 'speech_model_path' : 'text_model_path']);
    if (changing && !await confirm({
      title: 'Switch to the recommended models?',
      text: `Riplet will use ${pair.map((model) => model.label).join(' + ')} after checking both files. Your current files will stay on this PC.`,
      action: 'Switch models',
    })) return;
    await downloads.install(cpuOnly, store.save);
  }

  return {
    models, pair, parts, stage, percent, status, remaining, enginesReady, custom, inUse, error, start,
    canStart: stage === 'needed' && active === null && downloads.listening && pair.length === 2 && (!custom || enginesReady),
    canUseCpu: stage === 'needed' && !enginesReady && !custom && /engine setup failed/i.test(downloads.error ?? ''),
  } as const;
}

export type Setup = ReturnType<typeof useSetup>;

export function setupAction(setup: Setup) {
  if (setup.stage === 'checking') return 'Checking';
  return setup.remaining ? `Download ${formatBytes(setup.remaining)}` : 'Finish setup';
}

export function SetupProgress({ setup, downloads }: { setup: Setup; downloads: ModelDownloads }) {
  const { percent, status } = setup;
  return <div className="setup-progress">
    <div className="setup-line">
      <span role="status">{status}</span>
      <span className="setup-percent">{percent === null ? 'Starting' : `${percent}%`}</span>
      <Button disabled={downloads.canceling} onClick={() => void downloads.cancel()}>{downloads.canceling ? 'Stopping' : 'Cancel'}</Button>
    </div>
    <div className="progress" role="progressbar" aria-label="Setup" aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent ?? undefined}>
      <span className={percent === null ? 'unknown' : ''} style={{ width: `${percent ?? 100}%` }} />
    </div>
  </div>;
}

export function SetupParts({ parts }: { parts: SetupPart[] }) {
  return <ul className="setup-parts">{parts.map((part) => <li key={part.id} className={part.state}>
    <span className="setup-mark"><Icon name="check" size={16} /></span>
    <span className="setting-text"><span>{part.title}</span><small>{part.detail}</small></span>
    <small className="setup-amount">{part.amount}</small>
  </li>)}</ul>;
}

// Mist lies over the photo when a download starts and lifts as it fills up.
export function MistPhoto({ image, setup, children }: { image: string; setup: Setup; children?: ReactNode }) {
  const mist = setup.stage === 'running' ? 1 - (setup.percent ?? 0) / 100 : 0;
  return <>
    <img className="nature-card-media" src={image} alt="" />
    <img className="nature-card-media mist" src={image} alt="" style={{ opacity: mist }} />
    {children}
  </>;
}

// One card for the whole job, so the offer and its download never stand below each other.
export function SetupCard({ setup, downloads, photo }: { setup: Setup; downloads: ModelDownloads; photo: boolean }) {
  const running = setup.stage === 'running';
  const open = running || (setup.stage === 'needed' && setup.pair.length === 2 && downloads.active === null);
  return <Reveal open={open}>
    <section className={photo ? 'nature-card setup-card' : 'tile setup-card'} aria-label="Recommended setup">
      {photo && <MistPhoto image="/cards/card-moss.jpg" setup={setup} />}
      <h2>{running ? 'Setting up Riplet' : 'Get Riplet ready'}</h2>
      <p>{running ? 'You can keep using your PC. If you stop, the next try continues from here.'
        : 'One download, then you can start. Riplet works without internet and your voice stays on this PC.'}</p>
      {running ? <SetupProgress setup={setup} downloads={downloads} />
        : <div className="nature-card-actions"><Button kind="main" disabled={!setup.canStart} onClick={() => void setup.start()}>{setupAction(setup)}</Button></div>}
    </section>
  </Reveal>;
}
