import type { DictionaryEntry, HistoryEntry, HomeHistory, ModelOption, Settings } from './ipc';

const minutesAgo = (minutes: number) => new Date(Date.now() - minutes * 60_000).toISOString();

export const demoSettings: Settings = {
  app_language: 'system',
  language: 'auto',
  microphone: null,
  shortcut: 'Ctrl+Win',
  speech_model_path: null,
  text_model_path: null,
  asr_binary: 'nemo-speech',
  llama_binary: 'llama-server',
  overlay_preview: true,
  compact_overlay: false,
  overlay_shortcut_only: false,
  overlay_dock: 'bottom',
  overlay_over_fullscreen: false,
  shortcut_mode: 'hybrid',
  paste_method: 'direct',
  fast_mode: false,
  autostart: false,
  duck_audio: true,
  sounds: true,
  keep_audio: true,
  history_days: 30,
  audio_days: 7,
  warm_minutes: 5,
  translation: 'off',
  voice_edit: true,
  ai_prompt: true,
  prompt_model_path: null,
  learn_corrections: true,
  app_styles: {
    'outlook.exe': 'formal',
    'slack.exe': 'chat',
  },
  speech_server: { on: false, url: '', model: '' },
  text_server: { on: false, url: '', model: '' },
};

export const demoServer = ['example-chat-large', 'example-chat-small', 'whisper-large-v3', 'whisper-large-v3-turbo'];

export const demoModels: ModelOption[] = [
  { id: 'nemotron-3.5-asr-0.6b', kind: 'speech', label: 'Nemotron 3.5 ASR 0.6B', detail: 'Shows words as you speak', size: 742_090_464, path: '', recommended: true, installed: false, active: false },
  { id: 'parakeet-tdt-0.6b-v3', kind: 'speech', label: 'Parakeet TDT 0.6B v3', detail: '25 European languages, with punctuation', size: 713_975_456, path: '', recommended: false, installed: false, active: false },
  { id: 'nemotron-asr-en-0.6b', kind: 'speech', label: 'Nemotron English 0.6B', detail: 'English only, shows words as you speak', size: 699_872_960, path: '', recommended: false, installed: false, active: false },
  { id: 'whisper-small', kind: 'speech', label: 'Whisper small', detail: 'All languages, small file, text after you stop', size: 264_464_607, path: '', recommended: false, installed: false, active: false },
  { id: 'whisper-large-v3-turbo', kind: 'speech', label: 'Whisper large v3 turbo', detail: 'All languages, slow, text after you stop', size: 574_041_195, path: '', recommended: false, installed: false, active: false },
  { id: 'qwen3.5-0.8b', kind: 'text', label: 'Qwen3.5 0.8B', detail: 'Quick dictation cleanup', size: 532_517_120, path: '', recommended: true, installed: false, active: false },
  { id: 'qwen3.5-4b', kind: 'text', label: 'Qwen3.5 4B', detail: 'More detailed edits', size: 2_740_937_888, path: '', recommended: false, installed: false, active: false },
];

export const demoEntries: HistoryEntry[] = [
  {
    id: -1,
    created_at: minutesAgo(12),
    language: 'en-US',
    raw_transcript: 'Plan the launch notes for next Tuesday and send them to the team',
    final_text: 'Plan the launch notes for next Tuesday and send them to the team.',
    status: 'completed',
    has_audio: false,
  },
  {
    id: -2,
    created_at: minutesAgo(48),
    language: 'en-US',
    raw_transcript: 'Remind me to call the design team after lunch',
    final_text: 'Remind me to call the design team after lunch.',
    status: 'completed',
    has_audio: false,
  },
  {
    id: -3,
    created_at: minutesAgo(95),
    language: 'en-US',
    raw_transcript: 'The new onboarding flow feels calm clear and much easier to use',
    final_text: 'The new onboarding flow feels calm, clear, and much easier to use.',
    status: 'completed',
    has_audio: false,
  },
];

export const demoHomeHistory: HomeHistory = {
  entries: demoEntries,
  counts: demoEntries.map((entry) => [entry.created_at, entry.final_text.split(/\s+/).length]),
};

export const demoDictionary: DictionaryEntry[] = [
  { id: -1, phrase: 'riplet', replacement: 'Riplet', enabled: true },
  { id: -2, phrase: 'fig tree', replacement: 'Figtree', enabled: true },
  { id: -3, phrase: 'whisper flow', replacement: 'WhisperFlow', enabled: true },
  { id: -4, phrase: 'kasto labs', replacement: 'Kasto Labs', enabled: true },
];

// Deterministic multi-week sample data used only in browser preview when desktop SQLite is absent.
export const demoInsightsHistory: HistoryEntry[] = (() => {
  const samples = [
    { raw: 'also äh kannst du das padding bei den cards noch etwas sauberer machen', final: 'Kannst du das Padding bei den Cards noch etwas sauberer machen?', lang: 'de-DE' },
    { raw: 'um let us refine the settings spacing and center all the icons nicely', final: 'Let us refine the settings spacing and center all the icons nicely.', lang: 'en-US' },
    { raw: 'ich brauche morgen äh milch eier brot und kaffee für das team meeting', final: 'Ich brauche morgen: Milch, Eier, Brot und Kaffee für das Team-Meeting.', lang: 'de-DE' },
    { raw: 'halt make sure the nature cards can be hidden cleanly in settings and on home', final: 'Make sure the nature cards can be hidden cleanly in Settings and on Home.', lang: 'en-US' },
    { raw: 'kannst du es auch so machen dass die sidebar eingeklappt perfekt ausgerichtet ist', final: 'Kannst du es auch so machen, dass die Sidebar eingeklappt perfekt ausgerichtet ist?', lang: 'de-DE' },
    { raw: 'uh please review the local speech pipeline and double check latency before release so every dictation feels instant and calm across light and dark mode', final: 'Please review the local speech pipeline and double-check latency before release, so every dictation feels instant and calm across light and dark mode.', lang: 'en-US' },
    { raw: 'halt schreib eine kurze zusammenfassung der letzten änderungen für das design review', final: 'Schreib eine kurze Zusammenfassung der letzten Änderungen für das Design-Review.', lang: 'de-DE' },
    { raw: 'quick note to self check contrast on the forest card in bright sunlight', final: 'Quick note to self: check contrast on the forest card in bright sunlight.', lang: 'en-US' },
  ];
  const entries: HistoryEntry[] = [];
  const now = Date.now();
  let id = -100;
  for (let day = 0; day < 105; day++) {
    // Organic activity pattern with a few quiet days and realistic streaks.
    const seed = ((day * 37 + 13) % 19);
    const count = day === 0 ? 3 : day === 1 ? 4 : day === 2 ? 2 : day === 3 ? 3 : seed < 5 ? 0 : seed < 11 ? 1 : seed < 16 ? 2 : 4;
    for (let i = 0; i < count; i++) {
      const sample = samples[(day + i * 3) % samples.length];
      const timestamp = new Date(now - day * 86_400_000 - (i + 1) * 3_600_000).toISOString();
      entries.push({
        id: id--,
        created_at: timestamp,
        language: sample.lang,
        raw_transcript: sample.raw,
        final_text: sample.final,
        status: 'completed',
        has_audio: false,
      });
    }
  }
  return entries;
})();
