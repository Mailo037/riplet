import { version } from '../../src-tauri/tauri.conf.json';
import { useCallback, useEffect, useId, useRef, useState, type ReactNode } from 'react';
import { demoSettings } from '../demoData';
import { formatBytes } from '../format';
import type { useAppUpdate, ModelDownloads, SettingsStore, Theme } from '../hooks';
import { api, desktopAvailable, errorMessage, type ModelOption, type Settings } from '../ipc';
import { languages } from '../languages';
import { Button, Notice, Reveal, Segments, Select, Setting, Toggle } from '../ui/base';
import { FeatureCard } from '../ui/FeatureCard';
import { Icon, type IconName } from '../ui/Icon';
import { useLayers } from '../ui/layers';
import { AppStyles } from './AppStyles';
import './settings.css';

export type SettingsSection = 'recording' | 'writing' | 'privacy' | 'models' | 'look';
const sections: { id: SettingsSection; label: string; icon: IconName }[] = [
  { id: 'recording', label: 'Recording', icon: 'mic' },
  { id: 'writing', label: 'Writing', icon: 'text' },
  { id: 'privacy', label: 'Privacy', icon: 'clock' },
  { id: 'models', label: 'Models', icon: 'chip' },
  { id: 'look', label: 'General', icon: 'sun' },
];
const shortcuts = ['Ctrl+Win', 'Ctrl+Alt+Space', 'Ctrl+Shift+Space'].map((value) => ({ value, label: value }));
const shortcutModes = [
  { value: 'toggle', label: 'Tap to toggle' },
  { value: 'hold', label: 'Hold to talk' },
  { value: 'hybrid', label: 'Hold or double-tap' },
] as const;
const retention = [0, 1, 7, 30, 90].map((days) => ({
  value: String(days), label: days === 0 ? 'Forever' : days === 1 ? '1 day' : `${days} days`,
}));
const warmTimes = [0, 2, 5, 10].map((minutes) => ({
  value: String(minutes), label: minutes === 0 ? 'Off' : `${minutes} minutes`,
}));

type SettingsProps = { settings: Settings; save: SettingsStore['save'] };

function SettingsDetails({ title, summary, initiallyOpen = false, children }: {
  title: ReactNode; summary?: string; initiallyOpen?: boolean; children: ReactNode;
}) {
  const [open, setOpen] = useState(initiallyOpen);
  const trigger = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (initiallyOpen) trigger.current?.scrollIntoView({ block: 'center' });
  }, [initiallyOpen]);
  const id = useId();
  return <div className="settings-details">
    <Button ref={trigger} className={open ? 'turned' : ''} aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)}>
      <span>{title}</span>
      {summary && <small>{summary}</small>}
      <Icon name="chevron" size={16} />
    </Button>
    <div id={id}><Reveal open={open}>{children}</Reveal></div>
  </div>;
}

// Some languages need one more download before they work.
function Language({ settings, save, downloads }: SettingsProps & { downloads: ModelDownloads }) {
  const [model, setModel] = useState<ModelOption | null>(null);
  const [error, setError] = useState<string | null>(null);
  const language = languages.find(({ value }) => value === settings.language);
  const extra = !!language?.extra;
  useEffect(() => {
    if (!desktopAvailable || !extra) return;
    let current = true;
    api.listModels().then((models) => {
      if (current) { setModel(models.find(({ kind }) => kind === 'whisper') ?? null); setError(null); }
    }).catch((cause: unknown) => { if (current) setError(`Could not check the download: ${errorMessage(cause)}`); });
    return () => { current = false; };
  }, [extra, downloads.completedVersion]);
  return <>
    <Setting title="Dictation language" detail={extra && 'Your words appear after you stop speaking.'}>
      <Select label="Dictation language" value={settings.language} options={languages} onChange={(value) => void save('language', value)} />
    </Setting>
    {extra && !model?.installed && downloads.active !== 'whisper' && <Setting title={`${language.label} needs one more download`} detail={(error || downloads.error) && <span role="alert">{error || downloads.error}</span>}>
      <Button kind="main" disabled={!model || !downloads.listening || downloads.active !== null} onClick={() => void downloads.download('whisper')}>Download{model && ` ${formatBytes(model.size)}`}</Button>
    </Setting>}
    {downloads.active === 'whisper' && <Download downloads={downloads} model={model ?? undefined} />}
  </>;
}

