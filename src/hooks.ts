import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { onPhone, tintBars } from './platform';
import { t, translate, type Text, type Values } from './i18n';
import {
  api, desktopAvailable, errorMessage, isCancelled, rawMessage,
  type Dock, type ModelDownloadProgress, type ModelKind, type Permission, type RuntimeStatus, type Settings, type Snapshot,
} from './ipc';

// Only the visible meters need the frequent audio events.
export function useSoundLevels(recording: boolean, count: number) {
  const [levels, setLevels] = useState<number[]>(() => Array(count).fill(0));
  useEffect(() => {
    if (!recording || !desktopAvailable) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    api.onMicrophoneLevel((level) => {
      if (!active || document.hidden) return;
      setLevels((old) => [...old.slice(1), level]);
    }).then((stop) => {
      if (active) unlisten = stop;
      else stop();
    }).catch(() => { /* Dictation still works without the meter. */ });
    return () => {
      active = false;
      unlisten?.();
      setLevels(Array(count).fill(0));
    };
  }, [recording, count]);
  return levels;
}

// Home and History share the same local text engine, even when switching pages.
let cleaningId: number | null = null;
const cleanupListeners = new Set<() => void>();
function subscribeCleanup(listener: () => void) {
  cleanupListeners.add(listener);
  return () => { cleanupListeners.delete(listener); };
}
export function useHistoryCleanup() {
  const working = useSyncExternalStore(subscribeCleanup, () => cleaningId);
  async function clean(id: number) {
    if (cleaningId !== null) return false;
    cleaningId = id;
    cleanupListeners.forEach((notify) => notify());
    try { await api.reprocessHistory(id); return true; }
    finally {
      cleaningId = null;
      cleanupListeners.forEach((notify) => notify());
    }
  }
  return { working, clean };
}

export function useHistoryVersion() {
  const [version, setVersion] = useState(0);
  useEffect(() => {
    if (!desktopAvailable) return;
    let active = true;
    const subscription = api.onHistoryChange(() => {
      if (active) setVersion((previous) => previous + 1);
    }).catch(() => undefined);
    return () => {
      active = false;
      void subscription.then((stop) => stop?.());
    };
  }, []);
  return version;
}

// The person gives a permission in System Settings, not here, so look until it is there.
export function useTypingAccess(watch: boolean) {
  const [access, setAccess] = useState<Permission | null>(null);
  useEffect(() => {
    if (!desktopAvailable) { setAccess('granted'); return; }
    if (!watch) return;
    let active = true;
    let timer = 0;
    const look = () => {
      api.getPermissions().then(({ typing }) => {
        if (!active) return;
        setAccess(typing);
        if (typing !== 'granted') timer = window.setTimeout(look, 1000);
      }).catch(() => { /* Riplet says so when it cannot type. */ });
    };
    look();
    window.addEventListener('focus', look);
    return () => { active = false; window.clearTimeout(timer); window.removeEventListener('focus', look); };
  }, [watch]);
  return access;
}

export function useTypingAllowed(watch: boolean) {
  const access = useTypingAccess(watch);
  return access && access === 'granted';
}

// Keep the bar in sync without starting the main window's model checks.
export function useOverlaySettings() {
  const [settings, setSettings] = useState<Settings | null>(null);
  useEffect(() => {
    if (!desktopAvailable) return;
    let version = 0;
    let active = true;
    const load = async () => {
      const request = ++version;
      const next = await api.getSettings().catch(() => null);
      if (active && request === version) setSettings(next);
    };
    const subscription = api.onSettingsChange(load).catch(() => undefined);
    void subscription.then(() => { if (active) void load(); });
    const wake = () => { if (!document.hidden) void load(); };
    document.addEventListener('visibilitychange', wake);
    return () => {
      active = false;
      document.removeEventListener('visibilitychange', wake);
      void subscription.then((stop) => stop?.());
    };
  }, []);
  return {
    preview: settings?.overlay_preview ?? false,
    compact: settings?.compact_overlay ?? false,
    shortcutOnly: settings?.overlay_shortcut_only ?? false,
    dock: settings?.overlay_shortcut_only ? 'bottom' as const : settings?.overlay_dock ?? 'bottom',
    // The bar must be drawn at its new place before the saved settings come back.
    setDock: (dock: Dock) => setSettings((old) => old && { ...old, overlay_dock: dock }),
  };
}

