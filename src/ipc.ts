import { check, type Update } from '@tauri-apps/plugin-updater';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import { translate, type AppLanguage } from './i18n';
import { onPhone } from './platform';

export interface Review {
  id: string;
  kind: 'edit' | 'translate' | 'import' | 'retry';
  inserts: boolean;
  original: string;
  result: string;
}

export interface Snapshot {
  paused?: boolean;
  review?: Review | null;
  mode?: string;
  // The extra key was held, so this dictation becomes a prompt for an AI.
  prompt?: boolean;
  // Why there are no words yet: the engine loads, or it reads everything at the end.
  words?: 'loading' | 'live' | 'after';
  // The Scratchpad window shows this dictation itself, so the small bar stays at rest.
  in_scratchpad?: boolean;
  phase: string;
  raw_transcript: string;
  final_text: string;
  error: string | null;
}

export interface HistoryEntry {
  id: number;
  created_at: string;
  language: string;
  raw_transcript: string;
  final_text: string;
  status: string;
  has_audio: boolean;
}

export interface HomeHistory {
  entries: HistoryEntry[];
  counts: [date: string, words: number][];
}

export interface Note {
  id: number;
  title: string;
  updated_at: string;
  pinned: boolean;
}

export interface DictionaryEntry {
  id: number;
  phrase: string;
  replacement: string;
  enabled: boolean;
}

// The edge or corner of the screen where the small bar rests.
export type Dock = 'top-left' | 'top' | 'top-right' | 'left' | 'right' | 'bottom-left' | 'bottom' | 'bottom-right';

// Models on another computer. The API key is not here: Windows keeps it, and only Rust reads it.
export interface ServerConnection { on: boolean; url: string; model: string }

export interface Settings {
  app_language: AppLanguage;
  language: string;
  microphone: string | null;
  shortcut: string;
  speech_model_path: string | null;
  text_model_path: string | null;
  asr_binary: string;
  llama_binary: string;
  overlay_preview: boolean;
  compact_overlay: boolean;
  overlay_shortcut_only: boolean;
  overlay_dock: Dock;
  overlay_over_fullscreen: boolean;
  shortcut_mode: 'toggle' | 'hold' | 'hybrid';
  paste_method: 'direct' | 'clipboard' | 'clipboard_keep';
  fast_mode: boolean;
  autostart: boolean;
  duck_audio: boolean;
  sounds: boolean;
  keep_audio: boolean;
  history_days: number;
  audio_days: number;
  warm_minutes: number;
  translation: 'off' | 'en' | 'de';
  voice_edit: boolean;
  ai_prompt: boolean;
  // A text model only for these prompts. Without one, the text cleanup does them too.
  prompt_model_path: string | null;
  learn_corrections: boolean;
  app_styles: Record<string, 'formal' | 'chat' | 'verbatim' | 'default'>;
  speech_server: ServerConnection;
  text_server: ServerConnection;
}

// What macOS lets Riplet do. Other systems do not ask, so everything is granted there.
export type Permission = 'open' | 'denied' | 'granted';
export interface Permissions { typing: Permission; microphone: Permission }

export interface ModelStatus {
  speech: boolean;
  text: boolean;
}

export interface RuntimeStatus {
  speech: { available: boolean; path: string; backend: string | null };
  text: { available: boolean; path: string; backend: string | null };
}

export interface RecoverableRecording {
  name: string;
  bytes: number;
}

export type ModelKind = 'speech' | 'text' | 'whisper';

export interface ModelOption {
  id: string;
  kind: ModelKind;
  label: string;
  detail: string;
  size: number;
  path: string;
  recommended: boolean;
  // Missing if the model knows every language.
  languages?: string[] | null;
  installed: boolean;
  active: boolean;
}

export interface ModelDownloadProgress {
  kind: ModelKind;
  downloaded: number;
  total: number;
  stage: string;
  // Part of the first setup.
  pair: boolean;
}

export const desktopAvailable = isTauri();

// As it was sent, in English. Only for comparing; `errorMessage` is for people.
export function rawMessage(error: unknown): string {
  if (typeof error === 'string') return error;
  if (error instanceof Error) return error.message;
  return 'An unexpected desktop error occurred. Try again.';
}

