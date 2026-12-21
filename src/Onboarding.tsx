import { useEffect, useRef, useState, type ReactNode } from 'react';
import { useMicrophone, type Dictation, type ModelDownloads, type SettingsStore } from './hooks';
import { HowTo } from './HowTo';
import { desktopAvailable, type Settings } from './ipc';
import { phaseDetails } from './phase';
import { MistPhoto, setupAction, SetupParts, SetupProgress, type Setup } from './Setup';
import { Button, Notice, Reveal, Scroll, Select, Setting, Wave } from './ui/base';
import { Icon } from './ui/Icon';
import './onboarding.css';

const languages = [
  { value: 'auto', label: 'Auto-detect' },
  { value: 'en-US', label: 'English' },
  { value: 'de-DE', label: 'German' },
];

const steps = [
  { id: 'welcome', image: '/cards/home-forest.jpg' },
  { id: 'models', image: '/cards/card-moss.jpg' },
  { id: 'microphone', image: '/cards/card-stones.jpg' },
  { id: 'try', image: '/cards/dictionary-canopy.jpg' },
] as const;

type OnboardingProps = {
  dictation: Dictation; store: SettingsStore; downloads: ModelDownloads; setup: Setup; start: number; onFinish: () => void;
};

function Step({ title, text, children, actions }: { title: string; text: ReactNode; children: ReactNode; actions: ReactNode }) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => { heading.current?.focus(); }, []);
  return <>
    <div className="onboarding-content"><Scroll><div className="onboarding-step">
      <h1 ref={heading} tabIndex={-1}>{title}</h1>
      <p>{text}</p>
      {children}
    </div></Scroll></div>
    <div className="onboarding-actions">{actions}</div>
  </>;
}

function ModelsStep({ setup, downloads, back, next }: { setup: Setup; downloads: ModelDownloads; back: ReactNode; next: () => void }) {
  const running = setup.stage === 'running';
  const ready = setup.stage === 'ready';
  return <Step title={ready ? 'Everything is here' : 'Download what Riplet needs'}
    text={ready ? 'Riplet now works without internet.' : 'You only do this once. After that Riplet works without internet and your voice stays on this PC.'}
    actions={<>{back}
      {ready || running ? <Button kind="main" onClick={next}>Continue</Button> : <>
        <Button onClick={next}>Later</Button>
        <Button kind="main" disabled={!setup.canStart} onClick={() => void setup.start()}>{setupAction(setup)}</Button>
      </>}
    </>}>
    <Notice danger message={setup.canUseCpu ? 'That did not work. Check your internet connection. If it is fine, try it without the graphics card.' : setup.error || downloads.error}
      action={setup.canUseCpu && <Button onClick={() => void setup.start(true)}>Try without</Button>} />
    <SetupParts parts={setup.parts} />
    <Reveal open={running}><SetupProgress setup={setup} downloads={downloads} /></Reveal>
  </Step>;
}

function MicrophoneStep({ settings, store, back, next }: { settings: Settings | null; store: SettingsStore; back: ReactNode; next: () => void }) {
  const microphone = useMicrophone(settings?.microphone ?? null);
  const { testing, heard } = microphone;
  return <Step title="Check your microphone" text="Press the button and say a few words. The bars move when Riplet hears you."
    actions={<>{back}
      {heard ? <Button disabled={testing} onClick={() => void microphone.test()}>Test again</Button> : <Button disabled={testing} onClick={next}>Skip test</Button>}
      {heard ? <Button kind="main" onClick={next}>Continue</Button>
        : <Button kind="main" icon="mic" disabled={testing || !desktopAvailable} onClick={() => void microphone.test()}>{testing ? 'Listening' : heard === false ? 'Test again' : 'Test microphone'}</Button>}
    </>}>
    <Notice danger message={microphone.error || store.error} />
    <div className={`tile listening ${testing ? 'on' : ''}`}>
      <Wave count={26} busy={!testing} />
      <span role="status" className={heard ? 'heard fade' : ''}>{heard && <Icon name="check" size={17} />}{testing ? 'Speak now.' : heard ? 'Riplet hears you.' : heard === false ? microphone.result : 'This is only a test. Nothing is saved.'}</span>
    </div>
    <div className="stack">
      <Setting title="Microphone"><Select label="Microphone" disabled={testing || !settings} value={settings?.microphone ?? ''} options={microphone.options}
        onChange={(value) => { microphone.reset(); void store.save('microphone', value || null); }} /></Setting>
      <Setting title="Language"><Select label="Language" disabled={!settings} value={settings?.language ?? 'auto'} options={languages}
        onChange={(value) => void store.save('language', value)} /></Setting>
    </div>
  </Step>;
}

