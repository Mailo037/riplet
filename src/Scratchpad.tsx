import { getCurrentWindow } from '@tauri-apps/api/window';
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type MouseEvent } from 'react';
import { detectCorrection, type Correction } from './corrections';
import { useDictation, useTheme } from './hooks';
import { locale, t, translate } from './i18n';
import { api, desktopAvailable, errorMessage, isCancelled, type Settings } from './ipc';
import { NotesPanel } from './NotesPanel';
import { phaseDetails } from './phase';
import { commandKey, shortcutLabel } from './platform';
import { Titlebar } from './Titlebar';
import { Button, IconButton, loudness, Reveal } from './ui/base';
import { Icon } from './ui/Icon';
import { saveLanguage, savedLanguage, translationLanguages, translationName } from './translationLanguages';
import { useLayers } from './ui/layers';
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

// Before Safari 26 a text field on a Mac does not grow with its text. Then a hidden copy makes the room.
const growsByItself = CSS.supports('field-sizing', 'content');

export function Scratchpad() {
  useTheme();
  const dictation = useDictation();
  const { snapshot, busy } = dictation;
  const { mode, label } = phaseDetails(snapshot);
  const active = mode === 'recording' || mode === 'processing';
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
  // A dictation shows only in the window it began in. The others stay as they are.
  const [own, setOwn] = useState(false);
  const recording = own && mode === 'recording';
  const working = own && mode === 'processing';
  const [range, setRange] = useState<Range>([0, 0]);
  const [landed, setLanded] = useState<Range | null>(null);
  const [rewrite, setRewrite] = useState<{ range: Range; label: string } | null>(null);
  const [message, setMessage] = useState<{ text: string; undo?: () => void } | null>(null);
  const [copied, setCopied] = useState(false);
  const [picked, setPicked] = useState(savedLanguage);
  const { openMenu } = useLayers();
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
        setError(t('Could not insert the text. Find the dictation in History.'));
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
        setMessage({ text: t('Already saved. Edit this word in Dictionary.') });
      } else {
        await api.upsertDictionary(suggestion.phrase, suggestion.replacement);
        setMessage({ text: t('Added to Dictionary') });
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

  const locked = recording || working || !!rewrite || text === null;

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
    catch (cause) { setError(t('Could not pin: {reason}', { reason: errorMessage(cause) })); }
  }

  async function copy() {
    try { await api.copyText(selected || content); setCopied(true); }
    catch (cause) { setError(t('Could not copy: {reason}', { reason: errorMessage(cause) })); }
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

  function remove(id: number | null) {
    if (locked) return;
    if (id === store.open.id) fresh();
    setMessage({ text: t('Deleted'), undo: store.remove(id) });
    if (!panel) notes.current?.focus();
  }

  // A second window, with a note or a blank sheet.
  async function open(id: number | null) {
    setPanel(false);
    try { await flush(); await api.openNoteWindow(id); }
    catch (cause) { setError(errorMessage(cause)); }
  }

  function pickLanguage(button: HTMLElement) {
    const items = translationLanguages.map(({ label, action }) => {
      const name = translationName(label);
      return {
        label: name, action: action === name ? undefined : action, checked: label === language,
        run: () => { saveLanguage(label); setPicked(label); void improve(label); },
      };
    });
    openMenu(items.sort((a, b) => a.label.localeCompare(b.label, locale())), button.getBoundingClientRect());
  }

  async function improve(into: string | null) {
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
    setRewrite({ range: part, label: into ? t('Translating') : t('Improving') });
    try {
      const result = await api.rewriteText(selected, into);
      if (notes.current?.value !== old) throw new Error(t('The text changed meanwhile. Try again.'));
      if (result === selected) setMessage({ text: t('Nothing to change') });
      else if (!place(result, part)) throw new Error(t('The new text is too long.'));
      else setMessage({ text: into ? t('Translated') : t('Improved'), undo: () => update(old) });
    } catch (cause) {
      if (!isCancelled(cause)) setError(errorMessage(cause));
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

  const shortcuts = useRef<{ create: () => void; find: () => void; open: () => void }>(null);
  shortcuts.current = { create, find: () => setPanel(true), open: () => void open(null) };
  useEffect(() => {
    const press = (event: KeyboardEvent) => {
      if (!commandKey(event) || event.altKey) return;
      const key = event.key.toLowerCase();
      const run = event.shiftKey ? key === 'n' && shortcuts.current?.open : { n: shortcuts.current?.create, f: shortcuts.current?.find }[key];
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
  // A note that is still loading does not count as empty, or the photo would flash up behind it.
  const blank = empty && !panel && (text !== null || !desktopAvailable);
  useLayoutEffect(() => { if (live) caret.current?.scrollIntoView({ block: 'nearest' }); }, [spoken, live]);

  // Several windows need names in the taskbar.
  const title = content.trimStart().split('\n', 1)[0].slice(0, 60).trim() || t('Riplet scratchpad');
  useEffect(() => { if (desktopAvailable) getCurrentWindow().setTitle(title).catch(() => { /* Only a name. */ }); }, [title]);

  const controls = recording;
  const idle = !locked && !!content;
  const step = rewrite?.label ?? (recording || working ? label : null);
  const busyNow = working || !!rewrite;
  const problem = saveError || error || dictation.error || (own && snapshot?.error && translate(snapshot.error)) || null;
  // Pressing a button must not take the selection away.
  const keep = (event: MouseEvent) => event.preventDefault();
  // Translation is offered once it is on in Settings. The language can be another one here.
  const language = !settings || settings.translation === 'off' ? null : picked ?? (settings.translation === 'de' ? 'German' : 'English');

  const note = problem && problem !== dismissed ? <>
    <span role="alert">{problem}</span>
    {saveError ? <Button onClick={() => void flush()}>{t('Retry')}</Button> : <IconButton label={t('Dismiss')} icon="close" onClick={() => setDismissed(problem)} />}
  </> : snapshot?.review ? <span>{t('Finish the open dictation in Riplet first.')}</span>
  : selected && !rewrite && selected.length > rewriteLimit ? <span>{t('Select less text to improve it.')}</span>
  : selected && !rewrite ? <div className="pad-ai">
    <Button onMouseDown={keep} onClick={() => void improve(null)}>{t('Improve')}</Button>
    {language && <div className="pad-translate">
      <Button onMouseDown={keep} onClick={() => void improve(language)}>{t('To {language}', { language: translationName(language) })}</Button>
      <IconButton icon="chevron" label={t('Other language')} aria-haspopup="menu" onMouseDown={keep} onClick={(event) => pickLanguage(event.currentTarget)} />
    </div>}
  </div>
  : message ? <><span role="status">{message.text}</span>{message.undo && <Button onClick={() => { message.undo?.(); setMessage(null); notes.current?.focus(); }}>{t('Undo')}</Button>}</>
  : suggestion ? <>
    <span className="pad-learn"><small>{t('Save to Dictionary?')}</small><span>{suggestion.phrase}</span> <Icon name="arrow" size={14} /> <strong>{suggestion.replacement}</strong></span>
    <Button disabled={adding} onClick={() => void addCorrection()}>{t('Save')}</Button>
    <IconButton label={t('Dismiss')} icon="close" disabled={adding} onClick={resetCorrection} />
  </> : null;

  return <div className={`pad ${blank ? 'blank' : ''} ${drawn ? 'live' : ''} ${panel ? 'listing' : ''}`} data-theme={blank ? 'dark' : undefined}>
    <div className="pad-photo" aria-hidden="true"><i /></div>
    <Titlebar notes leading={<>
      <IconButton icon="sidebar" label={t('Notes')} aria-expanded={panel} onClick={() => setPanel(!panel)} />
      <IconButton icon="plus" label={t('New note')} disabled={locked || empty} onClick={create} />
    </>}><IconButton icon={pinned ? 'pinned' : 'pin'} label={pinned ? t('Let go') : t('Keep on top')} aria-pressed={pinned} onClick={() => void pin()} /></Titlebar>
    <main className="pad-page">
      <div className="pad-sheet" data-text={growsByItself ? undefined : content}>
        <textarea ref={notes} aria-label={t('Note')} aria-placeholder={t('Write or speak')} value={content} disabled={text === null} readOnly={!!rewrite} maxLength={limit}
          onChange={(event) => edit(event.target.value)} />
        {/* A text field cannot style single words, so the same text is drawn on top while new words arrive. */}
        {drawn && <div className="pad-ink" aria-hidden="true">{content.slice(0, from)}{landed
          ? <span className="pad-landed">{spoken}</span>
          : live ? <span className={`pad-live ${working ? 'working' : ''}`}>{spoken.split(/(?<=\s)(?=\S)/).map((word, index) => <span key={index}>{word}</span>)}</span>
          : <span className="pad-rewrite">{spoken}</span>}<i ref={caret} className={live ? 'pad-caret' : ''} />{content.slice(to)}{'\u200b'}</div>}
      </div>
    </main>
    <div className="pad-hint" aria-hidden="true"><strong>{t('Write or speak')}</strong>{settings?.shortcut && <span><kbd>{shortcutLabel(settings.shortcut).replaceAll('+', ' + ')}</kbd> {t('to dictate')}</span>}</div>
    <footer className="pad-foot">
      <Reveal open={!!note}><div className="pad-note">{note}</div></Reveal>
      <div className={`pad-dock ${controls || idle || rewrite ? '' : 'alone'}`}>
        <IconButton className={`side ${controls || idle ? 'on' : ''}`} inert={!controls && !idle} disabled={controls && busy}
          icon={controls ? snapshot?.paused ? 'play' : 'pause' : copied ? 'check' : 'copy'} label={controls ? snapshot?.paused ? t('Resume') : t('Pause') : copied ? t('Copied') : selected ? t('Copy selection') : t('Copy all')}
          onMouseDown={keep} onClick={() => void (controls ? dictation.pause() : copy())} />
        <button type="button" className={`button main pad-mic ${recording ? 'recording' : busyNow ? 'working' : empty ? 'first' : ''}`}
          aria-label={recording ? t('Stop dictation') : step ?? t('Start dictation')}
          disabled={!desktopAvailable || text === null || starting || busy || busyNow || (active && !recording) || mode === 'waiting' || !!snapshot?.review}
          onMouseDown={keep} onClick={() => void (recording ? dictation.toggle() : start())}>
          {!busyNow && <Icon name={recording ? 'stop' : 'mic'} size={17} />}
          {recording && !snapshot?.paused ? <VoiceWave /> : step || empty ? <span key={step ?? 'first'} className="pad-word">{step ?? t('Dictate')}</span> : null}
        </button>
        <IconButton className={`side ${controls || idle || rewrite ? 'on' : ''}`} inert={!controls && !idle && !rewrite} disabled={controls && busy}
          icon={controls || rewrite ? 'close' : 'trash'} label={controls ? t('Cancel dictation') : rewrite ? t('Cancel') : t('Delete note')}
          onClick={() => { if (controls) void dictation.cancel(); else if (rewrite) void api.cancelRewrite(); else remove(store.open.id); }} />
      </div>
      <span className="pad-status" role="status">{step}</span>
    </footer>
    <NotesPanel open={panel} notes={store.list} current={store.open.id} query={store.query} locked={locked}
      onSearch={store.find} onSelect={(id) => void select(id)} onWindow={(id) => void open(id)} onPin={(note) => store.pin(note.id, !note.pinned)} onDelete={remove}
      onClose={() => { setPanel(false); notes.current?.focus(); }} />
  </div>;
}
