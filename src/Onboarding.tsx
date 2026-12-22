import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { howToWords, Keys } from './HowTo';
import { useMicrophone, useTypingAccess, type Dictation, type ModelDownloads, type SettingsStore } from './hooks';
import { t, translate } from './i18n';
import { api, desktopAvailable, errorMessage, type Settings } from './ipc';
import { languageOptions } from './languages';
import { phaseDetails } from './phase';
import { asksToType, onPhone } from './platform';
import { setupAction, type Setup } from './Setup';
import { Button, Select, Wave } from './ui/base';
import './onboarding.css';

const allSteps = [
  { id: 'welcome', image: 'home-forest' },
  { id: 'download', image: 'card-moss' },
  { id: 'microphone', image: 'card-stones' },
  { id: 'access', image: 'card-moss' },
  { id: 'try', image: 'dictionary-canopy' },
] as const;
// A Mac asks before an app may type into other apps. A phone wants its keyboard turned on and chosen.
const steps = allSteps.filter(({ id }) => id !== 'access' || asksToType);

// Every step reports how far it is, from 0 to 1. The photo is blurred until then.
type StepProps = { onClear: (clear: number) => void; next: () => void };

function Sharpen({ text }: { text: string }) {
  return <span className="sharpen" data-text={text}><span>{text}</span></span>;
}

function Stage({ title, children, action, error }: { title: string; children?: ReactNode; action?: ReactNode; error?: ReactNode }) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => { heading.current?.focus(); }, []);
  const counting = title.endsWith('%');
  return <div className="stage">
    <h1 ref={heading} tabIndex={-1} aria-live={counting ? 'off' : 'polite'}><Sharpen key={counting ? 'percent' : title} text={title} /></h1>
    {children}
    <div className="stage-action">{action}</div>
    <p className="stage-error" role="alert">{error}</p>
  </div>;
}

function DownloadStep({ setup, downloads, onClear, next }: StepProps & { setup: Setup; downloads: ModelDownloads }) {
  const running = setup.stage === 'running';
  const ready = setup.stage === 'ready';
  const percent = ready ? 100 : setup.percent ?? 0;
  // Before the first paint, or "Skip" flashes on a finished step.
  useLayoutEffect(() => { onClear(percent / 100); }, [onClear, percent]);
  return <Stage title={ready ? t('All set') : setup.stage === 'checking' || (running && setup.percent === null) ? t('One moment') : running ? `${percent}%` : t('One download')}
    error={setup.canUseCpu ? t('That did not work. Is your internet on?') : /enough space/i.test(downloads.cause ?? '') ? t('There is not enough space left.') : setup.error || downloads.error}
    action={ready || running ? <Button kind="main" onClick={next}>{t('Continue')}</Button> : <>
      <Button kind="main" disabled={!setup.canStart} onClick={() => void setup.start()}>{setupAction(setup)}</Button>
      {setup.canUseCpu && <Button onClick={() => void setup.start(true)}>{t('Try without graphics card')}</Button>}
    </>}>
    <div className={`progress ${running ? 'on' : ''}`} role="progressbar" aria-label={t('Download')} aria-valuemin={0} aria-valuemax={100} aria-valuenow={setup.percent ?? undefined}>
      <span className={setup.percent === null ? 'unknown' : ''} style={{ width: `${setup.percent ?? 100}%` }} />
    </div>
  </Stage>;
}

function MicrophoneStep({ settings, store, onClear, next }: StepProps & { settings: Settings | null; store: SettingsStore }) {
  const { testing, heard, result, error, options, test, reset } = useMicrophone(settings?.microphone ?? null);
  useEffect(() => { onClear(heard ? 1 : 0); }, [onClear, heard]);
  return <Stage title={testing ? t('Say hello') : heard ? t('I hear you') : heard === false ? t('I hear nothing') : t('Your microphone')}
    error={error || store.error || (heard === false && result !== t('Nothing heard. Is the microphone muted?') ? result : '')}
    action={heard ? <Button kind="main" onClick={next}>{t('Continue')}</Button>
      : <Button kind="main" icon="mic" disabled={testing || !desktopAvailable} onClick={() => void test()}>{testing ? t('Listening') : heard === false ? t('Try again') : t('Test')}</Button>}>
    <div className={`stage-wave ${testing ? 'on' : ''}`}><Wave count={26} busy={!testing} /></div>
    <div className={`stage-choices ${testing || heard ? 'away' : ''}`} inert={testing || !!heard}>
      <Select label={t('Microphone')} disabled={testing || !settings} value={settings?.microphone ?? ''} options={options}
        onChange={(value) => { reset(); void store.save('microphone', value || null); }} />
      <Select label={t('Language')} disabled={testing || !settings} value={settings?.language ?? 'auto'} options={languageOptions(false)}
        onChange={(value) => void store.save('language', value)} />
    </div>
  </Stage>;
}