function TryStep({ settings, setup, downloads, dictation, back, onModels, onFinish }: {
  settings: Settings | null; setup: Setup; downloads: ModelDownloads; dictation: Dictation; back: ReactNode; onModels: () => void; onFinish: () => void;
}) {
  const [text, setText] = useState('');
  const [worked, setWorked] = useState(false);
  const field = useRef<HTMLTextAreaElement>(null);
  const { snapshot } = dictation;
  const { mode, label } = phaseDetails(snapshot);
  const ready = setup.stage === 'ready';
  const started = useRef(false);
  const phase = snapshot?.phase;
  const result = snapshot?.final_text ?? '';

  useEffect(() => { if (ready) field.current?.focus(); }, [ready]);
  // The shortcut types into the field. If the text did not land there, show it anyway.
  useEffect(() => {
    if (phase === 'recording') { started.current = true; return; }
    if (phase !== 'completed' || !started.current || !result) return;
    const timer = window.setTimeout(() => {
      started.current = false;
      setText((current) => current.includes(result.trim()) ? current : [current.trim(), result].filter(Boolean).join(' '));
      setWorked(true);
    }, 250);
    return () => window.clearTimeout(timer);
  }, [phase, result]);

  const at = mode === 'recording' ? 1 : mode === 'processing' ? 2 : worked ? undefined : 0;
  return <Step title={worked ? 'That works' : 'Try it out'}
    text={worked ? 'It works like this everywhere: in email, chats and documents. Click where you want to write, then use the same keys.'
      : 'For example: “Remember to call Maya tomorrow.”'}
    actions={<>{back}<Button kind={worked || !ready ? 'main' : undefined} onClick={onFinish}>{worked ? 'Start using Riplet' : ready ? 'Skip' : 'Go to Home'}</Button></>}>
    <Notice danger message={dictation.error || snapshot?.error} />
    <HowTo settings={settings} at={ready ? at : undefined} />
    <label className="tile try-field">
      <textarea ref={field} aria-label="Try dictation here" placeholder={ready ? 'Your words appear here.' : 'You can try this when the download is done.'}
        disabled={!ready} value={text} spellCheck={false} onChange={(event) => setText(event.target.value)} />
      <span role="status">{mode === 'recording' || mode === 'processing' ? label : ''}</span>
    </label>
    <Reveal open={setup.stage === 'running'}><SetupProgress setup={setup} downloads={downloads} /></Reveal>
    <Notice message={setup.stage === 'needed' && 'Riplet still needs its download.'} action={<Button onClick={onModels}>Go back to it</Button>} />
  </Step>;
}

export function Onboarding({ dictation, store, downloads, setup, start, onFinish }: OnboardingProps) {
  const [at, setAt] = useState(start);
  const step = steps[at].id;
  const next = () => setAt((value) => Math.min(steps.length - 1, value + 1));
  const back = <Button className="onboarding-back" onClick={() => setAt((value) => value - 1)}>Back</Button>;

  return <main className={`onboarding ${at ? 'inside' : ''}`} aria-label="Introduction">
    <div className="onboarding-photo">
      {steps.map(({ id, image }, index) => <div key={id} className={`onboarding-scene ${id} ${index === at ? 'on' : ''}`} aria-hidden="true">
        {id === 'models' ? <MistPhoto image={image} setup={setup} /> : <img className="nature-card-media" src={image} alt="" />}
      </div>)}
      <section className="onboarding-welcome" inert={at > 0}>
        <h1>Speak. Riplet writes.</h1>
        <p>Talk instead of typing, in email, chats and documents. Your voice never leaves this PC.</p>
        <div className="nature-card-actions">
          <Button kind="main" onClick={next}>Set up Riplet</Button>
          <Button onClick={onFinish}>Not now</Button>
        </div>
      </section>
    </div>
    <div className="onboarding-panel" inert={at === 0}>
      <ol className="onboarding-steps" aria-label={`Step ${at} of ${steps.length - 1}`}>
        {steps.slice(1).map(({ id }, index) => <li key={id} className={index < at ? 'on' : ''} />)}
      </ol>
      <div className="onboarding-page fade" key={step}>
        {step === 'models' && <ModelsStep setup={setup} downloads={downloads} back={back} next={next} />}
        {step === 'microphone' && <MicrophoneStep settings={store.settings} store={store} back={back} next={next} />}
        {step === 'try' && <TryStep settings={store.settings} setup={setup} downloads={downloads} dictation={dictation} back={back} onModels={() => setAt(1)} onFinish={onFinish} />}
      </div>
    </div>
  </main>;
}
