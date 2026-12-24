import { version } from '../../src-tauri/tauri.conf.json';
import { useCallback, useEffect, useId, useRef, useState, type ReactNode } from 'react';
import { appLanguages, loadLanguage, t, translate, type Text } from '../i18n';
import { SetupCard, type Setup } from '../Setup';
import { demoSettings } from '../demoData';
import { formatBytes } from '../format';
import { useMicrophone, type useAppUpdate, type ModelDownloads, type SettingsStore, type Theme } from '../hooks';
import { api, desktopAvailable, errorMessage, type ModelOption, type Settings } from '../ipc';
import { languageLabel, languageOptions, languages } from '../languages';
import { onPhone, shortcutLabel } from '../platform';
import { Button, Notice, Reveal, Segments, Select, Setting, Toggle } from '../ui/base';
import { FeatureCard } from '../ui/FeatureCard';
import { Icon, type IconName } from '../ui/Icon';
import { useLayers } from '../ui/layers';
import { AppStyles } from './AppStyles';
import { serverHost, Servers } from './Servers';
import './settings.css';

export type SettingsSection = 'recording' | 'writing' | 'privacy' | 'models' | 'look';
const sections: { id: SettingsSection; label: Text; icon: IconName }[] = [
  { id: 'recording', label: 'Recording', icon: 'mic' },
  { id: 'writing', label: 'Writing', icon: 'text' },
  { id: 'privacy', label: 'Privacy', icon: 'clock' },
  { id: 'models', label: 'Models', icon: 'chip' },
  { id: 'look', label: 'General', icon: 'sun' },
];
const shortcuts = ['Ctrl+Win', 'Ctrl+Alt+Space', 'Ctrl+Shift+Space'].map((value) => ({ value, label: shortcutLabel(value) }));
const shortcutModes: { value: Settings['shortcut_mode']; label: Text }[] = [
  { value: 'toggle', label: 'Tap to toggle' },
  { value: 'hold', label: 'Hold to talk' },
  { value: 'hybrid', label: 'Hold or double-tap' },
];
const retention = () => [0, 1, 7, 30, 90].map((days) => ({
  value: String(days), label: days === 0 ? t('Forever') : t('{count} days', { count: days }),
}));
// The same number as WARM_ALWAYS in Rust.
const WARM_ALWAYS = 525_600;
const warmTimes = () => [0, 2, 5, 10, WARM_ALWAYS].map((minutes) => ({
  value: String(minutes), label: minutes === 0 ? t('Off') : minutes === WARM_ALWAYS ? t('Always') : t('{count} minutes', { count: minutes }),
}));

function modelIcon(id: string): IconName {
  return /nemotron|parakeet/.test(id) ? 'nvidia' : /whisper/.test(id) ? 'openai' : /qwen/.test(id) ? 'qwen' : 'chip';
}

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

// Some languages need one more download before they work, and some speech models know only a few languages.
function Language({ settings, save, downloads }: SettingsProps & { downloads: ModelDownloads }) {
  const [models, setModels] = useState<ModelOption[]>([]);
  const [error, setError] = useState<string | null>(null);
  const language = languages.find(({ value }) => value === settings.language);
  // Whisper models are single .bin files and know every language. Servers mostly use Whisper too.
  const server = settings.speech_server.on;
  const whisper = server || /\.bin$/i.test(settings.speech_model_path ?? '');
  const extra = !!language?.extra && !whisper;
  const model = models.find(({ kind }) => kind === 'whisper');
  const selected = models.find(({ kind, path }) => kind === 'speech' && path === settings.speech_model_path);
  const unknown = !!language && !extra && !server && language.value !== 'auto' && !!selected?.languages && !selected.languages.includes(language.value);
  useEffect(() => {
    if (!desktopAvailable) return;
    let current = true;
    api.listModels().then((items) => {
      if (current) { setModels(items); setError(null); }
    }).catch((cause: unknown) => { if (current) setError(t('Could not check the models: {reason}', { reason: errorMessage(cause) })); });
    return () => { current = false; };
  }, [downloads.completedVersion]);
  return <>
    <Setting title={t('Dictation language')} detail={unknown ? <span role="alert">{t('{model} does not know {language}. Choose another speech model.', { model: selected?.label ?? '', language: languageLabel(language.value) })}</span> : (extra || whisper) && t('Your words appear after you stop speaking.')}>
      <Select label={t('Dictation language')} value={settings.language} options={languageOptions()} onChange={(value) => void save('language', value)} />
    </Setting>
    {extra && !model?.installed && downloads.active !== 'whisper' && <Setting title={t('{language} needs one more download', { language: languageLabel(language.value) })} detail={(error || downloads.error) && <span role="alert">{error || downloads.error}</span>}>
      <Button kind="main" disabled={!model || !downloads.listening || downloads.active !== null} onClick={() => void downloads.download('whisper')}>{model ? t('Download {size}', { size: formatBytes(model.size) }) : t('Download')}</Button>
    </Setting>}
    {downloads.active === 'whisper' && <Download downloads={downloads} model={model} />}
  </>;
}

