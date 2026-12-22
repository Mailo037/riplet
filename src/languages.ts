import { locale, localName, t } from './i18n';

// The Rust list in src-tauri/src/languages.rs must match; a test there checks it.
// `action` shows the language's own name at the end of a menu row.
// `extra` languages need the optional Whisper download.
export const languages: { value: string; label: string; action?: string; extra?: true }[] = [
  { value: 'auto', label: 'Auto-detect' },
  { value: 'af-ZA', label: 'Afrikaans', extra: true },
  { value: 'ar-AR', label: 'Arabic', action: 'العربية' },
  { value: 'bg-BG', label: 'Bulgarian', action: 'Български' },
  { value: 'zh-CN', label: 'Chinese', action: '中文' },
  { value: 'hr-HR', label: 'Croatian', action: 'Hrvatski' },
  { value: 'cs-CZ', label: 'Czech', action: 'Čeština' },
  { value: 'da-DK', label: 'Danish', action: 'Dansk' },
  { value: 'nl-NL', label: 'Dutch', action: 'Nederlands' },
  { value: 'en-US', label: 'English' },
  { value: 'et-EE', label: 'Estonian', action: 'Eesti' },
  { value: 'fi-FI', label: 'Finnish', action: 'Suomi' },
  { value: 'fr-FR', label: 'French', action: 'Français' },
  { value: 'de-DE', label: 'German', action: 'Deutsch' },
  { value: 'hi-IN', label: 'Hindi', action: 'हिन्दी' },
  { value: 'hu-HU', label: 'Hungarian', action: 'Magyar' },
  { value: 'it-IT', label: 'Italian', action: 'Italiano' },
  { value: 'ja-JP', label: 'Japanese', action: '日本語' },
  { value: 'ko-KR', label: 'Korean', action: '한국어' },
  { value: 'nb-NO', label: 'Norwegian', action: 'Norsk' },
  { value: 'pl-PL', label: 'Polish', action: 'Polski' },
  { value: 'pt-BR', label: 'Portuguese (Brazil)', action: 'Português' },
  { value: 'pt-PT', label: 'Portuguese (Portugal)', action: 'Português' },
  { value: 'ro-RO', label: 'Romanian', action: 'Română' },
  { value: 'ru-RU', label: 'Russian', action: 'Русский' },
  { value: 'sk-SK', label: 'Slovak', action: 'Slovenčina' },
  { value: 'es-ES', label: 'Spanish', action: 'Español' },
  { value: 'sv-SE', label: 'Swedish', action: 'Svenska' },
  { value: 'tr-TR', label: 'Turkish', action: 'Türkçe' },
  { value: 'uk-UA', label: 'Ukrainian', action: 'Українська' },
  { value: 'vi-VN', label: 'Vietnamese', action: 'Tiếng Việt' },
];

// For menus, by the names used in the language of the app. Without `extra`, only what works right after the normal setup.
export function languageOptions(extra = true) {
  const [auto, ...rest] = languages.filter((language) => extra || !language.extra);
  const named = rest.map((language) => {
    const label = languageLabel(language.value);
    return { ...language, label, action: language.action === label ? undefined : language.action };
  });
  return [{ ...auto, label: t('Auto-detect') }, ...named.sort((a, b) => a.label.localeCompare(b.label, locale()))];
}

export function languageLabel(code: string): string {
  if (!code || code === 'auto') return t('Auto-detected');
  const base = code.split('-')[0].toLowerCase();
  const known = languages.find(({ value }) => value === code)
    ?? languages.find(({ value }) => value.split('-')[0] === base);
  return known ? localName(known.value) ?? known.label : code;
}
