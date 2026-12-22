import { useEffect, useState, type FormEvent } from 'react';
import { demoServer } from '../demoData';
import type { SettingsStore } from '../hooks';
import { t } from '../i18n';
import { api, desktopAvailable, errorMessage, type Settings } from '../ipc';
import { Button, Select, Setting } from '../ui/base';

type Kind = 'speech' | 'text';
type Provider = 'local' | 'openai' | 'groq' | 'own';
const services = { openai: 'https://api.openai.com/v1', groq: 'https://api.groq.com/openai/v1' } as const;

export function serverHost(url: string) {
  try { return new URL(url).host; } catch { return url; }
}

// Some servers name a model after its whole Windows path.
const modelLabel = (name: string) => name.includes('\\') ? name.split('\\').pop()! : name;

// Servers list every model they have. An unusual name must stay reachable, so an empty result shows all.
function fitting(kind: Kind, models: string[]) {
  const hears = /whisper|transcri|parakeet|voxtral|canary|asr|stt/i;
  const other = /tts|embed|moderation|dall-e|image|audio|realtime|sora|rerank|guard|diarize/i;
  const found = models.filter((model) => kind === 'speech' ? hears.test(model) && !/tts|realtime|diarize/i.test(model) : !hears.test(model) && !other.test(model));
  return found.length ? found : models;
}

function providerOf(url: string): Provider {
  if (!url) return 'local';
  return url === services.openai ? 'openai' : url === services.groq ? 'groq' : 'own';
}

function Server({ kind, settings, save }: { kind: Kind; settings: Settings; save: SettingsStore['save'] }) {
  const key = kind === 'speech' ? 'speech_server' : 'text_server';
  const other = kind === 'speech' ? 'text_server' : 'speech_server';
  const server = settings[key];
  const title = kind === 'speech' ? t('Speech recognition') : t('Text cleanup');
  const [provider, setProvider] = useState<Provider>(server.on ? providerOf(server.url) : 'local');
  const [address, setAddress] = useState(providerOf(server.url) === 'own' ? server.url : '');
  const [secret, setSecret] = useState('');
  const [model, setModel] = useState(server.model);
  const [hasKey, setHasKey] = useState(false);
  const [models, setModels] = useState<string[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const url = provider === 'local' ? '' : provider === 'own' ? address.trim() : services[provider];
  const known = !!url && server.url === url;

  useEffect(() => setModel(server.model), [server.model]);
  useEffect(() => {
    let current = true;
    setHasKey(false);
    if (url && desktopAvailable) api.hasServerKey(url).then((has) => { if (current) setHasKey(has); }).catch(() => undefined);
    return () => { current = false; };
  }, [url, settings.speech_server, settings.text_server]);

  function choose(next: Provider) {
    setProvider(next);
    setSecret('');
    setModels(null);
    setError(null);
    // The server that was used last comes back with one click. Every other one has to be connected first.
    const nextUrl = next === 'local' ? '' : next === 'own' ? address.trim() : services[next];
    void save(key, { ...server, on: !!nextUrl && nextUrl === server.url && !!server.model });
  }

  async function connect(event: FormEvent) {
    event.preventDefault();
    if (busy || !url) return;
    setBusy(true);
    setError(null);
    try {
      const found = desktopAvailable ? await api.connectServer(url, secret || null) : { url, models: demoServer };
      const list = fitting(kind, found.models);
      const kept = found.url === server.url && (!list.length || list.includes(server.model)) ? server.model : '';
      if (provider === 'own') setAddress(found.url);
      setSecret('');
      setModels(list);
      await save(key, { on: !!kept, url: found.url, model: kept });
    } catch (cause) {
      setModels(null);
      setError(errorMessage(cause));
    } finally { setBusy(false); }
  }

  async function forget() {
    setError(null);
    try {
      await api.forgetServerKey(url);
      setHasKey(false);
      setModels(null);
      // Both jobs can share one key.
      const same = serverHost(settings[other].url) === serverHost(url);
      await save(key, { ...server, on: false }, same ? { [other]: { ...settings[other], on: false } } : undefined);
    } catch (cause) { setError(errorMessage(cause)); }
  }

  const pick = (next: string) => { if (next.trim()) void save(key, { ...server, on: true, model: next.trim() }); };
  const host = serverHost(url);
  const ready = known && (models !== null || !!server.model);
  return <>
    <Setting title={title} detail={provider === 'local' ? t('Runs on this device.')
      : !host ? t('Everything you say goes to this server.')
      : kind === 'speech' ? t('Your recordings go to {host}.', { host }) : t('Your text goes to {host}, also text you select for voice editing.', { host })}>
      <Select label={title} value={provider} disabled={busy} onChange={choose} options={[
        { value: 'local', label: t('This device'), icon: 'monitor' }, { value: 'openai', label: 'OpenAI', icon: 'openai' }, { value: 'groq', label: 'Groq', icon: 'groq' },
        { value: 'own', label: t('Own server'), icon: 'server', tooltip: t('Any server with the OpenAI format') },
      ]} />
    </Setting>
    {provider !== 'local' && <form className="server-form" onSubmit={(event) => void connect(event)}>
      {provider === 'own' && <label className="tile path"><span>{t('Address')}</span>
        <input className="field" value={address} disabled={busy} spellCheck={false} placeholder="http://192.168.1.20:8080" onChange={(event) => { setAddress(event.target.value); setModels(null); }} /></label>}
      <label className="tile path"><span>{t('API key')}</span>
        <input className="field" type="password" autoComplete="off" value={secret} disabled={busy} placeholder={hasKey ? t('Saved on this device') : provider === 'own' ? t('Only if your server needs one') : ''} onChange={(event) => setSecret(event.target.value)} /></label>
      {ready && (models?.length ? <div className="tile path"><span>{t('Model')}</span>
        <Select label={t('Model')} value={server.model} placeholder={t('Choose model')} disabled={busy} onChange={pick}
          options={[...new Set([...(server.model ? [server.model] : []), ...models])].map((name) => ({ value: name, label: modelLabel(name) }))} />
      </div> : <label className="tile path"><span>{t('Model')}</span>
        <input className="field" value={model} disabled={busy} spellCheck={false} placeholder={t('Name of the model')} onChange={(event) => setModel(event.target.value)}
          onBlur={() => { if (model.trim() !== server.model || !server.on) pick(model); }} onKeyDown={(event) => { if (event.key === 'Enter') { event.preventDefault(); event.currentTarget.blur(); } }} /></label>)}
      <div className="tile server-actions">
        <small role={error ? 'alert' : 'status'} className={error ? 'server-error' : ''}>{error ?? (server.on && known ? t('In use') : models ? t('Choose a model to turn this on.') : '')}</small>
        {hasKey && <Button disabled={busy} onClick={() => void forget()}>{t('Remove key')}</Button>}
        <Button type="submit" kind={server.on && known ? undefined : 'main'} disabled={busy || !url || (provider !== 'own' && !hasKey && !secret && desktopAvailable)}>{busy ? t('Checking') : t('Connect')}</Button>
      </div>
    </form>}
  </>;
}

export function Servers({ settings, save }: { settings: Settings; save: SettingsStore['save'] }) {
  return <div className="stack">
    <Server kind="speech" settings={settings} save={save} />
    <Server kind="text" settings={settings} save={save} />
  </div>;
}