function Shortcut({ settings, save }: SettingsProps) {
  const [offer, setOffer] = useState<{ choices: string[]; works: boolean } | null>(null);
  useEffect(() => {
    if (desktopAvailable) api.getShortcuts().then(setOffer).catch(() => undefined);
  }, []);
  return <Setting title={t('Shortcut')} detail={offer && !offer.works && <span role="alert">{t('Your desktop does not let apps listen for shortcuts. Add one in its settings that runs riplet --toggle.')}</span>}>
    <Select label={t('Shortcut')} value={settings.shortcut} options={shortcuts.filter(({ value }) => !offer || offer.choices.includes(value))} onChange={(value) => void save('shortcut', value)} />
  </Setting>;
}

function Recording({ settings, save, downloads }: SettingsProps & { downloads: ModelDownloads }) {
  const { options, testing, result, error, test, reset } = useMicrophone(settings.microphone);
  return <div className="settings-panel">
    <Notice danger message={error} />
    <div className="stack">
      <Language settings={settings} save={save} downloads={downloads} />
      {!onPhone && <><Shortcut settings={settings} save={save} />
      <Setting title={t('How to record')} detail={settings.shortcut_mode === 'hybrid' ? t('Hold to talk. Double-tap to keep recording, then tap once to stop.') : t('Press Esc to cancel.')}>
        <Select label={t('How to record')} value={settings.shortcut_mode} options={shortcutModes.map((mode) => ({ ...mode, label: t(mode.label) }))} onChange={(value) => void save('shortcut_mode', value)} />
      </Setting></>}
    </div>
    <div className="stack">
      <Setting title={t('Microphone')} detail={result && <span role="status">{result}</span>}>
        <div className="microphone-controls">
          <Button icon="mic" aria-label={t('Test microphone')} disabled={!desktopAvailable || testing} onClick={() => void test()}>{testing ? t('Listening') : t('Test')}</Button>
          <Select label={t('Microphone')} disabled={testing} value={settings.microphone ?? ''} options={options} onChange={(value) => { reset(); void save('microphone', value || null); }} />
        </div>
      </Setting>
      <Setting title={t('Lower other audio while recording')}>
        <Toggle label={t('Lower other audio')} on={settings.duck_audio} onChange={(on) => void save('duck_audio', on)} />
      </Setting>
      <Setting title={t('Play sounds')} detail={t('When recording starts or stops, and when something goes wrong.')}>
        <Toggle label={t('Play sounds')} on={settings.sounds} onChange={(on) => void save('sounds', on)} />
      </Setting>
    </div>
    {!onPhone && <section className="settings-group" aria-label={t('Dictation bar')}>
      <h2>{t('Dictation bar')}</h2>
      <div className="stack">
        <Setting title={t('Show the bar only with the shortcut')} detail={t('The bar appears at the bottom centre while you dictate.')}>
          <Toggle label={t('Show the bar only with the shortcut')} on={settings.overlay_shortcut_only} onChange={(on) => void save('overlay_shortcut_only', on)} />
        </Setting>
        {!settings.overlay_shortcut_only && <Setting title={t('Bar position')} detail={t('You can also hold the bar and drag it to an edge or corner.')}>
          <Select label={t('Bar position')} value={settings.overlay_dock} onChange={(dock) => void save('overlay_dock', dock)} options={[
            { value: 'bottom', label: t('Bottom') }, { value: 'bottom-left', label: t('Bottom left') }, { value: 'bottom-right', label: t('Bottom right') },
            { value: 'left', label: t('Left') }, { value: 'right', label: t('Right') },
            { value: 'top', label: t('Top') }, { value: 'top-left', label: t('Top left') }, { value: 'top-right', label: t('Top right') },
          ]} />
        </Setting>}
        <Setting title={t('Show text preview')} detail={t('Show what you say in the bar as you speak.')}>
          <Toggle label={t('Show text preview')} on={settings.overlay_preview} onChange={(on) => void save('overlay_preview', on)} />
        </Setting>
        <Setting title={t('Compact bar')} detail={t('Use less space and hide the timer.')}>
          <Toggle label={t('Compact bar')} on={settings.compact_overlay} onChange={(on) => void save('compact_overlay', on)} />
        </Setting>
        {!settings.overlay_shortcut_only && <Setting title={t('Show the bar in full screen')}>
          <Toggle label={t('Show the bar in full screen')} on={settings.overlay_over_fullscreen} onChange={(on) => void save('overlay_over_fullscreen', on)} />
        </Setting>}
      </div>
    </section>}
  </div>;
}

