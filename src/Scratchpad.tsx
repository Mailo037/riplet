import { getCurrentWindow } from '@tauri-apps/api/window';
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type MouseEvent } from 'react';
import { detectCorrection, type Correction } from './corrections';
import { useDictation, useTheme } from './hooks';
import { api, desktopAvailable, errorMessage, type Settings } from './ipc';
import { NotesPanel } from './NotesPanel';
import { phaseDetails } from './phase';
import { Titlebar } from './Titlebar';
import { Button, IconButton, loudness, Reveal } from './ui/base';
import { Icon } from './ui/Icon';
import { useNotes } from './useNotes';
import './scratchpad.css';

const limit = 1_000_000;
const rewriteLimit = 4000;

// Two dictations in a row need a space between them, except in scripts that have none.
const spaced = '(?![\\p{sc=Han}\\p{sc=Hira}\\p{sc=Kana}\\p{sc=Thai}])[\\p{L}\\p{N}]';
const wordStart = new RegExp(`^["“„(]*${spaced}`, 'u');
const wordEnd = new RegExp(`${spaced}["”“)]*[.,!?;:…]*["”“)]*$`, 'u');
function fit(value: string, before: string, after: string) {
  const left = wordEnd.test(before.slice(-8)) && wordStart.test(value) ? ' ' : '';
  const right = wordEnd.test(value) && wordStart.test(after.slice(0, 8)) ? ' ' : '';
  return left + value + right;
}

type Range = [from: number, to: number];

// The voice starts in the middle and runs outwards. Drawn per frame outside React, without layout.
const BARS = 15;
const BAR_HEIGHT = 22;
function VoiceWave() {
  const wave = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const bars = Array.from(wave.current?.children ?? []) as HTMLElement[];
    const middle = (BARS - 1) / 2;
    const trail: number[] = Array(middle + 1).fill(0);
    let target = 0;
    let last = performance.now();
    let frame = 0;
    const draw = (now: number) => {
      const steps = Math.min(4, Math.max(0, now - last) / 16.7);
      last = now;
      trail[0] += (target - trail[0]) * (1 - (target > trail[0] ? .6 : .86) ** steps);
      for (let i = 1; i < trail.length; i++) trail[i] += (trail[i - 1] - trail[i]) * (1 - .55 ** steps);
      bars.forEach((bar, index) => {
        const distance = Math.abs(index - middle);
        const size = trail[distance] * (.72 + .28 * Math.cos(distance * 2.4)) * (1 - .45 * (distance / middle) ** 2);
        bar.style.clipPath = `inset(${(BAR_HEIGHT - 3) * (1 - size) / 2}px 0 round 1.5px)`;
      });
      frame = requestAnimationFrame(draw);
    };
    frame = requestAnimationFrame(draw);
    let active = true;
    const subscription = api.onMicrophoneLevel((level) => { if (active) target = loudness(level); }).catch(() => undefined);
    return () => { active = false; cancelAnimationFrame(frame); void subscription.then((stop) => stop?.()); };
  }, []);
  return <span ref={wave} className="pad-wave" aria-hidden="true">{Array.from({ length: BARS }, (_, index) => <i key={index} />)}</span>;
}

