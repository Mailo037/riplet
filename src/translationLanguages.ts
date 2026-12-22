import { languageLabel, languages } from './languages';
import type { MenuItem } from './ui/layers';

// What the text model can translate into. Spoken languages are a list of their own.
// The label goes into the prompt, so it has to be the English name.
export const translationLanguages: Pick<MenuItem, 'label' | 'action'>[] = [
  { label: 'Afrikaans' },
  { label: 'Arabic', action: 'العربية' },
  { label: 'Chinese', action: '中文' },
  { label: 'Czech', action: 'Čeština' },
  { label: 'Danish', action: 'Dansk' },
  { label: 'Dutch', action: 'Nederlands' },
  { label: 'English' },
  { label: 'French', action: 'Français' },
  { label: 'German', action: 'Deutsch' },
  { label: 'Italian', action: 'Italiano' },
  { label: 'Japanese', action: '日本語' },
  { label: 'Korean', action: '한국어' },
  { label: 'Norwegian', action: 'Norsk' },
  { label: 'Polish', action: 'Polski' },
  { label: 'Portuguese', action: 'Português' },
  { label: 'Romanian', action: 'Română' },
  { label: 'Russian', action: 'Русский' },
  { label: 'Spanish', action: 'Español' },
  { label: 'Swedish', action: 'Svenska' },
  { label: 'Turkish', action: 'Türkçe' },
  { label: 'Ukrainian', action: 'Українська' },
];

// For people. The languages here are all among the spoken ones.
export function translationName(label: string) {
  return languageLabel(languages.find((language) => language.label.startsWith(label))?.value ?? label);
}

const KEY = 'riplet-scratchpad-language';

export function savedLanguage(): string | null {
  try {
    const saved = localStorage.getItem(KEY);
    return translationLanguages.some(({ label }) => label === saved) ? saved : null;
  } catch { return null; }
}

export function saveLanguage(language: string) {
  try { localStorage.setItem(KEY, language); } catch { /* Storage may be unavailable. */ }
}
