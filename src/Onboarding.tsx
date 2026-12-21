import { useEffect, useRef, useState, type ReactNode } from 'react';
import { howToWords, Keys } from './HowTo';
import { useMicrophone, type Dictation, type ModelDownloads, type SettingsStore } from './hooks';
import { desktopAvailable, type Settings } from './ipc';
import { phaseDetails } from './phase';
import { setupAction, type Setup } from './Setup';
import { Button, Select, Wave } from './ui/base';
import './onboarding.css';

const languages = [
  { value: 'auto', label: 'Any language' },
  { value: 'en-US', label: 'English' },
  { value: 'de-DE', label: 'German' },
];
const steps = [
  { id: 'welcome', image: '/cards/home-forest.jpg' },
  { id: 'download', image: '/cards/card-moss.jpg' },
  { id: 'microphone', image: '/cards/card-stones.jpg' },
  { id: 'try', image: '/cards/dictionary-canopy.jpg' },
] as const;

// Every step reports how far it is, from 0 to 1. The photo is blurred until then.
type StepProps = { onClear: (clear: number) => void; next: () => void };

function Stage({ title, children, action, error }: { title: string; children?: ReactNode; action?: ReactNode; error?: ReactNode }) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => { heading.current?.focus(); }, []);
  const counting = title.endsWith('%');
  return <div className="stage">
    <h1 ref={heading} tabIndex={-1} aria-live={counting ? 'off' : 'polite'}><span key={counting ? 'percent' : title} className="sharpen">{title}</span></h1>
    {children}
    <div className="stage-action">{action}</div>
    <p className="stage-error" role="alert">{error}</p>
  </div>;
}

function DownloadStep({ setup, downloads, onClear, next }: StepProps & { setup: Setup; downloads: ModelDownloads }) {
  const running = setup.stage === 'running';
  const ready = setup.stage === 'ready';
  const percent = ready ? 100 : setup.percent ?? 0;
  useEffect(() => { onClear(percent / 100); }, [onClear, percent]);
  return <Stage title={ready ? 'All set' : setup.stage === 'checking' || (running && setup.percent === null) ? 'One moment' : running ? `${percent}%` : 'One download'}
    error={setup.canUseCpu ? 'That did not work. Is your internet on?' : /enough space/i.test(downloads.error ?? '') ? 'Your PC is out of space.' : setup.error || downloads.error}
    action={ready || running ? <Button kind="main" onClick={next}>Continue</Button> : <>
      <Button kind="main" disabled={!setup.canStart} onClick={() => void setup.start()}>{setupAction(setup)}</Button>
      {setup.canUseCpu && <Button onClick={() => void setup.start(true)}>Try without graphics card</Button>}
    </>}>
    <div className={`progress ${running ? 'on' : ''}`} role="progressbar" aria-label="Download" aria-valuemin={0} aria-valuemax={100} aria-valuenow={setup.percent ?? undefined}>
      <span className={setup.percent === null ? 'unknown' : ''} style={{ width: `${setup.percent ?? 100}%` }} />
    </div>
  </Stage>;
}

function MicrophoneStep({ settings, store, onClear, next }: StepProps & { settings: Settings | null; store: SettingsStore }) {
  const { testing, heard, result, error, options, test, reset } = useMicrophone(settings?.microphone ?? null);
  useEffect(() => { onClear(heard ? 1 : 0); }, [onClear, heard]);
  return <Stage title={testing ? 'Say hello' : heard ? 'I hear you' : heard === false ? 'I hear nothing' : 'Your microphone'}
    error={error || store.error || (heard === false && !/^Nothing heard/.test(result) ? result : '')}
    action={heard ? <Button kind="main" onClick={next}>Continue</Button>
      : <Button kind="main" icon="mic" disabled={testing || !desktopAvailable} onClick={() => void test()}>{testing ? 'Listening' : heard === false ? 'Try again' : 'Test'}</Button>}>
    <div className={`stage-wave ${testing ? 'on' : ''}`}><Wave count={26} busy={!testing} /></div>
    <div className={`stage-choices ${testing || heard ? 'away' : ''}`} inert={testing || !!heard}>
      <Select label="Microphone" disabled={testing || !settings} value={settings?.microphone ?? ''} options={options}
        onChange={(value) => { reset(); void store.save('microphone', value || null); }} />
      <Select label="Language" disabled={testing || !settings} value={settings?.language ?? 'auto'} options={languages}
        onChange={(value) => void store.save('language', value)} />
    </div>
  </Stage>;
}

