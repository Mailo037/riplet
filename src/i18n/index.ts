import { useSyncExternalStore } from 'react';
import { languageLabel, languages } from '../languages';
import type german from './de';
import { plurals, sayings as englishSayings } from './en';
import { messages } from './messages';

// A sentence with a number can have several forms. `Intl.PluralRules` picks one by `count`.
export type Entry = string | ({ other: string } & Partial<Record<Intl.LDMLPluralRule, string>>);
// The English text is the key. German lists all of them, and TypeScript checks the other languages against it.
export type Text = keyof typeof german;
export type Texts = Record<Text, Entry>;
export type Values = Record<string, string | number>;
// More ways to say what the bar is doing. Every one must still name the step.
// Steps fit the small bar up to 18 letters, hints fit one line up to 28.
export type Sayings = Record<'Writing it down' | 'Cleaning up' | 'Typing it in' | 'Translating' | 'Editing' | 'Transcribing audio'
  | 'Getting ready. Keep talking.' | 'Text appears when you stop.', string[]>;

// The same codes as in src-tauri/src/words.rs. Menus show each language by its own name.
export const appLanguages = [
  { code: 'de', name: 'Deutsch' },
  { code: 'en', name: 'English' },
  { code: 'es', name: 'Español' },
  { code: 'fr', name: 'Français' },
  { code: 'it', name: 'Italiano' },
  { code: 'pl', name: 'Polski' },
  { code: 'pt', name: 'Português' },
  { code: 'ru', name: 'Русский' },
  { code: 'ja', name: '日本語' },
  { code: 'zh', name: '中文' },
] as const;
type Code = typeof appLanguages[number]['code'];
export type AppLanguage = 'system' | Code;

// Only the language in use is loaded.
const files: Record<Exclude<Code, 'en'>, () => Promise<{ default: Texts; sayings: Sayings }>> = {
  de: () => import('./de'),
  es: () => import('./es'),
  fr: () => import('./fr'),
  it: () => import('./it'),
  ja: () => import('./ja'),
  pl: () => import('./pl'),
  pt: () => import('./pt'),
  ru: () => import('./ru'),
  zh: () => import('./zh'),
};
// Dates and numbers need the region too.
const regions: Partial<Record<Code, string>> = { pt: 'pt-BR', zh: 'zh-CN' };

let code: Code = 'en';
let wanted: Code = 'en';
let texts: Partial<Texts> = plurals;
let sayings = englishSayings;
const listeners = new Set<() => void>();

export const locale = () => regions[code] ?? code;
export const getSayings = () => sayings;

// Has to finish before the first text is drawn. Unknown languages become English.
export async function loadLanguage(language: string) {
  const short = language.split('-')[0].toLowerCase();
  const next = appLanguages.find((item) => item.code === short)?.code ?? 'en';
  wanted = next;
  const file = next === 'en' ? { default: plurals, sayings: englishSayings } : await files[next]();
  // Another choice can have come in between.
  if (next !== wanted) return;
  code = next;
  texts = file.default;
  sayings = file.sayings;
  document.documentElement.lang = locale();
  listeners.forEach((notify) => notify());
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

// Used once at the top of each window. Everything below is drawn again with the new texts.
export const useLanguage = () => useSyncExternalStore(subscribe, locale);

export function t(text: Text, values?: Values): string {
  const entry: Entry = texts[text] ?? text;
  const count = values?.count;
  const form = typeof entry === 'string' ? entry
    : entry[typeof count === 'number' ? new Intl.PluralRules(locale()).select(count) : 'other'] ?? entry.other;
  return values ? form.replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = values[name];
    return value === undefined ? whole : typeof value === 'number' ? value.toLocaleString(locale()) : value;
  }) : form;
}

// Messages with a detail cannot be looked up as they are.
const patterns = messages.filter((text) => text.includes('{')).map((text) => {
  const names: string[] = [];
  const source = text.replace(/[.*+?^$()|[\]\\]/g, '\\$&').replace(/\{(\w+)\}/g, (_, name: string) => { names.push(name); return '([^]+)'; });
  return { text, names, pattern: new RegExp(`^${source}$`) };
});

// `{name}` is always a spoken language, which Rust calls by its English name.
function detail(name: string, value: string) {
  const language = name === 'name' && languages.find(({ label }) => label === value);
  return language ? languageLabel(language.value) : translate(value);
}

// Rust sends its messages in English. An unknown one stays as it is.
export function translate(message: string): string {
  if (message in texts) return t(message as Text);
  for (const { text, names, pattern } of patterns) {
    const match = pattern.exec(message);
    if (match) return t(text, Object.fromEntries(names.map((name, index) => [name, detail(name, match[index + 1])])));
  }
  return message;
}

// The name of a spoken language in the language of the app. English has none here, because Riplet's own list is English.
export function localName(language: string): string | null {
  if (code === 'en') return null;
  // Only Portuguese comes with two regions.
  const spoken = language.startsWith('pt') ? language : language.split('-')[0].replace('nb', 'no');
  const name = new Intl.DisplayNames(locale(), { type: 'language', languageDisplay: 'standard' }).of(spoken);
  return name ? name[0].toLocaleUpperCase(locale()) + name.slice(1) : null;
}