// Prompts are harder than cleanup, so they can have a larger model of their own.
function PromptModel({ settings, save, downloads, models }: SettingsProps & { downloads: ModelDownloads; models: ModelOption[] }) {
  const path = settings.prompt_model_path;
  const options = models.filter(({ kind }) => kind === 'text');
  const current = options.find((model) => path && model.path === path);
  const missing = !!current && !current.installed;
  const choices = options.map((model) => {
    const size = formatBytes(model.size);
    return {
      value: model.id, label: model.label, icon: modelIcon(model.id), tooltip: translate(model.detail),
      action: (model.installed ? size : <><Icon name="download" size={14} /><span aria-label={t('Download {size}', { size })}>{size}</span></>) as ReactNode,
      disabled: !model.installed && !downloads.listening,
    };
  });
  return <>
    <Setting title={t('Model for prompts')} detail={downloads.error ? <span role="alert">{downloads.error}</span> : missing ? <span role="alert">{t('File missing or invalid')}</span> : t('Works best with Qwen3.5 4B or larger.')}>
      <Select label={t('Model for prompts')} disabled={downloads.active !== null} value={missing ? 'missing' : current?.id ?? ''} placeholder={t('Choose model')}
        options={[{ value: '', label: t('Cleanup model') }, ...choices]}
        onChange={(id) => {
          const model = options.find((option) => option.id === id);
          if (!model) void save('prompt_model_path', null);
          else if (model.installed) void save('prompt_model_path', model.path);
          else void downloads.download('text', model.id, true);
        }} />
    </Setting>
    {downloads.active === 'text' && <Download downloads={downloads} model={models.find(({ id }) => id === downloads.activeModel)} />}
  </>;
}

