import { getCurrentWindow } from '@tauri-apps/api/window';
import { useCallback, useEffect, useRef, useState } from 'react';
import { detectCorrection, type Correction } from './corrections';
import { useDictation, useTheme } from './hooks';
import { api, desktopAvailable, errorMessage } from './ipc';
import { phaseDetails } from './phase';
import { Titlebar } from './Titlebar';
import { Button, IconButton, Notice, Wave } from './ui/base';
import { useLayers } from './ui/layers';
import './scratchpad.css';

const limit = 1_000_000;

export function Scratchpad() {
  useTheme();
  const { toast } = useLayers();
  const dictation = useDictation();
  const { snapshot, busy } = dictation;
  const { mode, label } = phaseDetails(snapshot);
  const recording = mode === 'recording';
  const [text, setText] = useState<string | null>(null);
  const [pinned, setPinned] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const [suggestion, setSuggestion] = useState<Correction | null>(null);
  const [adding, setAdding] = useState(false);
  const notes = useRef<HTMLTextAreaElement>(null);
  const waiting = useRef<string | null>(null);
  const timer = useRef(0);
  const writes = useRef(Promise.resolve());
  const learn = useRef(false);
  const before = useRef<string | null>(null);
  const edits = useRef(0);

  const flush = useCallback(() => {
    window.clearTimeout(timer.current);
    const content = waiting.current;
    if (content === null) return;
    waiting.current = null;
    writes.current = writes.current.then(() => api.saveScratchpad(content)).then(() => {
      setSaveError(null);
    }).catch((cause: unknown) => {
      if (notes.current?.value === content) waiting.current ??= content;
      setSaveError(`Could not save: ${errorMessage(cause)}`);
    });
  }, []);

  const update = useCallback((value: string) => {
    setText(value);
    waiting.current = value;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(flush, 400);
  }, []);

  const resetCorrection = useCallback(() => {
    window.clearTimeout(edits.current);
    before.current = null;
    setSuggestion(null);
  }, []);

  useEffect(() => {
    if (!desktopAvailable) return;
    let active = true;
    let revision = 0;
    const failed = (cause: unknown) => { if (active) setError(errorMessage(cause)); };
    api.getScratchpad().then((content) => {
      if (active) setText(content);
    }).catch(failed);
    const refresh = async () => {
      const request = ++revision;
      learn.current = false;
      resetCorrection();
      try {
        const settings = await api.getSettings();
        if (active && request === revision) learn.current = settings.learn_corrections;
      } catch (cause) { failed(cause); }
    };
    void refresh();
    const settings = api.onSettingsChange(refresh).catch(failed);
    const insert = api.onScratchpadInsert((value) => {
      const field = notes.current;
      if (!active || !field) return;
      if (field.disabled || field.value.length - (field.selectionEnd - field.selectionStart) + value.length > limit) {
        setError('Could not insert the text. Find the dictation in History.');
        return;
      }
      resetCorrection();
      field.setRangeText(value, field.selectionStart, field.selectionEnd, 'end');
      field.focus();
      update(field.value);
      flush();
    }).catch(failed);
    window.addEventListener('blur', flush);
    return () => {
      active = false;
      window.removeEventListener('blur', flush);
      window.clearTimeout(edits.current);
      void settings.then((stop) => stop?.());
      void insert.then((stop) => stop?.());
      flush();
    };
  }, [flush, update, resetCorrection]);

  function edit(value: string) {
    if (learn.current && text !== null) {
      before.current ??= text;
      setSuggestion(null);
      window.clearTimeout(edits.current);
      edits.current = window.setTimeout(() => {
        if (learn.current && before.current !== null) setSuggestion(detectCorrection(before.current, value));
        before.current = null;
      }, 750);
    }
    update(value);
  }

  async function addCorrection() {
    if (!suggestion || !learn.current || adding) return;
    setAdding(true);
    try {
      const words = await api.listDictionary();
      if (!learn.current) return;
      if (words.some((item) => item.phrase.toLowerCase() === suggestion.phrase.toLowerCase())) {
        toast('Already saved. Edit this word in Dictionary.');
      } else {
        await api.upsertDictionary(suggestion.phrase, suggestion.replacement);
        toast('Added to Dictionary');
      }
      setSuggestion(null);
    } catch (cause) { setError(errorMessage(cause)); }
    finally { setAdding(false); }
  }

  async function start() {
    setError(null);
    setStarting(true);
    notes.current?.focus();
    try { await api.toggleDictationHere(); }
    catch (cause) { setError(errorMessage(cause)); }
    finally { setStarting(false); }
  }

  async function pin() {
    try { await getCurrentWindow().setAlwaysOnTop(!pinned); setPinned(!pinned); }
    catch (cause) { setError(`Could not pin: ${errorMessage(cause)}`); }
  }

  return <div className="frame">
    <Titlebar title="Scratchpad" notes><IconButton icon={pinned ? 'pinned' : 'pin'} label={pinned ? 'Let go' : 'Keep on top'} aria-pressed={pinned} onClick={() => void pin()} /></Titlebar>
    <main className="notes">
      <Notice danger message={saveError || error || dictation.error || snapshot?.error} action={saveError
        ? <Button onClick={flush}>Retry</Button>
        : error && <IconButton label="Dismiss" icon="close" onClick={() => setError(null)} />} />
      <textarea ref={notes} aria-label="Notes" placeholder="Write or dictate" value={text ?? ''} disabled={text === null} maxLength={limit} onChange={(event) => edit(event.target.value)} />
      {suggestion && <section className="tile learn-card fade" role="status">
        <div>Save to Dictionary? <span className="badge">Beta</span></div>
        <p>“{suggestion.phrase}” → <strong>“{suggestion.replacement}”</strong></p>
        <div className="actions">
          <Button disabled={adding} onClick={resetCorrection}>Dismiss</Button>
          <Button disabled={adding} onClick={() => void addCorrection()}>Add word</Button>
        </div>
      </section>}
      <div className="note-controls">
        <IconButton className="main" icon={recording ? 'stop' : 'mic'} label={recording ? 'Stop dictation' : 'Start dictation'}
          disabled={!desktopAvailable || text === null || starting || busy || mode === 'processing' || mode === 'waiting' || !!snapshot?.review}
          onClick={() => void (recording ? dictation.toggle() : start())} />
        <span role="status">{snapshot?.review ? 'Review in Riplet' : mode === 'processing' || recording ? label : 'Dictate'}</span>
        {recording && <>
          {!snapshot?.paused && <Wave count={5} />}
          <Button disabled={busy} onClick={() => void dictation.pause()}>{snapshot?.paused ? 'Resume' : 'Pause'}</Button>
          <IconButton icon="close" label="Cancel dictation" disabled={busy} onClick={() => void dictation.cancel()} />
        </>}
      </div>
    </main>
  </div>;
}