export function useDictation() {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!desktopAvailable) return;
    let mounted = true;
    let unlisten: (() => void) | undefined;
    api.onDictationState((next) => {
      if (mounted) {
        setSnapshot(next);
        setError(null);
      }
    }).then((stop) => {
      if (mounted) {
        unlisten = stop;
        api.getSnapshot().then((initial) => {
          if (mounted) setSnapshot((current) => current ?? initial);
        }).catch((cause: unknown) => {
          if (mounted) setError(t('Could not load dictation state: {reason}', { reason: errorMessage(cause) }));
        });
      } else {
        stop();
      }
    }).catch((cause: unknown) => {
      if (mounted) setError(t('Could not listen for dictation updates: {reason}', { reason: errorMessage(cause) }));
    });
    return () => {
      mounted = false;
      unlisten?.();
    };
  }, []);

  async function run(action: () => Promise<void>, label: string) {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (cause) {
      setError(`${label}: ${errorMessage(cause)}`);
    } finally {
      setBusy(false);
    }
  }

  return {
    snapshot,
    error,
    busy,
    toggle: () => run(api.toggleDictation, t('Could not change dictation')),
    pause: () => run(api.pauseDictation, t('Could not pause dictation')),
    cancel: () => run(api.cancelDictation, t('Could not cancel dictation')),
  };
}

export type Dictation = ReturnType<typeof useDictation>;

type DownloadTask = ModelKind | 'engines' | 'pair';
const modelNames: Record<ModelKind, Text> = { speech: 'Speech model', text: 'Text model', whisper: 'Extra speech model' };