function Writing({ settings, save, downloads, models, needsText, openModels, showStyles }: SettingsProps & { downloads: ModelDownloads; models: ModelOption[]; needsText: boolean; openModels: () => void; showStyles: boolean }) {
  const rules = Object.keys(settings.app_styles).length;
  return <div className="settings-panel">
    <div className="stack">
      <Setting title={t('Fast mode')} detail={t('Skip text cleanup.')}>
        <Toggle label={t('Fast mode')} on={settings.fast_mode} onChange={(on) => void save('fast_mode', on)} />
      </Setting>
      {!onPhone && <><Setting title={t('Insert text')} detail={settings.paste_method === 'clipboard' ? t('Requires an empty or plain-text clipboard. Riplet restores it after pasting.') : settings.paste_method === 'clipboard_keep' && t('Your text stays in the clipboard and replaces what was there.')}>
        <Select label={t('Insert text')} value={settings.paste_method} options={[{ value: 'direct', label: t('Type directly') }, { value: 'clipboard', label: t('Paste from clipboard') }, { value: 'clipboard_keep', label: t('Paste and keep') }]} onChange={(value) => void save('paste_method', value)} />
      </Setting>
      <Setting title={t('Paste last dictation')}><kbd>{shortcutLabel('Ctrl+Alt+Shift+V')}</kbd></Setting></>}
    </div>
    {!onPhone && <><section className="settings-group" aria-label={t('Voice shortcuts')}>
      <h2>{t('Voice shortcuts')}</h2>
      <Notice message={needsText && t('Everything here needs a local text model.')} action={<Button onClick={openModels}>{t('Get model')}</Button>} />
      <div className="stack">
        <Setting title={<>{t('Translate to')} <span className="badge">{t('Beta')}</span></>} detail={settings.translation !== 'off' && <><kbd>{shortcutLabel('Ctrl+Alt+Shift+T')}</kbd> {t('Check names and numbers in the preview.')}</>}>
          <Select label={t('Translate to')} value={settings.translation} options={[{ value: 'off', label: t('Off') }, { value: 'en', label: languageLabel('en-US') }, { value: 'de', label: languageLabel('de-DE') }]} onChange={(value) => void save('translation', value)} />
        </Setting>
        <Setting title={<>{t('Voice editing')} <span className="badge">{t('Beta')}</span></>} detail={settings.voice_edit && <><kbd>{shortcutLabel('Ctrl+Alt+Shift+E')}</kbd> {t('Approving the preview replaces the selected text.')}</>}>
          <Toggle label={t('Voice editing')} on={settings.voice_edit} onChange={(on) => void save('voice_edit', on)} />
        </Setting>
        <Setting title={<>{t('AI prompts')} <span className="badge">{t('Beta')}</span></>} detail={settings.ai_prompt ? <><kbd>{shortcutLabel(settings.shortcut === 'Ctrl+Win' ? 'Ctrl+Win+Shift' : 'Ctrl+Alt+Shift+Space')}</kbd> {t('Turns what you say into a clear prompt for an AI.')}</> : t('Turns what you say into a clear prompt for an AI.')}>
          <Toggle label={t('AI prompts')} on={settings.ai_prompt} onChange={(on) => void save('ai_prompt', on)} />
        </Setting>
        {settings.ai_prompt && <PromptModel settings={settings} save={save} downloads={downloads} models={models} />}
      </div>
    </section>
    <SettingsDetails title={<>{t('App styles')} <span className="badge">{t('Beta')}</span></>} initiallyOpen={showStyles} summary={rules ? t('{count} rules', { count: rules }) : undefined}>
      <AppStyles settings={settings} save={save} />
    </SettingsDetails></>}
  </div>;
}

function Privacy({ settings, save, showCards, onHideCards }: SettingsProps & { showCards: boolean; onHideCards: () => void }) {
  const { confirm } = useLayers();
  async function changeLimit(key: 'history_days' | 'audio_days', value: string) {
    const days = Number(value);
    if (days > 0 && (settings[key] === 0 || days < settings[key])) {
      const history = key === 'history_days';
      if (!await confirm({
        title: history ? t('Delete older dictations?') : t('Delete older recordings?'),
        text: history
          ? t('This permanently deletes existing dictations older than {count} days, including their audio. Future dictations expire after {count} days.', { count: days })
          : t('This permanently deletes audio older than {count} days, including recordings waiting for recovery. Saved text stays in History.', { count: days }),
        action: t('Apply and delete'),
      })) return;
    }
    await save(key, days);
  }
  return <div className="settings-panel">
    <FeatureCard show={showCards} onHide={onHideCards} image="/cards/card-moss.jpg"
      title={t('Private by nature.')} description={settings.speech_server.on || settings.text_server.on
        ? t('Your history stays on this device. What you dictate goes to the server you chose.') : t('Your recordings and history stay on this device.')} />
    <div className="stack">
      <Setting title={t('Keep dictations')} detail={t('When text expires, its audio is deleted too.')}>
        <Select label={t('Keep dictations')} value={String(settings.history_days)} options={retention()} onChange={(value) => void changeLimit('history_days', value)} />
      </Setting>
      <Setting title={t('Save audio')} detail={t('Failed dictations still save audio for recovery.')}>
        <Toggle label={t('Save audio')} on={settings.keep_audio} onChange={(on) => void save('keep_audio', on)} />
      </Setting>
      <Setting title={t('Keep audio')} detail={t('Also applies to failed recordings.')}>
        <Select label={t('Keep audio')} value={String(settings.audio_days)} options={retention()} onChange={(value) => void changeLimit('audio_days', value)} />
      </Setting>
    </div>
    <div className="stack">
      <Setting title={<>{t('Learn from corrections')} <span className="badge">{t('Beta')}</span></>} detail={t('Review dictionary suggestions from text edits.')}>
        <Toggle label={t('Learn from corrections')} on={settings.learn_corrections} onChange={(on) => void save('learn_corrections', on)} />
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
  const current = progress?.kind === active ? progress : null;
  const engines = active === 'engines';
  const percent = current && current.total > 0 ? Math.max(0, Math.min(100, Math.round(100 * current.downloaded / current.total))) : 0;
  const checking = !!current && /verif|complete/i.test(current.stage);
  const name = model?.label ?? '';
  const label = engines ? t('Setting up local engines') : `${checking ? t('Checking') : t('Downloading')} ${name}`.trim();
  return <Reveal open={active !== null && active !== 'pair'}><div className="tile download">
    <div className="download-line"><div className="setting-text" role="status"><span>{label}</span><small>{engines ? t('This takes a moment.') : checking ? t('Verifying the file') : current?.total ? t('{done} of {total}', { done: formatBytes(current.downloaded), total: formatBytes(current.total) }) : t('Starting')}</small></div>
      <Button disabled={canceling} onClick={() => void cancel()}>{canceling ? t('Stopping') : t('Cancel')}</Button></div>
    <div className="progress" role="progressbar" aria-label={t('Download')} aria-valuemin={0} aria-valuemax={100} aria-valuenow={engines || checking ? undefined : percent}><span className={engines ? 'unknown' : ''} style={{ width: `${checking ? 100 : percent}%` }} /></div>
  </div></Reveal>;
}