function Recording({ settings, save, downloads }: SettingsProps & { downloads: ModelDownloads }) {
  const [microphones, setMicrophones] = useState<string[]>([]);
  const [testing, setTesting] = useState(false);
  const [result, setResult] = useState('');
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (!desktopAvailable) return;
    api.listMicrophones().then(setMicrophones).catch((cause: unknown) => setError(`Could not find microphones: ${errorMessage(cause)}`));
  }, []);

  const names = settings.microphone && !microphones.includes(settings.microphone) ? [settings.microphone, ...microphones] : microphones;
  async function test() {
    if (!desktopAvailable) return;
    setTesting(true);
    setResult('Speak for three seconds. Nothing is saved.');
    try {
      const { peak, audio_detected } = await api.testMicrophone(settings.microphone);
      setResult(audio_detected ? `It hears you. Loudest: ${Math.round(peak * 100)}%` : 'Nothing heard. Is the microphone muted?');
    } catch (cause) { setResult(errorMessage(cause)); }
    finally { setTesting(false); }
  }
  return <div className="settings-panel">
    <Notice danger message={error} />
    <div className="stack">
      <Language settings={settings} save={save} downloads={downloads} />
      <Setting title="Shortcut"><Select label="Shortcut" value={settings.shortcut} options={shortcuts} onChange={(value) => void save('shortcut', value)} /></Setting>
      <Setting title="How to record" detail={settings.shortcut_mode === 'hybrid' ? 'Hold to talk. Double-tap to keep recording, then tap once to stop.' : 'Press Esc to cancel.'}>
        <Select label="How to record" value={settings.shortcut_mode} options={[...shortcutModes]} onChange={(value) => void save('shortcut_mode', value)} />
      </Setting>
    </div>
    <div className="stack">
      <Setting title="Microphone" detail={result && <span role="status">{result}</span>}>
        <div className="microphone-controls">
          <Button icon="mic" aria-label="Test microphone" disabled={!desktopAvailable || testing} onClick={() => void test()}>{testing ? 'Listening' : 'Test'}</Button>
          <Select label="Microphone" disabled={testing} value={settings.microphone ?? ''} options={[{ value: '', label: 'Windows default' }, ...names.map((name) => ({ value: name, label: name }))]} onChange={(value) => { setResult(''); void save('microphone', value || null); }} />
        </div>
      </Setting>
      <Setting title="Lower other audio while recording">
        <Toggle label="Lower other audio" on={settings.duck_audio} onChange={(on) => void save('duck_audio', on)} />
      </Setting>
    </div>
  </div>;
}

function Writing({ settings, save, needsText, openModels, showStyles }: SettingsProps & { needsText: boolean; openModels: () => void; showStyles: boolean }) {
  const rules = Object.keys(settings.app_styles).length;
  return <div className="settings-panel">
    <div className="stack">
      <Setting title="Fast mode" detail="Skip text cleanup.">
        <Toggle label="Fast mode" on={settings.fast_mode} onChange={(on) => void save('fast_mode', on)} />
      </Setting>
      <Setting title="Insert text" detail={settings.paste_method === 'clipboard' && 'Requires an empty or plain-text clipboard. Riplet restores it after pasting.'}>
        <Select label="Insert text" value={settings.paste_method} options={[{ value: 'direct', label: 'Type directly' }, { value: 'clipboard', label: 'Paste from clipboard' }]} onChange={(value) => void save('paste_method', value)} />
      </Setting>
      <Setting title="Paste last dictation"><kbd>Ctrl+Alt+Shift+V</kbd></Setting>
    </div>
    <section className="settings-group" aria-label="Voice shortcuts">
      <h2>Voice shortcuts</h2>
      <Notice message={needsText && 'Translation and voice editing need a local text model.'} action={<Button onClick={openModels}>Get model</Button>} />
      <div className="stack">
        <Setting title={<>Translate to <span className="badge">Beta</span></>} detail={settings.translation !== 'off' && <><kbd>Ctrl+Alt+Shift+T</kbd> Check names and numbers in the preview.</>}>
          <Select label="Translate to" value={settings.translation} options={[{ value: 'off', label: 'Off' }, { value: 'en', label: 'English' }, { value: 'de', label: 'German' }]} onChange={(value) => void save('translation', value)} />
        </Setting>
        <Setting title={<>Voice editing <span className="badge">Beta</span></>} detail={settings.voice_edit && <><kbd>Ctrl+Alt+Shift+E</kbd> Approving the preview replaces the selected text.</>}>
          <Toggle label="Voice editing" on={settings.voice_edit} onChange={(on) => void save('voice_edit', on)} />
        </Setting>
      </div>
    </section>
    <SettingsDetails title={<>App styles <span className="badge">Beta</span></>} initiallyOpen={showStyles} summary={rules ? `${rules} ${rules === 1 ? 'rule' : 'rules'}` : undefined}>
      <AppStyles settings={settings} save={save} />
    </SettingsDetails>
  </div>;
}