export function useModelDownloads() {
  const [active, setActive] = useState<DownloadTask | null>(null);
  const [progress, setProgress] = useState<ModelDownloadProgress | null>(null);
  const [listening, setListening] = useState(false);
  const [canceling, setCanceling] = useState(false);
  // In English, as Rust sent it, because some errors get their own help.
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [completedVersion, setCompletedVersion] = useState(0);
  const [activeModel, setActiveModel] = useState<string | null>(null);
  const activeRef = useRef<DownloadTask | null>(null);
  const localRequest = useRef(false);
  const speechDone = useRef(false);

  useEffect(() => {
    if (!desktopAvailable) return;
    let mounted = true;
    let unlisten: (() => void) | undefined;
    api.onModelDownloadProgress((next) => {
      if (!mounted || !(next.kind in modelNames)) return;
      // The setup began in a window that is closed by now.
      if (next.pair && !activeRef.current) {
        activeRef.current = 'pair';
        speechDone.current = false;
        setActive('pair');
      }
      // The end of the setup. The window that began it hears it from its own request.
      if (activeRef.current === 'pair' && !next.pair) {
        if (localRequest.current) return;
        activeRef.current = next.kind;
      }
      if (activeRef.current === 'pair') {
        // The speech model is there and already works, so everything looks again.
        if (next.kind === 'text' && !speechDone.current) {
          speechDone.current = true;
          setCompletedVersion((version) => version + 1);
        }
        setProgress(next);
        return;
      }
      if (activeRef.current && activeRef.current !== next.kind) return;
      if (!activeRef.current) { setError(null); setMessage(null); }
      activeRef.current = next.kind;
      setActive(next.kind);
      setProgress(next);
      const stage = next.stage.toLowerCase();
      if (!localRequest.current && /^(complete|completed|done|cancel|cancelled|canceled|error|failed)$/.test(stage)) {
        activeRef.current = null;
        setActive(null);
        setProgress(null);
        setCanceling(false);
        if (stage === 'complete' || stage === 'completed' || stage === 'done') {
          setMessage(t('{name} downloaded.', { name: t(modelNames[next.kind]) }));
          setCompletedVersion((version) => version + 1);
        } else if (stage === 'error' || stage === 'failed') {
          setError(t('Download failed. Check your connection and free disk space.'));
        } else {
          setMessage(t('Model download stopped.'));
        }
      }
    }).then((stop) => {
      if (mounted) { unlisten = stop; setListening(true); }
      else stop();
    }).catch((cause: unknown) => {
      if (mounted) setError(t('Could not listen for model download updates: {reason}. Restart Riplet and try again.', { reason: errorMessage(cause) }));
    });
    return () => { mounted = false; unlisten?.(); };
  }, []);

  async function run(task: DownloadTask, request: () => Promise<void>, model?: string) {
    if (activeRef.current || (!listening && task !== 'engines')) return;
    activeRef.current = task;
    localRequest.current = true;
    speechDone.current = false;
    setActive(task);
    setActiveModel(model ?? null);
    setProgress(null);
    setError(null);
    setMessage(null);
    try {
      await request();
    } catch (cause) {
      if (isCancelled(cause)) setMessage(t('Setup stopped.'));
      else setError(rawMessage(cause));
    } finally {
      localRequest.current = false;
      activeRef.current = null;
      setActive(null);
      setActiveModel(null);
      setProgress(null);
      setCanceling(false);
      // A stopped setup may still have installed the engines or the first file.
      setCompletedVersion((version) => version + 1);
    }
  }

  function download(kind: ModelKind, model?: string, forPrompts = false) {
    return run(kind, async () => {
      await api.downloadModel(kind, model, forPrompts);
      setMessage(t('{name} downloaded.', { name: t(modelNames[kind]) }));
    }, model);
  }

  function install(cpuOnly: boolean, savePair?: SettingsStore['save']) {
    return run(savePair ? 'pair' : 'engines', async () => {
      const paths = await api.installRuntimes(cpuOnly, !!savePair);
      if (savePair) {
        if (!paths) throw new Error('Setup did not return both models.');
        await savePair('speech_model_path', paths[0], { text_model_path: paths[1] });
      }
    });
  }

  async function cancel() {
    if (!activeRef.current || canceling) return;
    setCanceling(true);
    setError(null);
    try {
      await api.cancelModelDownload();
      if (activeRef.current) setMessage(null);
    } catch (cause) {
      setError(t('Could not cancel model download: {reason}. Try again or wait for the download to finish.', { reason: errorMessage(cause) }));
      setCanceling(false);
    }
  }

  return { active, activeModel, progress, listening, canceling, error: error && translate(error), cause: error, message, completedVersion, download, install, cancel };
}

export type ModelDownloads = ReturnType<typeof useModelDownloads>;

// Plays one history recording at a time; clicking the playing entry again stops it.
export function usePlayback(setError: (message: string | null) => void) {
  const [playing, setPlaying] = useState<number | null>(null);
  const [loading, setLoading] = useState<number | null>(null);
  const current = useRef<{ audio: HTMLAudioElement; url: string } | null>(null);

  function stop() {
    if (current.current) {
      current.current.audio.pause();
      URL.revokeObjectURL(current.current.url);
      current.current = null;
    }
    setPlaying(null);
  }
  useEffect(() => stop, []);

  async function toggle(id: number) {
    const wasPlaying = playing === id;
    stop();
    if (wasPlaying) return;
    setLoading(id);
    setError(null);
    try {
      const bytes = await api.getHistoryAudio(id);
      const url = URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: 'audio/wav' }));
      const audio = new Audio(url);
      current.current = { audio, url };
      audio.onended = () => { if (current.current?.audio === audio) stop(); };
      await audio.play();
      setPlaying(id);
    } catch (cause) {
      stop();
      setError(t('Could not play recording: {reason}', { reason: errorMessage(cause) }));
    } finally { setLoading(null); }
  }
  return { playing, loading, toggle };
}