function TryStep({ settings, setup, dictation, onClear, back, onFinish }: Omit<StepProps, 'next'> & {
  settings: Settings | null; setup: Setup; dictation: Dictation; back: () => void; onFinish: () => void;
}) {
  const [words, setWords] = useState('');
  const field = useRef<HTMLTextAreaElement>(null);
  const started = useRef(false);
  const { snapshot } = dictation;
  const { mode } = phaseDetails(snapshot);
  const ready = setup.stage === 'ready';
  const phase = snapshot?.phase;
  const result = snapshot?.final_text ?? '';
  const live = mode === 'recording' || mode === 'processing';
  const worked = !!words && !live;

  useEffect(() => { if (ready) field.current?.focus(); }, [ready]);
  useEffect(() => {
    if (phase === 'recording') started.current = true;
    if (phase !== 'completed' || !started.current || !result) return;
    started.current = false;
    setWords(result);
  }, [phase, result]);
  useEffect(() => { onClear(worked ? 1 : mode === 'processing' ? .5 : 0); }, [onClear, worked, mode]);

  const { hold, release } = howToWords(settings);
  const title = worked ? 'Works in every app' : mode === 'processing' ? 'One moment' : mode === 'recording' ? release
    : ready ? hold : setup.stage === 'running' ? 'Almost there' : 'One download first';
  return <Stage title={title} error={dictation.error || snapshot?.error}
    action={worked ? <Button kind="main" onClick={onFinish}>Done</Button>
      : setup.stage === 'needed' ? <Button kind="main" onClick={back}>Go back</Button>
      : setup.stage === 'running' ? <Button kind="main" onClick={onFinish}>{setup.percent === null ? 'Finish later' : `Finish later · ${setup.percent}%`}</Button> : null}>
    <div className={`stage-try ${live ? 'live' : worked ? 'worked' : ''}`}>
      <Keys settings={settings} down={mode === 'recording'} />
      <p>{live ? snapshot?.raw_transcript || words : words}</p>
      {/* The shortcut types into the field with focus. This one only catches the keys, so no button is pressed. */}
      <textarea ref={field} aria-label="Dictated text" disabled={!ready} tabIndex={-1} spellCheck={false} />
    </div>
  </Stage>;
}

export function Onboarding({ dictation, store, downloads, setup, start, onFinish }: {
  dictation: Dictation; store: SettingsStore; downloads: ModelDownloads; setup: Setup; start: number; onFinish: () => void;
}) {
  const [at, setAt] = useState(start);
  const [clear, setClear] = useState(start ? 0 : 1);
  const step = steps[at].id;
  const last = at === steps.length - 1;
  const go = (index: number) => { setClear(index ? 0 : 1); setAt(index); };
  const next = () => go(Math.min(steps.length - 1, at + 1));

  return <main className="onboarding" aria-label="Introduction">
    {steps.map(({ id, image }, index) => <div key={id} className={`onboarding-scene ${id} ${index === at ? 'on' : ''} ${clear === 1 ? 'clear' : ''}`} aria-hidden="true">
      <img src={image} alt="" />
      <img className="blurred" src={image} alt="" style={{ opacity: index === at ? 1 - clear : 1 }} />
    </div>)}
    {at === 0 ? <section className="onboarding-welcome sharpen">
      <h1>Speak.<br />Riplet writes.</h1>
      <div className="stage-action">
        <Button kind="main" onClick={next}>Start</Button>
        <Button onClick={onFinish}>Not now</Button>
      </div>
    </section> : <>
      <div className="onboarding-stage" key={step}>
        {step === 'download' && <DownloadStep setup={setup} downloads={downloads} onClear={setClear} next={next} />}
        {step === 'microphone' && <MicrophoneStep settings={store.settings} store={store} onClear={setClear} next={next} />}
        {step === 'try' && <TryStep settings={store.settings} setup={setup} dictation={dictation} onClear={setClear} back={() => go(1)} onFinish={onFinish} />}
      </div>
      <footer className="onboarding-footer">
        <Button onClick={() => go(at - 1)}>Back</Button>
        <ol aria-label={`Step ${at} of ${steps.length - 1}`}>{steps.slice(1).map(({ id }, index) => <li key={id} className={index < at ? 'on' : ''} />)}</ol>
        {clear < 1 && (!last || setup.stage === 'ready') && <Button onClick={last ? onFinish : next}>Skip</Button>}
      </footer>
    </>}
  </main>;
}