function Privacy({ settings, save, showCards, onHideCards }: SettingsProps & { showCards: boolean; onHideCards: () => void }) {
  const { confirm } = useLayers();
  async function changeLimit(key: 'history_days' | 'audio_days', value: string) {
    const days = Number(value);
    if (days > 0 && (settings[key] === 0 || days < settings[key])) {
      const history = key === 'history_days';
      const period = days === 1 ? '1 day' : `${days} days`;
      if (!await confirm({
        title: history ? 'Delete older dictations?' : 'Delete older recordings?',
        text: history
          ? `This permanently deletes existing dictations older than ${period}, including their audio. Future dictations expire after ${period}.`
          : `This permanently deletes audio older than ${period}, including recordings waiting for recovery. Saved text stays in History.`,
        action: 'Apply and delete',
      })) return;
    }
    await save(key, days);
  }
  return <div className="settings-panel">
    <FeatureCard show={showCards} onHide={onHideCards} image="/cards/card-moss.jpg"
      title="Private by nature." description="Your recordings and history stay on this PC." />
    <div className="stack">
      <Setting title="Keep dictations" detail="When text expires, its audio is deleted too.">
        <Select label="Keep dictations" value={String(settings.history_days)} options={retention} onChange={(value) => void changeLimit('history_days', value)} />
      </Setting>
      <Setting title="Save audio" detail="Failed dictations still save audio for recovery.">
        <Toggle label="Save audio" on={settings.keep_audio} onChange={(on) => void save('keep_audio', on)} />
      </Setting>
      <Setting title="Keep audio" detail="Also applies to failed recordings.">
        <Select label="Keep audio" value={String(settings.audio_days)} options={retention} onChange={(value) => void changeLimit('audio_days', value)} />
      </Setting>
    </div>
    <div className="stack">
      <Setting title={<>Learn from corrections <span className="badge">Beta</span></>} detail="Review dictionary suggestions from text edits.">
        <Toggle label="Learn from corrections" on={settings.learn_corrections} onChange={(on) => void save('learn_corrections', on)} />
      </Setting>
    </div>
  </div>;
}

function PathField({ label, value, disabled, onSave }: { label: string; value: string; disabled: boolean; onSave: (value: string) => void }) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const commit = () => { if (draft.trim() !== value) onSave(draft.trim()); };
  return <label className="tile path"><span>{label}</span><input className="field" disabled={disabled} value={draft} spellCheck={false} onChange={(event) => setDraft(event.target.value)} onBlur={commit} onKeyDown={(event) => { if (event.key === 'Enter') commit(); if (event.key === 'Escape') setDraft(value); }} /></label>;
}