function Models({ settings, store, downloads, save, setup, showCards }: { settings: Settings; store: SettingsStore; downloads: ModelDownloads; save: SettingsStore['save']; setup: Setup; showCards: boolean }) {
  const { engines } = store;
  const { models, pair, enginesReady, remaining, custom, inUse } = setup;
  const busy = downloads.active !== null;
  const gpu = enginesReady && [engines?.speech.backend, engines?.text.backend].some((value) => value && value !== 'CPU');
  const selected = (model: ModelOption) => settings[model.kind === 'speech' ? 'speech_model_path' : 'text_model_path'] === model.path;

  function modelSelect(kind: 'speech' | 'text') {
    const speech = kind === 'speech';
    const key = speech ? 'speech_model_path' : 'text_model_path';
    const title = speech ? t('Speech recognition') : t('Text cleanup');
    const options = models.filter((model) => model.kind === kind);
    const path = settings[key];
    const current = options.find(selected);
    // With a server the check says nothing about the file.
    const valid = !!path && (settings[`${kind}_server`].on || store.ready?.[kind]) && (!current || current.installed);
    const server = settings[`${kind}_server`];
    const detail = server.on ? t('Not used now. {host} does this.', { host: serverHost(server.url) })
      : path && !valid ? t('File missing or invalid')
      : !speech && settings.fast_mode ? t('Fast mode skips cleanup.')
      : speech ? t('Turns your voice into text.') : t('Also used for translation and voice editing.');
    const choices = options.map((model) => {
      const installed = model.installed && (model !== current || valid);
      const size = formatBytes(model.size);
      return {
        value: model.id, label: model.label, icon: modelIcon(model.id),
        tooltip: translate(model.detail) + (model.recommended ? ` · ${t('Recommended')}` : ''),
        action: (installed ? size : <><Icon name="download" size={14} /><span aria-label={t('Download {size}', { size })}>{size}</span></>) as ReactNode,
        disabled: !installed && !downloads.listening,
      };
    });
    if (valid && !current) choices.push({
      value: 'custom', label: path.split(/[\\/]/).pop() || t('Own file'), icon: 'chip', tooltip: t('Own file'), action: undefined, disabled: false,
    });
    return <Setting title={title} detail={detail}>
      <Select label={title} options={choices} value={valid ? current?.id ?? 'custom' : ''}
        placeholder={desktopAvailable ? t('Choose model') : t('Desktop only')} disabled={busy || !choices.some((choice) => !choice.disabled)}
        onChange={(id) => {
          const model = options.find((option) => option.id === id);
          if (!model) return;
          if (model.installed && model !== current) void save(key, model.path);
          else void downloads.download(kind, model.id);
        }} />
    </Setting>;
  }

  const hardware = !desktopAvailable ? t('Desktop only') : !engines ? t('Checking') : !enginesReady ? t('Setup needed')
    : gpu ? t('GPU beta') : custom ? t('Custom') : 'CPU';

  return <div className="settings-panel">
    <Notice danger message={setup.error || downloads.error} action={setup.canUseCpu && <Button onClick={() => void setup.start(true)}>{t('Use CPU only')}</Button>} />
    <Notice message={downloads.message} />
    <Download downloads={downloads} model={models.find((option) => option.id === downloads.activeModel)} />
    <SetupCard setup={setup} downloads={downloads} photo={showCards} />
    <section className="settings-group model-group">
      <div className="model-heading">
        <h2>{t('Local models')}</h2>
        {inUse && <span className="state"><Icon name="check" size={16} />{t('Recommended')}</span>}
        {pair.length === 2 && !inUse && setup.stage === 'ready' && <Button disabled={busy || !downloads.listening} onClick={() => void setup.start()}>
          {t('Use recommended')}{remaining > 0 && ` · ${formatBytes(remaining)}`}
        </Button>}
      </div>
      <div className="stack">
        {modelSelect('speech')}
        {modelSelect('text')}
      </div>
    </section>
    <div className="stack model-tools">
      <SettingsDetails title={<>{t('Servers and APIs')} <span className="badge">{t('Beta')}</span></>}
        summary={[...new Set([settings.speech_server, settings.text_server].filter(({ on }) => on).map(({ url }) => serverHost(url)))].join(', ') || t('Off')}>
        <Servers settings={settings} save={save} />
      </SettingsDetails>
      <SettingsDetails title={t('Engines')} summary={hardware}>
        <div className="stack">
          {!onPhone && <Setting title={t('Hardware')} detail={
            !desktopAvailable ? t('Available in the desktop app') : !engines ? t('Checking') : enginesReady ? <>
              {t('Speech')} · {engines.speech.backend ?? t('Custom')}<br />{t('Text')} · {engines.text.backend ?? t('Custom')}
              {gpu && <><br />{t('If dictation stalls, switch to CPU.')}</>}
            </> : custom ? t('Check your engine paths under Own files.') : t('Auto-detect your GPU or use CPU only. Downloads up to 90 MB.')
          }>
            {engines && !custom && <div className="engine-actions">
              <Button disabled={busy} onClick={() => void downloads.install(!!gpu)}>{gpu ? t('Use CPU') : enginesReady ? t('Detect GPU') : t('Install')}</Button>
              {!enginesReady && !gpu && <Button disabled={busy} onClick={() => void downloads.install(true)}>{t('CPU only')}</Button>}
            </div>}
          </Setting>}
          <Setting title={<>{t('Keep models loaded')} <span className="badge">{t('Beta')}</span></>} detail={settings.warm_minutes === WARM_ALWAYS ? t('Every dictation starts at once, even the first one. Uses extra memory all the time.') : t('Keeps the models ready between dictations. Uses extra memory.')}>
            <Select label={t('Keep models loaded')} value={String(settings.warm_minutes)} options={warmTimes()} onChange={(value) => void save('warm_minutes', Number(value))} />
          </Setting>
        </div>
      </SettingsDetails>
      {!onPhone && <SettingsDetails title={t('Own files')}>
        <div className="stack">
          <PathField disabled={busy} label={t('Speech model')} value={settings.speech_model_path ?? ''} onSave={(value) => void save('speech_model_path', value || null)} />
          <PathField disabled={busy} label={t('Text model')} value={settings.text_model_path ?? ''} onSave={(value) => void save('text_model_path', value || null)} />
          <PathField disabled={busy} label={t('Speech engine')} value={settings.asr_binary} onSave={(value) => void save('asr_binary', value)} />
          <PathField disabled={busy} label={t('Text engine')} value={settings.llama_binary} onSave={(value) => void save('llama_binary', value)} />
        </div>
      </SettingsDetails>}
    </div>
  </div>;
}

