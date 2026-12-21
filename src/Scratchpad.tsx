import { getCurrentWindow } from '@tauri-apps/api/window';
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { detectCorrection, type Correction } from './corrections';
import { useDictation, useTheme } from './hooks';
import { api, desktopAvailable, errorMessage } from './ipc';
import { phaseDetails } from './phase';
import { Titlebar } from './Titlebar';
import { Button, IconButton, Reveal, Wave } from './ui/base';
import { Icon } from './ui/Icon';
import { useLayers } from './ui/layers';
import './scratchpad.css';

const limit = 1_000_000;
const photo = '/cards/card-stones.jpg';

// Two dictations in a row need a space between them, except in scripts that have none.
const spaced = '(?![\\p{sc=Han}\\p{sc=Hira}\\p{sc=Kana}\\p{sc=Thai}])[\\p{L}\\p{N}]';
const wordStart = new RegExp(`^["“„(]*${spaced}`, 'u');
const wordEnd = new RegExp(`${spaced}["”“)]*[.,!?;:…]*["”“)]*$`, 'u');
function fit(value: string, before: string, after: string) {
  const left = wordEnd.test(before.slice(-8)) && wordStart.test(value) ? ' ' : '';
  const right = wordEnd.test(value) && wordStart.test(after.slice(0, 8)) ? ' ' : '';
  return left + value + right;
}