function Download({ downloads, model }: { downloads: ModelDownloads; model?: ModelOption }) {
  const { active, progress, canceling, cancel } = downloads;
  const current = active === 'pair' || progress?.kind === active ? progress : null;
  const engines = active === 'engines' || (active === 'pair' && !current);
  const percent = current && current.total > 0 ? Math.max(0, Math.min(100, Math.round(100 * current.downloaded / current.total))) : 0;
  const checking = !!current && /verif|complete/i.test(current.stage);
  const name = model?.label ?? `the ${current?.kind ?? active} model`;
  const label = engines ? 'Setting up local engines' : `${checking ? 'Checking' : 'Downloading'} ${name}`;
  return <Reveal open={active !== null}><div className="tile download">
    <div className="download-line"><div className="setting-text" role="status"><span>{label}</span><small>{engines ? 'This can take a few minutes.' : checking ? 'Verifying the file' : current?.total ? `${formatBytes(current.downloaded)} of ${formatBytes(current.total)}` : 'Starting'}</small></div>
      <Button disabled={canceling} onClick={() => void cancel()}>{canceling ? 'Stopping' : 'Cancel'}</Button></div>
    <div className="progress" role="progressbar" aria-label="Download" aria-valuemin={0} aria-valuemax={100} aria-valuenow={engines || checking ? undefined : percent}><span style={{ width: `${checking ? 100 : percent}%` }} /></div>
  </div></Reveal>;
}