// Settings are saved one at a time, straight away, on top of what is stored now.
// So a model download that finishes in between is never overwritten.
export function useSettings(version: number) {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [engines, setEngines] = useState<RuntimeStatus | null>(null);
  const [ready, setReady] = useState<{ speech: boolean; text: boolean } | null>(null);
  // Tells apart a fresh check from the state before the last download.
  const [checkedVersion, setCheckedVersion] = useState(-1);
  const [error, setError] = useState<string | null>(null);
  const queue = useRef<Promise<void>>(Promise.resolve());

  const reload = useCallback(async () => {
    const [next, status] = await Promise.all([api.getSettings(), api.getModelStatus()]);
    setSettings(next);
    setReady(status);
  }, []);
  useEffect(() => {
    if (!desktopAvailable) return;
    reload().catch((cause: unknown) => setError(t('Could not load settings: {reason}', { reason: errorMessage(cause) })))
      .finally(() => setCheckedVersion(version));
  }, [reload, version]);

  const speechEngine = settings?.asr_binary;
  const textEngine = settings?.llama_binary;
  useEffect(() => {
    if (!desktopAvailable || speechEngine === undefined || textEngine === undefined) return;
    let current = true;
    setEngines(null);
    api.getRuntimeStatus().then((status) => {
      if (current) setEngines(status);
    }).catch((cause: unknown) => {
      if (current) setError(t('Could not check the engines: {reason}', { reason: errorMessage(cause) }));
    });
    return () => { current = false; };
  }, [speechEngine, textEngine, version]);

  function save<K extends keyof Settings>(key: K, value: Settings[K], related?: Partial<Settings>) {
    setError(null);
    setSettings((previous) => previous && { ...previous, ...related, [key]: value });
    queue.current = queue.current.then(async () => {
      try { await api.saveSettings({ ...await api.getSettings(), ...related, [key]: value }); }
      catch (cause) { setError(t('Could not save: {reason}', { reason: errorMessage(cause) })); }
      await reload().catch(() => { /* The save error above already says it. */ });
    });
    return queue.current;
  }
  return { settings, ready, engines, checkedVersion, error, save };
}

export type SettingsStore = ReturnType<typeof useSettings>;

export type Theme = 'system' | 'light' | 'dark';
const THEME_KEY = 'riplet.theme';

export function readTheme(): Theme {
  try {
    const saved = localStorage.getItem(THEME_KEY);
    if (saved === 'light' || saved === 'dark') return saved;
  } catch { /* Storage may be unavailable. */ }
  return 'system';
}