// The switch looks like the one in System Settings and turns on together with it.
function AccessStep({ onClear, next }: StepProps) {
  const access = useTypingAccess(true);
  const allowed = access === 'granted';
  const [error, setError] = useState('');
  useEffect(() => { onClear(allowed ? 1 : 0); }, [onClear, allowed]);
  const ask = () => { api.askPermission('typing').catch((cause: unknown) => setError(errorMessage(cause))); };
  return <Stage title={allowed ? t('Riplet can type') : t('Let Riplet type')} error={error}
    action={<Button kind="main" onClick={allowed ? next : ask}>{allowed ? t('Continue') : !onPhone ? t('Allow') : access === 'denied' ? t('Choose Riplet') : t('Turn on Riplet')}</Button>}>
    <div className="stage-access" aria-hidden="true">
      <img src="/icon.svg" width={32} height={32} alt="" /><span>Riplet</span><span className="toggle" data-on={allowed}><span /></span>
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
  const title = worked ? t('Works in every app') : mode === 'processing' ? t('One moment') : mode === 'recording' ? release
    : ready ? hold : setup.stage === 'running' ? t('Almost there') : t('One download first');
  return <Stage title={title} error={dictation.error || (snapshot?.error && translate(snapshot.error))}
    action={worked ? <Button kind="main" onClick={onFinish}>{t('Done')}</Button>
      : setup.stage === 'needed' ? <Button kind="main" onClick={back}>{t('Go back')}</Button>
      : setup.stage === 'running' ? <Button kind="main" onClick={onFinish}>{setup.percent === null ? t('Finish later') : `${t('Finish later')} · ${setup.percent}%`}</Button> : null}>
    <div className={`stage-try ${live ? 'live' : worked ? 'worked' : ''}`}>
      <Keys settings={settings} down={mode === 'recording'} />
      <p>{live ? snapshot?.raw_transcript || words : words}</p>
      {/* The shortcut types into the field with focus. This one only catches the keys, so no button is pressed. */}
      <textarea ref={field} aria-label={t('Dictated text')} disabled={!ready} tabIndex={-1} spellCheck={false} />
    </div>
  </Stage>;
}

export function Onboarding({ dictation, store, downloads, setup, start, onFinish }: {
  dictation: Dictation; store: SettingsStore; downloads: ModelDownloads; setup: Setup; start: number; onFinish: () => void;
}) {
  const [at, setAt] = useState(start);
  const [clear, setClear] = useState(start ? 0 : 1);
  // The keys of the last step are drawn once ahead, after the first words have arrived.
  const [warm, setWarm] = useState(false);
  useEffect(() => { const timer = setTimeout(() => setWarm(true), 950); return () => clearTimeout(timer); }, []);
  const step = steps[at].id;
  const last = at === steps.length - 1;
  const go = (index: number) => { setClear(index ? 0 : 1); setAt(index); };
  const next = () => go(Math.min(steps.length - 1, at + 1));

  return <main className="onboarding" aria-label={t('Introduction')}>
    {steps.map(({ id, image }, index) => <div key={id} className={`onboarding-scene ${index ? '' : 'first'} ${index === at ? 'on' : ''} ${clear === 1 ? 'clear' : ''}`} aria-hidden="true">
      <img src={`/cards/${image}.jpg`} alt="" />
      {index > 0 && <img className="blurred" src={`/cards/${image}-blur.jpg`} alt="" style={{ opacity: index === at ? 1 - clear : 1 }} />}
    </div>)}
    {warm && !last && <div className="onboarding-warm" aria-hidden="true"><Keys settings={store.settings} /><Keys settings={store.settings} down /></div>}
    {at === 0 ? <section className="onboarding-welcome">
      <h1><Sharpen text={t('Speak.')} /><br /><Sharpen text={t('Riplet writes.')} /></h1>
      <div className="stage-action">
        <Button kind="main" onClick={next}>{t('Start')}</Button>
        <Button onClick={onFinish}>{t('Not now')}</Button>
      </div>
    </section> : <>
      <div className="onboarding-stage" key={step}>
        {step === 'download' && <DownloadStep setup={setup} downloads={downloads} onClear={setClear} next={next} />}
        {step === 'microphone' && <MicrophoneStep settings={store.settings} store={store} onClear={setClear} next={next} />}
        {step === 'access' && <AccessStep onClear={setClear} next={next} />}
        {step === 'try' && <TryStep settings={store.settings} setup={setup} dictation={dictation} onClear={setClear} back={() => go(1)} onFinish={onFinish} />}
      </div>
      <footer className="onboarding-footer">
        <Button onClick={() => go(at - 1)}>{t('Back')}</Button>
        <ol aria-label={t('Step {step} of {total}', { step: at, total: steps.length - 1 })}>{steps.slice(1).map(({ id }, index) => <li key={id} className={index < at ? 'on' : ''} />)}</ol>
        {clear < 1 && (!last || setup.stage === 'ready') && <Button onClick={last ? onFinish : next}>{t('Skip')}</Button>}
      </footer>
    </>}
  </main>;
}