function Models({ settings, store, downloads, save }: { settings: Settings; store: SettingsStore; downloads: ModelDownloads; save: SettingsStore['save'] }) {
  const [models, setModels] = useState<ModelOption[]>([]);
  const { engines } = store;
  const { confirm } = useLayers();
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!desktopAvailable) return;
    setError(null);
    let current = true;
    api.listModels().then((items) => {
      if (current) setModels(items);
    }).catch((cause: unknown) => {
      if (current) setError(`Could not load models: ${errorMessage(cause)}`);
    });
    return () => { current = false; };
  }, [downloads.completedVersion]);
  const busy = downloads.active !== null;
  const enginesReady = Boolean(engines?.speech.available && engines.text.available);
  const gpu = enginesReady && [engines?.speech.backend, engines?.text.backend].some((value) => value && value !== 'CPU');
  const custom = !/^nemo-speech(\.exe)?$/.test(settings.asr_binary) || !/^llama-(server|cli)(\.exe)?$/.test(settings.llama_binary);
  const pair = models.filter((model) => model.recommended);
  const selected = (model: ModelOption) => settings[model.kind === 'speech' ? 'speech_model_path' : 'text_model_path'] === model.path;
  const inUse = enginesReady && pair.length === 2 && pair.every((model) => selected(model) && model.installed && store.ready?.[model.kind as 'speech' | 'text']);
  const needsSetup = !enginesReady || !store.ready?.speech || (!settings.fast_mode && !store.ready.text);
  const remaining = pair.reduce((bytes, model) => bytes + (model.installed ? 0 : model.size), 0);
  const names = pair.map((model) => model.label).join(' + ');

  async function setup() {
    const changing = pair.some((model) => !selected(model) && settings[model.kind === 'speech' ? 'speech_model_path' : 'text_model_path']);
    if (changing && !await confirm({
      title: 'Switch to the recommended models?',
      text: `Riplet will use ${names} after checking both files. Your current files will stay on this PC.`,
      action: 'Switch models',
    })) return;
    await downloads.install(false, save);
  }

  function modelSelect(kind: 'speech' | 'text') {
    const speech = kind === 'speech';
    const key = speech ? 'speech_model_path' : 'text_model_path';
    const title = speech ? 'Speech recognition' : 'Text cleanup';
    const options = models.filter((model) => model.kind === kind);
    const path = settings[key];
    const current = options.find(selected);
    const valid = !!path && store.ready?.[kind] && (!current || current.installed);
    const detail = path && !valid ? 'File missing or invalid'
      : !speech && settings.fast_mode ? 'Fast mode skips cleanup.'
      : speech ? 'Turns your voice into text.' : 'Also used for translation and voice editing.';
    const choices = options.map((model) => {
      const installed = model.installed && (model !== current || valid);
      const size = formatBytes(model.size);
      return {
        value: model.id, label: model.label,
        detail: model.detail + (model.recommended ? ' · Recommended' : ''),
        action: installed ? (model === current ? size : 'Use · ' + size) : 'Download ' + size,
        disabled: !installed && !downloads.listening,
      };
    });
    if (valid && !current) choices.push({
      value: 'custom', label: path.split(/[\\/]/).pop() || 'Own file', detail: 'Own file', action: '', disabled: false,
    });
    return <Setting title={title} detail={detail}>
      <Select label={title} options={choices} value={valid ? current?.id ?? 'custom' : ''}
        placeholder={desktopAvailable ? 'Choose model' : 'Desktop only'} disabled={busy || !choices.some((choice) => !choice.disabled)}
        onChange={(id) => {
          const model = options.find((option) => option.id === id);
          if (!model) return;
          if (model.installed && model !== current) void save(key, model.path);
          else void downloads.download(kind, model.id);
        }} />
    </Setting>;
  }

  const hardware = !desktopAvailable ? 'Desktop only' : !engines ? 'Checking' : !enginesReady ? 'Setup needed'
    : gpu ? 'GPU beta' : custom ? 'Custom' : 'CPU';

  return <div className="settings-panel">
    <Notice danger message={error || downloads.error} />
    <Notice message={downloads.message} />
    <Download downloads={downloads} model={models.find((option) => option.id === downloads.activeModel)} />
    {pair.length === 2 && !inUse && needsSetup && <Setting title="Recommended setup" detail={<>
      {names}<br />{remaining ? `${formatBytes(remaining)} of models` : 'Check existing files'}{!enginesReady && ' + engines'}
    </>}>
      <Button kind="main" disabled={busy || !engines || !downloads.listening || (custom && !enginesReady)} onClick={() => void setup()}>Set up</Button>
    </Setting>}
    <section className="settings-group model-group">
      <div className="model-heading">
        <h2>Local models</h2>
        {inUse && <span className="state"><Icon name="check" size={16} />Recommended</span>}
        {pair.length === 2 && !inUse && !needsSetup && <Button disabled={busy || !downloads.listening} onClick={() => void setup()}>
          Use recommended{remaining > 0 && ` · ${formatBytes(remaining)}`}
        </Button>}
      </div>
      <div className="stack">
        {modelSelect('speech')}
        {modelSelect('text')}
      </div>
    </section>
    <div className="stack model-tools">
      <SettingsDetails title="Engines" summary={hardware}>
        <div className="stack">
          <Setting title="Hardware" detail={
            !desktopAvailable ? 'Available in the desktop app' : !engines ? 'Checking' : enginesReady ? <>
              Speech · {engines.speech.backend ?? 'Custom'}<br />Text · {engines.text.backend ?? 'Custom'}
              {gpu && <><br />If dictation stalls, switch to CPU.</>}
            </> : custom ? 'Check your engine paths under Own files.' : 'Auto-detect your GPU or use CPU only. Downloads up to 850 MB.'
          }>
            {engines && !custom && <div className="engine-actions">
              <Button disabled={busy} onClick={() => void downloads.install(!!gpu)}>{gpu ? 'Use CPU' : enginesReady ? 'Detect GPU' : 'Install'}</Button>
              {!enginesReady && !gpu && <Button disabled={busy} onClick={() => void downloads.install(true)}>CPU only</Button>}
            </div>}
          </Setting>
          <Setting title={<>Keep models loaded <span className="badge">Beta</span></>} detail="Keeps the models ready between dictations. Uses extra memory.">
            <Select label="Keep models loaded" value={String(settings.warm_minutes)} options={warmTimes} onChange={(value) => void save('warm_minutes', Number(value))} />
          </Setting>
        </div>
      </SettingsDetails>
      <SettingsDetails title="Own files">
        <div className="stack">
          <PathField disabled={busy} label="Speech model" value={settings.speech_model_path ?? ''} onSave={(value) => void save('speech_model_path', value || null)} />
          <PathField disabled={busy} label="Text model" value={settings.text_model_path ?? ''} onSave={(value) => void save('text_model_path', value || null)} />
          <PathField disabled={busy} label="Speech engine" value={settings.asr_binary} onSave={(value) => void save('asr_binary', value)} />
          <PathField disabled={busy} label="Text engine" value={settings.llama_binary} onSave={(value) => void save('llama_binary', value)} />
        </div>
      </SettingsDetails>
    </div>
  </div>;
}