export function applyTheme(theme = readTheme()) {
  const dark = theme === 'dark' || (theme === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  tintBars();
}

// Follows Windows and the choice made in another Riplet window.
export function useTheme() {
  const [theme, setTheme] = useState(readTheme);
  useEffect(() => {
    const system = matchMedia('(prefers-color-scheme: dark)');
    const update = () => { setTheme(readTheme()); applyTheme(); };
    system.addEventListener('change', update);
    window.addEventListener('storage', update);
    return () => { system.removeEventListener('change', update); window.removeEventListener('storage', update); };
  }, []);
  return [theme, (next: Theme) => {
    try { localStorage.setItem(THEME_KEY, next); } catch { /* Storage may be unavailable. */ }
    setTheme(next);
    applyTheme(next);
  }] as const;
}

const CARDS_KEY = 'riplet.showCards';

function readShowCards(): boolean {
  try {
    return localStorage.getItem(CARDS_KEY) !== 'false';
  } catch {
    return true;
  }
}

export function useShowCards() {
  const [show, setShow] = useState(readShowCards);
  useEffect(() => {
    const update = () => setShow(readShowCards());
    window.addEventListener('storage', update);
    return () => window.removeEventListener('storage', update);
  }, []);
  return [show, (next: boolean) => {
    try { localStorage.setItem(CARDS_KEY, String(next)); } catch { /* Storage may be unavailable. */ }
    setShow(next);
  }] as const;
}

const WELCOMED_KEY = 'riplet.welcomed';

function readWelcomed(): boolean {
  try { return localStorage.getItem(WELCOMED_KEY) === 'true'; } catch { return false; }
}

// The introduction opens by itself only on a PC without a speech model. `null` means not decided yet.
export function useWelcome(store: SettingsStore) {
  const [start, setStart] = useState(0);
  const [open, setOpen] = useState<boolean | null>(() => !desktopAvailable || readWelcomed() ? false : null);
  const finish = useCallback(() => {
    try { localStorage.setItem(WELCOMED_KEY, 'true'); } catch { /* Storage may be unavailable. */ }
    setOpen(false);
  }, []);
  const { ready, checkedVersion } = store;
  useEffect(() => {
    if (open !== null || checkedVersion < 0) return;
    if (!ready) setOpen(false);
    // On a phone it also turns on the keyboard, so there it comes back until its end.
    else if (ready.speech && !onPhone) finish();
    else setOpen(true);
  }, [open, ready, checkedVersion, finish]);
  return { open, start, show: (step: number) => { setStart(step); setOpen(true); }, finish };
}

export function useMicrophone(microphone: string | null) {
  const [microphones, setMicrophones] = useState<string[]>([]);
  const [testing, setTesting] = useState(false);
  const [heard, setHeard] = useState<boolean | null>(null);
  const [result, setResult] = useState('');
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (!desktopAvailable) return;
    api.listMicrophones().then(setMicrophones).catch((cause: unknown) => setError(t('Could not find microphones: {reason}', { reason: errorMessage(cause) })));
  }, []);
  function reset() { setHeard(null); setResult(''); }
  async function test() {
    if (!desktopAvailable || testing) return;
    setTesting(true);
    setHeard(null);
    setResult(t('Speak for three seconds. Nothing is saved.'));
    try {
      const { peak, audio_detected } = await api.testMicrophone(microphone);
      setHeard(audio_detected);
      setResult(audio_detected ? t('It hears you. Loudest: {percent}%', { percent: Math.round(peak * 100) }) : t('Nothing heard. Is the microphone muted?'));
    } catch (cause) { setHeard(false); setResult(errorMessage(cause)); }
    finally { setTesting(false); }
  }
  const names = microphone && !microphones.includes(microphone) ? [microphone, ...microphones] : microphones;
  const options = [{ value: '', label: t('System default') }, ...names.map((name) => ({ value: name, label: name }))];
  return { options, testing, heard, result, error, test, reset };
}

export function useAppUpdate() {
  const [update, setUpdate] = useState<Awaited<ReturnType<typeof api.checkForUpdates>>>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<[Text, Values?]>(['Check GitHub for a new version.']);

  const found = (version: string): [Text, Values] => [onPhone ? 'Version {version} is ready. Riplet closes briefly to install it.' : 'Version {version} is ready. Riplet will restart.', { version }];
  useEffect(() => {
    if (!desktopAvailable || !onPhone) return;
    const subscription = api.onUpdateProgress((percent) => setMessage(percent < 100 ? ['Downloading the update… {percent}%', { percent }] : ['Installing the update…']));
    void subscription.catch(() => { /* The update works without its progress. */ });
    return () => { void subscription.then((stop) => stop()).catch(() => {}); };
  }, []);

  async function run() {
    if (busy || !desktopAvailable) return;
    setBusy(true);
    try {
      if (update) {
        setMessage(['Downloading and verifying the update…']);
        await api.installUpdate(update);
      } else {
        setMessage(['Checking for updates…']);
        const next = await api.checkForUpdates();
        setUpdate(next);
        setMessage(next ? found(next.version) : ['Riplet is up to date.']);
      }
    } catch (cause) {
      if (update && isCancelled(cause)) setMessage(found(update.version));
      else setMessage([update ? 'Could not install the update. Try again.' : 'Could not check for updates. Check your connection and try again.']);
    } finally {
      setBusy(false);
    }
  }

  return { message: t(...message), busy, run, available: !!update };
}