export const errorMessage = (error: unknown) => translate(rawMessage(error));
export const isCancelled = (error: unknown) => /cancel/i.test(rawMessage(error));

export const api = {
  // On Android Riplet downloads the new app itself and hands it to the installer of the phone.
  checkForUpdates: () => (onPhone ? invoke<{ version: string } | null>('newer_version') : check({ timeout: 20000 })),
  // On Windows and Android the installer closes Riplet, so the last step only runs elsewhere.
  installUpdate: async (update: Update | { version: string }) => {
    if (!('downloadAndInstall' in update)) return invoke<void>('install_version', update);
    await update.downloadAndInstall(undefined, { timeout: 300000 });
    await invoke<void>('restart_app');
  },
  onUpdateProgress: (callback: (percent: number) => void): Promise<UnlistenFn> =>
    listen<number>('update-progress', (event) => callback(event.payload)),
  minimizeWindow: () => getCurrentWindow().minimize(),
  closeWindow: () => getCurrentWindow().close(),
  openMain: () => invoke<void>('open_main'),
  // Ends Riplet completely. Closing the main window only hides it.
  quit: () => invoke<void>('quit'),
  // Not every desktop offers every shortcut, and some offer none.
  getShortcuts: () => invoke<{ choices: string[]; works: boolean }>('get_shortcuts'),
  // The language of the app, already decided if the setting follows Windows.
  getAppLanguage: () => invoke<string>('get_app_language'),
  pauseDictation: () => invoke<void>('pause_dictation'),
  finishReview: (id: string, accept: boolean) => invoke<void>('finish_review', { id, accept }),
  importAudio: (path?: string) => invoke<void>('import_audio', { path: path ?? null }),
  retranscribe: (id: number, language: string) => invoke<void>('retranscribe', { id, language }),
  onAudioDrop: (callback: (paths: string[]) => void) =>
    getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === 'drop') callback(payload.paths);
    }),
  // Only the window that was written in may get the words, and a plain `listen` hears all of them.
  onScratchpadInsert: (callback: (text: string) => void) =>
    getCurrentWebviewWindow().listen<string>('scratchpad-insert', ({ payload }) => callback(payload)),
  onHistoryChange: (callback: () => void) => listen('history-changed', callback),
  onSettingsChange: (callback: () => void) => listen('settings-changed', callback),
  onDictionaryChange: (callback: () => void) => listen('dictionary-changed', callback),
  listSnippets: () => invoke<DictionaryEntry[]>('list_snippets'),
  upsertSnippet: (phrase: string, replacement: string) => invoke<void>('upsert_snippet', { phrase, replacement }),
  deleteSnippet: (id: number) => invoke<void>('delete_snippet', { id }),
  getSnapshot: () => invoke<Snapshot>('get_snapshot'),
  toggleDictation: () => invoke<void>('toggle_dictation'),
  toggleDictationHere: () => invoke<void>('toggle_dictation_here'),
  translateDictationHere: () => invoke<void>('translate_dictation_here'),
  setOverlayArea: (width: number, height: number) => invoke<void>('set_overlay_area', { width, height }),
  dismissOverlay: () => invoke<void>('dismiss_overlay'),
  dragOverlay: () => invoke<Dock>('drag_overlay'),
  settleOverlay: () => invoke<void>('settle_overlay'),
  // macOS does not tell a web view in the background where the pointer is, so Rust does.
  onOverlayPointer: (callback: (place: [x: number, y: number] | null) => void) => listen<[number, number] | null>('overlay-pointer', ({ payload }) => callback(payload)),
  getPermissions: () => invoke<Permissions>('get_permissions'),
  askPermission: (permission: keyof Permissions) => invoke<void>('ask_permission', { permission }),
  onOverlayNear: (callback: (dock: Dock) => void) => listen<Dock>('overlay-near', ({ payload }) => callback(payload)),
  cancelDictation: () => invoke<void>('cancel_dictation'),
  copyText: (text: string) => invoke<void>('copy_text', { text }),
  homeHistory: () => invoke<HomeHistory>('home_history'),
  listHistory: (query: string, offset: number, limit: number) =>
    invoke<HistoryEntry[]>('list_history', { query, offset, limit }),
  deleteHistory: (id: number) => invoke<void>('delete_history', { id }),
  editHistory: (id: number, text: string) => invoke<void>('edit_history', { id, text }),
  getHistoryAudio: (id: number) => invoke<ArrayBuffer | number[]>('get_history_audio', { id }),
  reprocessHistory: (id: number) => invoke<void>('reprocess_history', { id }),
  listRecoverable: () => invoke<RecoverableRecording[]>('list_recoverable_recordings'),
  retryRecording: (name: string) => invoke<void>('retry_recording', { name }),
  discardRecording: (name: string) => invoke<void>('discard_recording', { name }),
  listNotes: (query: string) => invoke<Note[]>('list_notes', { query }),
  getNote: (id: number) => invoke<string>('get_note', { id }),
  saveNote: (id: number | null, content: string) => invoke<number>('save_note', { id, content }),
  pinNote: (id: number, pinned: boolean) => invoke<void>('pin_note', { id, pinned }),
  deleteNote: (id: number) => invoke<void>('delete_note', { id }),
  // False if the note is open in another window. With `focus` that window comes to the front.
  claimNote: (id: number | null, focus = false) => invoke<boolean>('claim_note', { id, focus }),
  windowNote: () => invoke<number | null>('window_note'),
  openNoteWindow: (note: number | null) => invoke<void>('open_note_window', { note }),
  onNotesChange: (callback: (change: { by: string; deleted: number | null }) => void) =>
    listen<{ by: string; deleted: number | null }>('notes-changed', ({ payload }) => callback(payload)),
  // Without a language the text is improved, not translated.
  rewriteText: (text: string, language: string | null) => invoke<string>('rewrite_text', { text, language }),
  cancelRewrite: () => invoke<void>('cancel_rewrite'),
  openScratchpad: () => invoke<void>('open_scratchpad'),
  listDictionary: () => invoke<DictionaryEntry[]>('list_dictionary'),
  upsertDictionary: (phrase: string, replacement: string) =>
    invoke<void>('upsert_dictionary', { phrase, replacement }),
  deleteDictionary: (id: number) => invoke<void>('delete_dictionary', { id }),
  getSettings: () => invoke<Settings>('get_settings'),
  saveSettings: (settings: Settings) => invoke<void>('save_settings', { settings }),
  listMicrophones: () => invoke<string[]>('list_microphones'),
  testMicrophone: (microphone: string | null) => invoke<{ peak: number; audio_detected: boolean }>('test_microphone', { microphone }),
  // Checks address and key, and returns the address as it has to be saved.
  connectServer: (url: string, key: string | null) => invoke<{ url: string; models: string[] }>('connect_server', { url, key }),
  hasServerKey: (url: string) => invoke<boolean>('has_server_key', { url }),
  forgetServerKey: (url: string) => invoke<void>('forget_server_key', { url }),
  getModelStatus: () => invoke<ModelStatus>('get_model_status'),
  getRuntimeStatus: () => invoke<RuntimeStatus>('get_runtime_status'),
  installRuntimes: (cpuOnly: boolean, pair: boolean) => invoke<[string, string] | null>('install_local_runtimes', { cpuOnly, pair }),
  listModels: () => invoke<ModelOption[]>('list_models'),
  // For prompts the model becomes the one for prompts, and the text cleanup keeps its own.
  downloadModel: (kind: ModelKind, model?: string, forPrompts = false) => invoke<string>('download_model', { kind, model: model ?? null, forPrompts }),
  cancelModelDownload: () => invoke<void>('cancel_model_download'),
  onModelDownloadProgress: (callback: (progress: ModelDownloadProgress) => void): Promise<UnlistenFn> =>
    listen<ModelDownloadProgress>('model-download-progress', (event) => callback(event.payload)),
  onDictationState: (callback: (snapshot: Snapshot) => void): Promise<UnlistenFn> =>
    listen<Snapshot>('dictation-state', (event) => callback(event.payload)),
  onMicrophoneLevel: (callback: (level: number) => void): Promise<UnlistenFn> =>
    listen<number>('microphone-level', (event) => callback(event.payload)),
};