export function Scratchpad() {
  useTheme();
  const dictation = useDictation();
  const { snapshot, busy } = dictation;
  const { mode, label } = phaseDetails(snapshot);
  const recording = mode === 'recording';
  const working = mode === 'processing';
  const active = recording || working;
  const [error, setError] = useState<string | null>(null);
  const [dismissed, setDismissed] = useState<string | null>(null);
  const store = useNotes(setError);
  const { text, update, flush, saveError } = store;
  const [settings, setSettings] = useState<Settings | null>(null);
  const [panel, setPanel] = useState(false);
  const [pinned, setPinned] = useState(false);
  const [starting, setStarting] = useState(false);
  const [suggestion, setSuggestion] = useState<Correction | null>(null);
  const [adding, setAdding] = useState(false);
  // Only a dictation that began in this window shows its words and problems here.
  const [own, setOwn] = useState(false);
  const [range, setRange] = useState<Range>([0, 0]);
  const [landed, setLanded] = useState<Range | null>(null);
  const [rewrite, setRewrite] = useState<{ range: Range; label: string } | null>(null);
  const [message, setMessage] = useState<{ text: string; undo?: () => void } | null>(null);
  const [copied, setCopied] = useState(false);
  const notes = useRef<HTMLTextAreaElement>(null);
  const learn = useRef(false);
  const before = useRef<string | null>(null);
  const edits = useRef(0);
  const caret = useRef<HTMLElement>(null);
  const wasActive = useRef<boolean | null>(null);

  const resetCorrection = useCallback(() => {
    window.clearTimeout(edits.current);
    before.current = null;
    setSuggestion(null);
  }, []);

  // Puts text into the field and lets it come out of the blur.
  const place = useCallback((value: string, [from, to]: Range) => {
    const field = notes.current;
    if (!field || field.disabled || field.value.length - (to - from) + value.length > limit) return false;
    resetCorrection();
    field.setRangeText(value, from, to, 'end');
    field.focus();
    setMessage(null);
    setRange([from + value.length, from + value.length]);
    setLanded([from, from + value.length]);
    update(field.value);
    void flush();
    return true;
  }, [resetCorrection, update, flush]);

  useEffect(() => {
    if (!desktopAvailable) return;
    let mounted = true;
    let revision = 0;
    const failed = (cause: unknown) => { if (mounted) setError(errorMessage(cause)); };
    const refresh = async () => {
      const request = ++revision;
      learn.current = false;
      resetCorrection();
      try {
        const next = await api.getSettings();
        if (!mounted || request !== revision) return;
        learn.current = next.learn_corrections;
        setSettings(next);
      } catch (cause) { failed(cause); }
    };
    void refresh();
    const changes = api.onSettingsChange(refresh).catch(failed);
    const insert = api.onScratchpadInsert((value) => {
      const field = notes.current;
      if (!mounted || !field) return;
      const { selectionStart: from, selectionEnd: to } = field;
      if (!place(fit(value, field.value.slice(0, from), field.value.slice(to)), [from, to])) {
        setError('Could not insert the text. Find the dictation in History.');
      }
    }).catch(failed);
    return () => {
      mounted = false;
      window.clearTimeout(edits.current);
      void changes.then((stop) => stop?.());
      void insert.then((stop) => stop?.());
    };
  }, [place, resetCorrection]);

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
    setMessage(null);
    update(value);
  }

  async function addCorrection() {
    if (!suggestion || !learn.current || adding) return;
    setAdding(true);
    try {
      const words = await api.listDictionary();
      if (!learn.current) return;
      if (words.some((item) => item.phrase.toLowerCase() === suggestion.phrase.toLowerCase())) {
        setMessage({ text: 'Already saved. Edit this word in Dictionary.' });
      } else {
        await api.upsertDictionary(suggestion.phrase, suggestion.replacement);
        setMessage({ text: 'Added to Dictionary' });
      }
      setSuggestion(null);
    } catch (cause) { setError(errorMessage(cause)); }
    finally { setAdding(false); }
  }

  useEffect(() => {
    if (!snapshot) return;
    if (active && wasActive.current === false) {
      const field = notes.current;
      setOwn(document.hasFocus());
      setError(null);
      setDismissed(null);
      setLanded(null);
      setMessage(null);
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
    if (!message) return;
    const done = window.setTimeout(() => setMessage(null), message.undo ? 8000 : 2600);
    return () => window.clearTimeout(done);
  }, [message]);

  const locked = active || !!rewrite || text === null;

  async function start() {
    setError(null);
    setDismissed(null);
    setPanel(false);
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
    try { await api.copyText(selected || content); setCopied(true); }
    catch (cause) { setError(`Could not copy: ${errorMessage(cause)}`); }
  }

  function fresh() {
    resetCorrection();
    setError(null);
    setMessage(null);
    setLanded(null);
    setRange([0, 0]);
  }

  function create() {
    if (locked) return;
    setPanel(false);
    if (content.trim()) { fresh(); store.create(); }
    notes.current?.focus();
  }

  async function select(id: number) {
    if (locked || !await store.select(id)) return;
    fresh();
    setPanel(false);
    notes.current?.focus();
  }

  function remove() {
    fresh();
    const restore = store.remove(content);
    setMessage({ text: 'Deleted', undo: restore });
    notes.current?.focus();
  }

  async function improve(translate: boolean) {
    const field = notes.current;
    if (!field || locked) return;
    const old = field.value;
    // Spaces and line breaks around the selection stay as they are.
    const from = range[0] + (content.slice(...range).length - content.slice(...range).trimStart().length);
    const part: Range = [from, from + selected.length];
    setError(null);
    setDismissed(null);
    setMessage(null);
    resetCorrection();
    setRewrite({ range: part, label: translate ? 'Translating' : 'Improving' });
    try {
      const result = await api.rewriteText(selected, translate);
      if (notes.current?.value !== old) throw new Error('The text changed meanwhile. Try again.');
      if (result === selected) setMessage({ text: 'Nothing to change' });
      else if (!place(result, part)) throw new Error('The new text is too long.');
      else setMessage({ text: translate ? 'Translated' : 'Improved', undo: () => update(old) });
    } catch (cause) {
      const reason = errorMessage(cause);
      if (reason !== 'Cancelled') setError(reason);
    } finally { setRewrite(null); }
  }

  // Waits for the mouse button, so nothing pops up while text is still being selected.
  useEffect(() => {
    let pressed = false;
    const read = () => {
      const field = notes.current;
      if (!pressed && field && document.activeElement === field) setRange([field.selectionStart, field.selectionEnd]);
    };
    const press = (event: PointerEvent) => { pressed = event.target === notes.current; };
    const release = () => { pressed = false; window.setTimeout(read); };
    document.addEventListener('selectionchange', read);
    window.addEventListener('pointerdown', press);
    window.addEventListener('pointerup', release);
    window.addEventListener('pointercancel', release);
    return () => {
      document.removeEventListener('selectionchange', read);
      window.removeEventListener('pointerdown', press);
      window.removeEventListener('pointerup', release);
      window.removeEventListener('pointercancel', release);
    };
  }, []);

  const shortcuts = useRef<{ create: () => void; find: () => void }>(null);
  shortcuts.current = { create, find: () => setPanel(true) };
  useEffect(() => {
    const press = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.altKey || event.shiftKey || event.metaKey) return;
      const run = { n: shortcuts.current?.create, f: shortcuts.current?.find }[event.key.toLowerCase()];
      if (run) { event.preventDefault(); run(); }
    };
    window.addEventListener('keydown', press, true);
    return () => window.removeEventListener('keydown', press, true);
  }, []);

  const content = text ?? '';
  const selected = active ? '' : content.slice(...range).trim();
  const live = own && active && !landed;
  const words = snapshot?.raw_transcript ?? '';
  const drawn = live || landed || rewrite;
  const [from, to] = landed ?? rewrite?.range ?? range;
  const spoken = live ? fit(words, content.slice(0, from), content.slice(to)) : drawn ? content.slice(from, to) : '';
  const empty = !content && !live;
  // An empty sheet is dark in both themes, because the text lies on the sharp photo.
  const blank = empty && !panel;
  useLayoutEffect(() => { if (live) caret.current?.scrollIntoView({ block: 'nearest' }); }, [spoken, live]);

  const controls = own && recording;
  const idle = !locked && !!content;
  const step = rewrite?.label ?? (active ? label : null);
  const busyNow = working || !!rewrite;
  const problem = saveError || error || dictation.error || (own && snapshot?.error) || null;
  // Pressing a button must not take the selection away.
  const keep = (event: MouseEvent) => event.preventDefault();
  const language = settings?.translation === 'de' ? 'German' : settings?.translation === 'en' ? 'English' : null;

  const note = problem && problem !== dismissed ? <>
    <span role="alert">{problem}</span>
    {saveError ? <Button onClick={() => void flush()}>Retry</Button> : <IconButton label="Dismiss" icon="close" onClick={() => setDismissed(problem)} />}
  </> : snapshot?.review ? <span>Finish the open dictation in Riplet first.</span>
  : selected && !rewrite && selected.length > rewriteLimit ? <span>Select less text to improve it.</span>
  : selected && !rewrite ? <div className="pad-ai">
    <Button onMouseDown={keep} onClick={() => void improve(false)}>Improve</Button>
    {language && <Button onMouseDown={keep} onClick={() => void improve(true)}>To {language}</Button>}
  </div>
  : message ? <><span role="status">{message.text}</span>{message.undo && <Button onClick={() => { message.undo?.(); setMessage(null); notes.current?.focus(); }}>Undo</Button>}</>
  : suggestion ? <>
    <span className="pad-learn"><small>Save to Dictionary?</small><span>{suggestion.phrase}</span> <Icon name="arrow" size={14} /> <strong>{suggestion.replacement}</strong></span>
    <Button disabled={adding} onClick={() => void addCorrection()}>Save</Button>
    <IconButton label="Dismiss" icon="close" disabled={adding} onClick={resetCorrection} />
  </> : null;

  return <div className={`pad ${blank ? 'blank' : ''} ${drawn ? 'live' : ''} ${panel ? 'listing' : ''}`} data-theme={blank ? 'dark' : undefined}>
    <div className="pad-photo" aria-hidden="true"><i /></div>
    <Titlebar notes leading={<>
      <IconButton icon="sidebar" label="Notes" aria-expanded={panel} onClick={() => setPanel(!panel)} />
      <IconButton icon="plus" label="New note" disabled={locked || empty} onClick={create} />
    </>}><IconButton icon={pinned ? 'pinned' : 'pin'} label={pinned ? 'Let go' : 'Keep on top'} aria-pressed={pinned} onClick={() => void pin()} /></Titlebar>
    <main className="pad-page">
      <div className="pad-sheet">
        <textarea ref={notes} aria-label="Note" aria-placeholder="Write or speak" value={content} disabled={text === null} readOnly={!!rewrite} maxLength={limit}
          onChange={(event) => edit(event.target.value)} />
        {/* A text field cannot style single words, so the same text is drawn on top while new words arrive. */}
        {drawn && <div className="pad-ink" aria-hidden="true">{content.slice(0, from)}{landed
          ? <span className="pad-landed">{spoken}</span>
          : live ? <span className={`pad-live ${working ? 'working' : ''}`}>{spoken.split(/(?<=\s)(?=\S)/).map((word, index) => <span key={index}>{word}</span>)}</span>
          : <span className="pad-rewrite">{spoken}</span>}<i ref={caret} className={live ? 'pad-caret' : ''} />{content.slice(to)}{'\u200b'}</div>}
      </div>
    </main>
    <div className="pad-hint" aria-hidden="true"><strong>Write or speak</strong>{settings?.shortcut && <span><kbd>{settings.shortcut.replaceAll('+', ' + ')}</kbd> to dictate</span>}</div>
    <footer className="pad-foot">
      <Reveal open={!!note}><div className="pad-note">{note}</div></Reveal>
      <div className={`pad-dock ${controls || idle || rewrite ? '' : 'alone'}`}>
        <IconButton className={`side ${controls || idle ? 'on' : ''}`} inert={!controls && !idle} disabled={controls && busy}
          icon={controls ? snapshot?.paused ? 'play' : 'pause' : copied ? 'check' : 'copy'} label={controls ? snapshot?.paused ? 'Resume' : 'Pause' : copied ? 'Copied' : selected ? 'Copy selection' : 'Copy all'}
          onMouseDown={keep} onClick={() => void (controls ? dictation.pause() : copy())} />
        <button type="button" className={`button main pad-mic ${recording ? 'recording' : busyNow ? 'working' : empty ? 'first' : ''}`}
          aria-label={recording ? 'Stop dictation' : step ?? 'Start dictation'}
          disabled={!desktopAvailable || text === null || starting || busy || busyNow || mode === 'waiting' || !!snapshot?.review}
          onMouseDown={keep} onClick={() => void (recording ? dictation.toggle() : start())}>
          {!busyNow && <Icon name={recording ? 'stop' : 'mic'} size={17} />}
          {recording && !snapshot?.paused ? <VoiceWave /> : step || empty ? <span key={step ?? 'first'} className="pad-word">{step ?? 'Dictate'}</span> : null}
        </button>
        <IconButton className={`side ${controls || idle || rewrite ? 'on' : ''}`} inert={!controls && !idle && !rewrite} disabled={controls && busy}
          icon={controls || rewrite ? 'close' : 'trash'} label={controls ? 'Cancel dictation' : rewrite ? 'Cancel' : 'Delete note'}
          onClick={() => { if (controls) void dictation.cancel(); else if (rewrite) void api.cancelRewrite(); else remove(); }} />
      </div>
      <span className="pad-status" role="status">{step}</span>
    </footer>
    <NotesPanel open={panel} notes={store.list} current={store.open.id} query={store.query} locked={locked}
      onSearch={store.find} onSelect={(id) => void select(id)} onClose={() => { setPanel(false); notes.current?.focus(); }} />
  </div>;
}