export function SettingsPage({ appUpdate, canInstall, section: requestedSection, onSection, store, downloads, theme, onTheme, showCards, onShowCards }: {
  appUpdate: ReturnType<typeof useAppUpdate>; canInstall: boolean;
  section: SettingsSection | 'appStyles'; onSection: (section: SettingsSection) => void; store: SettingsStore; downloads: ModelDownloads; theme: Theme; onTheme: (theme: Theme) => void; showCards: boolean; onShowCards: (show: boolean) => void;
}) {
  const section = requestedSection === 'appStyles' ? 'writing' : requestedSection;
  const [preview, setPreview] = useState<Settings>(demoSettings);
  const activeSettings = desktopAvailable ? store.settings : preview;
  const save: SettingsStore['save'] = useCallback(async (key, value, related) => {
    if (desktopAvailable) return store.save(key, value, related);
    setPreview((current) => ({ ...current, ...related, [key]: value }));
  }, [store]);

  function content() {
    if (section === 'look') return <div className="settings-panel">
      <div className="stack">
        <Setting title="Theme"><Segments label="Theme" value={theme} onChange={onTheme} options={[{ value: 'system', label: 'Like Windows' }, { value: 'light', label: 'Light' }, { value: 'dark', label: 'Dark' }]} /></Setting>
        <Setting title="Show feature cards" detail="On Home, in Dictionary and in Privacy.">
          <Toggle label="Show feature cards" on={showCards} onChange={onShowCards} />
        </Setting>
      </div>
      {activeSettings && <div className="stack">
          <Setting title="Start with Windows" detail="Open in the background at sign-in. Use the tray icon to quit.">
            <Toggle label="Start with Windows" on={activeSettings.autostart} onChange={(on) => void save('autostart', on)} />
          </Setting>
      </div>}
      <div className="stack">
        <Setting title={'Riplet ' + version} detail={<span role="status">{appUpdate.message}</span>}>
          <Button disabled={!desktopAvailable || appUpdate.busy || (appUpdate.available && !canInstall)} onClick={appUpdate.run}>
            {appUpdate.available ? 'Install and restart' : 'Check for updates'}
          </Button>
        </Setting>
      </div>
      {activeSettings && <section className="settings-group" aria-label="Dictation bar">
        <h2>Dictation bar</h2>
        <div className="stack">
          <Setting title="Show text preview" detail="Show what you say in the bar as you speak.">
            <Toggle label="Show text preview" on={activeSettings.overlay_preview} onChange={(on) => void save('overlay_preview', on)} />
          </Setting>
          <Setting title="Compact bar" detail="Use less space and hide the timer.">
            <Toggle label="Compact bar" on={activeSettings.compact_overlay} onChange={(on) => void save('compact_overlay', on)} />
          </Setting>
          <Setting title="Show the bar in full screen">
            <Toggle label="Show the bar in full screen" on={activeSettings.overlay_over_fullscreen} onChange={(on) => void save('overlay_over_fullscreen', on)} />
          </Setting>
        </div>
      </section>}
    </div>;
    if (!activeSettings) return null;
    switch (section) {
      case 'recording': return <Recording settings={activeSettings} save={save} downloads={downloads} />;
      case 'writing': return <Writing showStyles={requestedSection === 'appStyles'} settings={activeSettings} save={save} needsText={store.ready?.text === false} openModels={() => onSection('models')} />;
      case 'privacy': return <Privacy settings={activeSettings} save={save} showCards={showCards} onHideCards={() => onShowCards(false)} />;
      case 'models': return <Models settings={activeSettings} store={store} downloads={downloads} save={save} />;
    }
  }
  return <>
    <h1>Settings</h1>
    {!desktopAvailable && <Notice message="Preview mode. Open Riplet as a desktop app to save settings." />}
    <div className="settings">
      <nav aria-label="Settings">{sections.map(({ id, label, icon }) => <button key={id} type="button" className="nav-link" aria-current={section === id ? 'page' : undefined} onClick={() => onSection(id)}><Icon name={icon} /><span>{label}</span></button>)}</nav>
      <div className="fade" key={section}>
        <Notice danger message={store.error} />
        {content()}
      </div>
    </div>
  </>;
}
