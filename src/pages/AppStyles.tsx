import { useState, type FormEvent } from 'react';
import type { SettingsStore } from '../hooks';
import { t, type Text } from '../i18n';
import type { Settings } from '../ipc';
import { onWindows } from '../platform';
import { Button, IconButton, Select } from '../ui/base';

type StyleKind = Settings['app_styles'][string];

// Programs on Windows end like this. Other systems only have the name.
const ending = onWindows ? '.exe' : '';

const styleOptions: { value: StyleKind; label: Text }[] = [
  { value: 'default', label: 'Default' },
  { value: 'formal', label: 'Formal' },
  { value: 'chat', label: 'Chat' },
  { value: 'verbatim', label: 'Verbatim' },
];

const styleHints: Record<StyleKind, Text> = {
  default: 'Natural punctuation and cleanup',
  formal: 'Polished phrasing for email and documents',
  chat: 'Short, relaxed phrasing for messages',
  verbatim: 'Keep wording close to what you say',
};

export function AppStyles({ settings, save }: { settings: Settings; save: SettingsStore['save'] }) {
  const [appName, setAppName] = useState('');
  const [style, setStyle] = useState<StyleKind>('formal');
  const options = styleOptions.map((option) => ({ ...option, label: t(option.label) }));
  const entries = Object.entries(settings.app_styles ?? {}).sort(([a], [b]) => a.localeCompare(b));

  async function add(event: FormEvent) {
    event.preventDefault();
    const entered = appName.trim().toLowerCase();
    if (!entered || entered === ending || /[\\/]/.test(entered)) return;
    const cleaned = entered.endsWith(ending) ? entered : entered + ending;
    await save('app_styles', { ...(settings.app_styles ?? {}), [cleaned]: style });
    setAppName('');
  }

  async function update(name: string, next: StyleKind) {
    await save('app_styles', { ...(settings.app_styles ?? {}), [name]: next });
  }

  async function remove(name: string) {
    const next = { ...(settings.app_styles ?? {}) };
    delete next[name];
    await save('app_styles', next);
  }

  return (
    <section aria-label={t('App styles')}>
      <p className="settings-hint">{t('App rules override Fast mode. All styles except Verbatim need a text model.')}</p>
      <form className="tile app-style-form" onSubmit={(event) => void add(event)}>
        <input
          className="field"
          aria-label={t('App name')}
          placeholder={t('App name (e.g. Slack)')}
          maxLength={120}
          value={appName}
          onChange={(event) => setAppName(event.target.value)}
        />
        <Select label={t('Writing style')} value={style} options={options} onChange={setStyle} />
        <Button type="submit" kind="main" icon="plus" disabled={!appName.trim() || appName.trim().toLowerCase() === ending || /[\\/]/.test(appName)}>{t('Add')}</Button>
      </form>
      {entries.length > 0 ? (
        <div className="stack">
          {entries.map(([name, current]) => (
            <div key={name} className="tile setting app-style-row">
              <div className="setting-text">
                <span>{name}</span>
                <small>{t(styleHints[current] ?? styleHints.default)}</small>
              </div>
              <div className="app-style-controls">
                <Select label={t('Style for {name}', { name })} value={current} options={options} onChange={(next) => void update(name, next)} />
                <IconButton className="remove" icon="trash" label={t('Remove {name}', { name })} onClick={() => void remove(name)} />
              </div>
            </div>
          ))}
        </div>
      ) : (
        <div className="tile setting app-style-empty">
          <div className="setting-text">
            <span>{t('No app rules yet')}</span>
            <small>{t('Every app uses your default writing style until you add one.')}</small>
          </div>
        </div>
      )}
    </section>
  );
}