export function SettingsPage({ appUpdate, canInstall, section: requestedSection, onSection, store, downloads, setup, onIntroduction, theme, onTheme, showCards, onShowCards }: {
  appUpdate: ReturnType<typeof useAppUpdate>; canInstall: boolean;
  section: SettingsSection | 'appStyles'; onSection: (section: SettingsSection) => void; store: SettingsStore; downloads: ModelDownloads; setup: Setup; onIntroduction: () => void; theme: Theme; onTheme: (theme: Theme) => void; showCards: boolean; onShowCards: (show: boolean) => void;
}) {
  const section = requestedSection === 'appStyles' ? 'writing' : requestedSection;
  const [preview, setPreview] = useState<Settings>(demoSettings);
  const activeSettings = desktopAvailable ? store.settings : preview;
  const save: SettingsStore['save'] = useCallback(async (key, value, related) => {
    if (desktopAvailable) return store.save(key, value, related);
    setPreview((current) => ({ ...current, ...related, [key]: value }));
    if (key === 'app_language') void loadLanguage(value === 'system' ? navigator.language : String(value));
  }, [store]);

  function content() {
    if (section === 'look') return <div className="settings-panel">
      <div className="stack">
        {activeSettings && <Setting title={t('App language')} detail={t('For menus, buttons and messages.')}>
          <Select label={t('App language')} value={activeSettings.app_language} onChange={(value) => void save('app_language', value)}
            options={[{ value: 'system', label: t('Like the system') }, ...appLanguages.map(({ code, name }) => ({ value: code, label: name }))]} />
        </Setting>}
        <Setting title={t('Theme')}><Segments label={t('Theme')} value={theme} onChange={onTheme} options={[{ value: 'system', label: t('Like the system') }, { value: 'light', label: t('Light') }, { value: 'dark', label: t('Dark') }]} /></Setting>
        <Setting title={t('Show feature cards')} detail={t('On Home and in Dictionary, Privacy and Models.')}>
          <Toggle label={t('Show feature cards')} on={showCards} onChange={onShowCards} />
        </Setting>
        <Setting title={t('Introduction')} detail={t('Go through models, microphone and a first dictation.')}>
          <Button onClick={onIntroduction}>{t('Open')}</Button>
        </Setting>
      </div>
      {activeSettings && !onPhone && <div className="stack">
          <Setting title={t('Open at sign-in')} detail={t('Riplet waits in the background. Use its small icon near the clock to quit.')}>
            <Toggle label={t('Open at sign-in')} on={activeSettings.autostart} onChange={(on) => void save('autostart', on)} />
          </Setting>
      </div>}
      <div className="stack">
        <Setting title={'Riplet ' + version} detail={<span role="status">{appUpdate.message}</span>}>
          <Button disabled={!desktopAvailable || appUpdate.busy || (appUpdate.available && !canInstall)} onClick={appUpdate.run}>
            {appUpdate.available ? onPhone ? t('Download') : t('Install and restart') : t('Check for updates')}
          </Button>
        </Setting>
      </div>
    </div>;
    if (!activeSettings) return null;
    switch (section) {
      case 'recording': return <Recording settings={activeSettings} save={save} downloads={downloads} />;
      case 'writing': return <Writing showStyles={requestedSection === 'appStyles'} settings={activeSettings} save={save} downloads={downloads} models={setup.models} needsText={store.ready?.text === false} openModels={() => onSection('models')} />;
      case 'privacy': return <Privacy settings={activeSettings} save={save} showCards={showCards} onHideCards={() => onShowCards(false)} />;
      case 'models': return <Models settings={activeSettings} store={store} downloads={downloads} save={save} setup={setup} showCards={showCards} />;
    }
  }
  return <>
    <h1>{t('Settings')}</h1>
    {!desktopAvailable && <Notice message={t('Preview mode. Open Riplet as a desktop app to save settings.')} />}
    <div className="settings">
      <nav aria-label={t('Settings')}>{sections.map(({ id, label, icon }) => <button key={id} type="button" className="nav-link" aria-current={section === id ? 'page' : undefined} onClick={() => onSection(id)}><Icon name={icon} /><span>{t(label)}</span></button>)}</nav>
      <div className="fade" key={section}>
        <Notice danger message={store.error} />
        {content()}
      </div>
    </div>
  </>;
}