export function Scratchpad() {
  useTheme();
  const { toast } = useLayers();
  const dictation = useDictation();
  const { snapshot, busy } = dictation;
  const { mode, label } = phaseDetails(snapshot);
  const recording = mode === 'recording';
  const working = mode === 'processing';
  const [text, setText] = useState<string | null>(null);
  const [pinned, setPinned] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const [suggestion, setSuggestion] = useState<Correction | null>(null);
  const [adding, setAdding] = useState(false);
  // Only a dictation that began in this window shows its words and problems here.
  const [own, setOwn] = useState(false);
  const [dismissed, setDismissed] = useState<string | null>(null);
  const [range, setRange] = useState<[number, number]>([0, 0]);
  const [landed, setLanded] = useState<[number, number] | null>(null);
  const [cleared, setCleared] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const notes = useRef<HTMLTextAreaElement>(null);
  const waiting = useRef<string | null>(null);
  const timer = useRef(0);
  const writes = useRef(Promise.resolve());
  const learn = useRef(false);
  const before = useRef<string | null>(null);
  const edits = useRef(0);
  const caret = useRef<HTMLElement>(null);
  const wasActive = useRef<boolean | null>(null);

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
    setCleared(null);
  }, [flush]);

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
      const { selectionStart: start, selectionEnd: end } = field;
      const fitted = fit(value, field.value.slice(0, start), field.value.slice(end));
      if (field.disabled || field.value.length - (end - start) + fitted.length > limit) {
        setError('Could not insert the text. Find the dictation in History.');
        return;
      }
      resetCorrection();
      field.setRangeText(fitted, start, end, 'end');
      field.focus();
      setLanded([start, start + fitted.length]);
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

  const active = recording || working;
  useEffect(() => {
    if (!snapshot) return;
    if (active && wasActive.current === false) {
      const field = notes.current;
      setOwn(document.hasFocus());
      setError(null);
      setDismissed(null);
      setLanded(null);
      setCleared(null);
      if (field) setRange([field.selectionStart, field.selectionEnd]);
    }
    wasActive.current = active;
  }, [snapshot, active]);

  // The new words get sharp, then the plain text field takes over again.
  useEffect(() => {
    if (!landed) return;
    const done = window.setTimeout(() => setLanded(null), 520);
    return () => window.clearTimeout(done);
  }, [landed]);
  useEffect(() => {
    if (!copied) return;
    const done = window.setTimeout(() => setCopied(false), 1600);
    return () => window.clearTimeout(done);
  }, [copied]);
  useEffect(() => {
    if (cleared === null) return;
    const done = window.setTimeout(() => setCleared(null), 8000);
    return () => window.clearTimeout(done);
  }, [cleared]);

  async function start() {
    setError(null);
    setDismissed(null);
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

  async function copy() {
    try { await api.copyText(text ?? ''); setCopied(true); }
    catch (cause) { setError(`Could not copy: ${errorMessage(cause)}`); }
  }

  function clear() {
    const old = text;
    resetCorrection();
    update('');
    setCleared(old);
    notes.current?.focus();
  }

  function undo() {
    if (cleared !== null) update(cleared);
    notes.current?.focus();
  }

  const content = text ?? '';
  const live = own && active && !landed;
  const words = snapshot?.raw_transcript ?? '';
  const [from, to] = landed ?? range;
  const spoken = landed ? content.slice(from, to) : live ? fit(words, content.slice(0, from), content.slice(to)) : '';
  const empty = !content && !live;
  const controls = own && recording;
  const sides = controls || (!active && !!content);
  useLayoutEffect(() => { caret.current?.scrollIntoView({ block: 'nearest' }); }, [spoken, live]);

  const problem = saveError || error || dictation.error || (own && snapshot?.error) || null;
  const note = problem && problem !== dismissed ? <>
    <span role="alert">{problem}</span>
    {saveError ? <Button onClick={flush}>Retry</Button> : <IconButton label="Dismiss" icon="close" onClick={() => setDismissed(problem)} />}
  </> : snapshot?.review ? <span>Finish the open dictation in Riplet first.</span>
  : cleared !== null ? <><span>Cleared</span><Button onClick={undo}>Undo</Button></>
  : suggestion ? <>
    <span className="pad-learn"><small>Save to Dictionary?</small><span>{suggestion.phrase}</span> <Icon name="arrow" size={14} /> <strong>{suggestion.replacement}</strong></span>
    <Button disabled={adding} onClick={() => void addCorrection()}>Save</Button>
    <IconButton label="Dismiss" icon="close" disabled={adding} onClick={resetCorrection} />
  </> : null;

  return <div className={`pad ${empty ? 'blank' : ''} ${live || landed ? 'live' : ''}`} data-theme={empty ? 'dark' : undefined}>
    <div className="pad-photo" aria-hidden="true"><img src={photo} alt="" /><img className="blurred" src={photo} alt="" /></div>
    <Titlebar notes><IconButton icon={pinned ? 'pinned' : 'pin'} label={pinned ? 'Let go' : 'Keep on top'} aria-pressed={pinned} onClick={() => void pin()} /></Titlebar>
    <main className="pad-page">
      <div className="pad-sheet">
        <textarea ref={notes} aria-label="Notes" aria-placeholder="Write or speak" value={content} disabled={text === null} maxLength={limit}
          onChange={(event) => edit(event.target.value)}
          onSelect={(event) => { if (active) setRange([event.currentTarget.selectionStart, event.currentTarget.selectionEnd]); }} />
        {/* A text field cannot style single words, so the same text is drawn on top while new words arrive. */}
        {(live || landed) && <div className="pad-ink" aria-hidden="true">{content.slice(0, from)}{landed
          ? <span className="pad-landed">{spoken}</span>
          : <span className={`pad-live ${working ? 'working' : ''}`}>{spoken.split(/(?<=\s)(?=\S)/).map((word, index) => <span key={index}>{word}</span>)}</span>}<i ref={caret} className={landed ? '' : 'pad-caret'} />{content.slice(to)}{'\u200b'}</div>}
      </div>
    </main>
    <p className="pad-hint" aria-hidden="true">Write or speak</p>
    <footer className="pad-foot">
      <Reveal open={!!note}><div className="pad-note">{note}</div></Reveal>
      <div className={`pad-dock ${sides ? '' : 'alone'}`}>
        <IconButton className={`side ${sides ? 'on' : ''}`} inert={!sides} disabled={controls && busy}
          icon={controls ? snapshot?.paused ? 'play' : 'pause' : copied ? 'check' : 'copy'} label={controls ? snapshot?.paused ? 'Resume' : 'Pause' : copied ? 'Copied' : 'Copy all'}
          onClick={() => void (controls ? dictation.pause() : copy())} />
        <button type="button" className={`button main pad-mic ${recording ? 'recording' : working ? 'working' : empty ? 'first' : ''}`}
          aria-label={recording ? 'Stop dictation' : working ? label : 'Start dictation'}
          disabled={!desktopAvailable || text === null || starting || busy || working || mode === 'waiting' || !!snapshot?.review}
          onClick={() => void (recording ? dictation.toggle() : start())}>
          {!working && <Icon name={recording ? 'stop' : 'mic'} size={18} />}
          {recording && !snapshot?.paused ? <Wave count={15} /> : recording || working || empty ? <span key={recording || working ? label : 'first'} className="pad-word">{recording || working ? label : 'Dictate'}</span> : null}
        </button>
        <IconButton className={`side ${sides ? 'on' : ''}`} inert={!sides} disabled={controls && busy}
          icon={controls ? 'close' : 'trash'} label={controls ? 'Cancel dictation' : 'Clear'}
          onClick={() => void (controls ? dictation.cancel() : clear())} />
      </div>
      <span className="pad-status" role="status">{active ? label : ''}</span>
    </footer>
  </div>;
}
