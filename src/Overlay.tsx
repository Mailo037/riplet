import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useDictation, useOverlaySettings, useSettings } from './hooks';
import { api, desktopAvailable, errorMessage, type Snapshot } from './ipc';
import { phaseDetails } from './phase';
import { Icon } from './ui/Icon';
import { loudness } from './ui/base';

const REST = { width: 64, height: 24 };
const REST_HOVER = { width: 96, height: 36, translate: 28 };
const REST_COMPACT = { width: 48, height: 14 };
const REST_HOVER_COMPACT = { width: 80, height: 28, translate: 26 };
// The text has two widths only, so the lines stay still while you speak.
const NORMAL = { row: 44, minWidth: 284, textWidth: 364, side: 20, top: 14, lines: 4, bars: 19, noteWidth: 284, done: { width: 88, height: 36 } };
const COMPACT = { row: 36, minWidth: 172, textWidth: 260, side: 12, top: 8, lines: 2, bars: 9, noteWidth: 196, done: { width: 76, height: 28 } };
// The same size as `PILL_WINDOW` in `lib.rs`.
const WINDOW = { width: 440, height: 190 };
const LINE = 23;
const PROBLEM = { textWidth: 308, line: 20, padding: 24, actions: 72 };
const GROW_MS = 280;
const VOICE_THRESHOLD = 0.18;
const WAVE_HEIGHT = 24;
const DOT = 3;

// Your voice starts in the middle and runs outwards. Silence stays flat.
// Drawn frame by frame outside React, and only while something moves.
function VoiceWave({ live, bars }: { live: boolean; bars: number }) {
  const wave = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const items = Array.from(wave.current?.children ?? []) as HTMLElement[];
    const middle = (bars - 1) / 2;
    const trail: number[] = Array(Math.ceil(middle) + 1).fill(0);
    let target = 0;
    let frame = 0;
    let last = 0;
    const draw = (now: number) => {
      // Steps of time, not of frames, so it looks the same on every display.
      const steps = Math.min(4, (now - last) / 16.7);
      last = now;
      trail[0] += (target - trail[0]) * (1 - (target > trail[0] ? 0.55 : 0.84) ** steps);
      for (let i = 1; i < trail.length; i++) trail[i] += (trail[i - 1] - trail[i]) * (1 - 0.5 ** steps);
      items.forEach((item, index) => {
        const distance = Math.abs(index - middle);
        // A fixed unevenness, or the bars look like one solid shape.
        const own = 0.72 + 0.28 * Math.cos(distance * 2.4);
        const size = trail[Math.round(distance)] * own * (1 - 0.6 * (distance / (middle + 1)) ** 2);
        // Clipping needs no layout and keeps the ends round.
        item.style.clipPath = `inset(${(WAVE_HEIGHT - DOT) * (1 - size) / 2}px 0 round ${DOT / 2}px)`;
      });
      frame = target > 0 || trail.some((size) => size > 0.004) ? requestAnimationFrame(draw) : 0;
    };
    const wake = () => {
      if (frame) return;
      last = performance.now();
      frame = requestAnimationFrame(draw);
    };
    let active = true;
    let unlisten: (() => void) | undefined;
    if (live && desktopAvailable) {
      api.onMicrophoneLevel((level) => {
        if (!active || document.hidden) return;
        const signal = loudness(level);
        target = signal > VOICE_THRESHOLD ? ((signal - VOICE_THRESHOLD) / (1 - VOICE_THRESHOLD)) ** 0.7 : 0;
        if (target > 0) wake();
      }).then((stop) => {
        if (active) unlisten = stop;
        else stop();
      }).catch(() => { /* Dictation still works without the meter. */ });
    }
    return () => {
      active = false;
      unlisten?.();
      cancelAnimationFrame(frame);
      items.forEach((item) => { item.style.clipPath = ''; });
    };
  }, [live, bars]);
  return <span ref={wave} className="pill-wave" aria-hidden="true">{Array.from({ length: bars }, (_, index) => <i key={index} />)}</span>;
}

// Keeps the end of a long dictation. Each word keeps its number, so only new words fade in.
function lastWords(text: string) {
  const words = text.split(/\s+/).filter(Boolean);
  const first = Math.max(0, words.length - 120);
  return words.slice(first).map((word, index) => ({ word, id: first + index }));
}

function ElapsedTime({ paused }: { paused: boolean }) {
  const [seconds, setSeconds] = useState(0);
  const elapsed = useRef(0);
  useEffect(() => {
    if (paused) return;
    const start = performance.now();
    const timer = window.setInterval(() => setSeconds(Math.floor((elapsed.current + performance.now() - start) / 1000)), 250);
    return () => { elapsed.current += performance.now() - start; window.clearInterval(timer); };
  }, [paused]);
  return <span className="pill-time">{Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, '0')}</span>;
}

// The pill above the taskbar. It rests as a few dots and grows with what you say.
export function Overlay() {
  const { snapshot, error, busy, cancel, pause } = useDictation();
  const { preview, compact } = useOverlaySettings();
  const settings = useSettings(0);
  const translation = settings.settings?.translation ?? 'off';
  const layout = compact ? COMPACT : NORMAL;
  const [failed, setFailed] = useState<string | null>(null);
  const [hidden, setHidden] = useState<Snapshot | null>(null);
  const [hover, setHover] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const menuCloseTimer = useRef(0);
  const menuRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const suppressNativeMenu = (event: MouseEvent) => event.preventDefault();
    document.addEventListener('contextmenu', suppressNativeMenu, true);
    return () => document.removeEventListener('contextmenu', suppressNativeMenu, true);
  }, []);
  const [box, setBox] = useState({ width: 0, height: 0 });
  const measure = useRef<HTMLParagraphElement>(null);
  const { mode, label } = phaseDetails(snapshot);
  const recording = mode === 'recording';
  const paused = recording && !!snapshot?.paused;
  const working = mode === 'processing';
  const active = recording || working;
  const starting = snapshot?.phase === 'starting';

  const problem = failed || error || snapshot?.error || null;
  const canRetry = !!problem && (!snapshot?.mode || snapshot.mode === 'dictate');
  const finished = snapshot?.phase === 'completed' && !snapshot.review;
  // A result or a problem stays for a moment, then the pill goes back to rest.
  const lingering = !active && (!!failed || (snapshot !== hidden && (!!problem || finished)));
  useEffect(() => {
    if (active) { setFailed(null); return; }
    if (!lingering) return;
    const timer = window.setTimeout(() => { setHidden(snapshot); setFailed(null); }, problem ? 4000 : 900);
    return () => window.clearTimeout(timer);
  }, [active, lingering, snapshot, problem]);

  const open = active || lingering;
  const failure = open && !active ? problem : null;
  const done = open && !active && !failure;
  // The words stay while you pause and while they are cleaned up. Once typed, only a short "Done" is left.
  const text = failure ?? (active && preview ? snapshot?.final_text || snapshot?.raw_transcript || '' : '');
  const note = paused ? 'Paused' : working && !starting ? label : done ? 'Done' : '';
  useLayoutEffect(() => {
    const element = measure.current;
    if (!element) return;
    // The italic font can finish loading after the first words arrive.
    // Observe actual line wrapping without forcing layout on every text update.
    const observer = new ResizeObserver(([entry]) => {
      const width = Math.ceil(entry.contentRect.width);
      const height = Math.ceil(entry.contentRect.height);
      setBox((old) => old.width === width && old.height === height ? old : { width, height });
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const side = failure ? NORMAL.side : layout.side;
  const textWidth = failure ? PROBLEM.textWidth : layout.textWidth;
  const shown = text ? Math.min(box.height, failure ? PROBLEM.line * NORMAL.lines : LINE * layout.lines) : 0;
  const wide = !!text && box.width + layout.side * 2 > layout.minWidth;
  const wake = compact ? REST_HOVER_COMPACT : REST_HOVER;
  const beside = translation !== 'off' ? wake.translate : 0;
  const rest = hover ? { width: wake.width + beside, height: wake.height } : compact ? REST_COMPACT : REST;
  const size = failure ? { width: side + box.width + (canRetry ? PROBLEM.actions : 44), height: Math.max(NORMAL.row, shown + PROBLEM.padding) }
    : done ? layout.done
    : open ? { width: wide ? layout.textWidth + layout.side * 2 : working && !starting ? layout.noteWidth : layout.minWidth, height: layout.row + (shown ? shown + layout.top : 0) }
    : rest;

  // Only the pill takes clicks; the rest of its window lets them through.
  const last = useRef({ width: 0, height: 0 });
  useEffect(() => {
    if (!desktopAvailable) return;
    const tell = (width: number, height: number) => {
      if (width === last.current.width && height === last.current.height) return;
      last.current = { width, height };
      api.setOverlayArea(width, height).catch(() => { /* The pill still works. */ });
    };
    if (menuOpen) { tell(WINDOW.width, WINDOW.height); return; }
    // First make room for growing. Take away what is no longer needed only after the movement, or it is cut off.
    tell(Math.max(size.width, last.current.width), Math.max(size.height, last.current.height));
    const timer = window.setTimeout(() => tell(size.width, size.height), GROW_MS + 60);
    return () => window.clearTimeout(timer);
  }, [size.width, size.height, menuOpen]);

  useEffect(() => {
    if (!menuOpen) return;
    const escape = (event: KeyboardEvent) => { if (event.key === 'Escape') setMenuOpen(false); };
    window.addEventListener('keydown', escape);
    return () => window.removeEventListener('keydown', escape);
  }, [menuOpen]);

  // The menu opens just above the pill, but never past the top of its window.
  useLayoutEffect(() => {
    const menu = menuRef.current;
    if (!menu || !menuOpen) return;
    menu.style.bottom = `${Math.max(8, Math.min(size.height + 16, window.innerHeight - menu.offsetHeight - 8))}px`;
  }, [menuOpen, size.height]);

  // Keeps the app in front as the place where the text goes.
  async function toggle() {
    setFailed(null);
    try { await api.toggleDictationHere(); }
    catch (cause) { setFailed(errorMessage(cause)); }
  }
  async function translate() {
    setFailed(null);
    try { await api.translateDictationHere(); }
    catch (cause) { setFailed(errorMessage(cause)); }
  }
  const copy = useMemo(() => <>{lastWords(text).map(({ word, id }) => <span key={id}>{word} </span>)}{!failure && recording && !paused && <i className="caret" />}</>, [text, failure, recording, paused]);

  const finishMenuAction = (action: () => void) => { setMenuOpen(false); action(); };
  const cancelMenuClose = () => window.clearTimeout(menuCloseTimer.current);
  const scheduleMenuClose = () => {
    cancelMenuClose();
    menuCloseTimer.current = window.setTimeout(() => setMenuOpen(false), 250);
  };
  return <main className="overlay" onContextMenuCapture={(event) => { event.preventDefault(); event.stopPropagation(); cancelMenuClose(); setMenuOpen(true); }}>
    <div ref={menuRef} className={`overlay-context-menu ${menuOpen ? 'on' : ''}`} role="menu" onPointerDown={(event) => event.stopPropagation()} onPointerEnter={cancelMenuClose} onPointerLeave={scheduleMenuClose}>
      <button type="button" role="menuitem" disabled={busy} onClick={() => finishMenuAction(() => void toggle())}><Icon name={recording ? 'stop' : 'mic'} size={14} /><span>{recording ? 'Stop dictation' : 'Start dictation'}</span></button>
      {translation !== 'off' && <button type="button" role="menuitem" disabled={busy} onClick={() => finishMenuAction(() => void translate())}><Icon name="text" size={14} /><span>Translate to {translation === 'de' ? 'German' : 'English'}</span></button>}
      <button type="button" role="menuitemradio" aria-checked={compact} onClick={() => finishMenuAction(() => { void settings.save('compact_overlay', !compact); })}><Icon name="sidebar" size={14} /><span>Compact bar</span><span className="overlay-menu-check">{compact && <Icon name="check" size={14} />}</span></button>
      <button type="button" role="menuitem" onClick={() => finishMenuAction(() => { void api.minimizeWindow(); })}><Icon name="minimize" size={14} /><span>Minimize</span></button>
      <button type="button" role="menuitem" className="danger" onClick={() => finishMenuAction(() => { void api.closeWindow(); })}><Icon name="close" size={14} /><span>Close Riplet</span></button>
    </div>
    <section className={`pill ${compact ? 'compact' : ''} ${open ? 'open' : ''} ${recording ? 'recording' : ''} ${working ? 'working' : ''} ${starting ? 'starting' : ''} ${paused ? 'paused' : ''} ${done ? 'done' : ''} ${failure ? 'failed' : ''}`} style={size} aria-label="Dictation"
      onPointerEnter={() => setHover(true)} onPointerLeave={() => setHover(false)}>
      <div className="pill-rest" inert={open}>
        <button type="button" className="pill-rest-start" aria-label={snapshot?.review ? 'Review dictation' : 'Start dictation'} disabled={!desktopAvailable || busy || mode === 'waiting'} onClick={() => void toggle()}>
          <span className="pill-dots" aria-hidden="true">{Array.from({ length: 5 }, (_, i) => <i key={i} />)}</span>
          <span className="pill-speak" style={{ right: beside }}><Icon name={snapshot?.review ? 'text' : 'mic'} size={compact ? 14 : 16} />{snapshot?.review ? 'Review' : 'Speak'}</span>
        </button>
        {translation !== 'off' && <button type="button" className="pill-rest-translate" aria-label={`Translate to ${translation === 'de' ? 'German' : 'English'}`} title={`Translate to ${translation === 'de' ? 'German' : 'English'}`} disabled={!desktopAvailable || busy || mode === 'waiting'} onClick={() => void translate()}>{translation === 'de' ? 'De' : 'En'}</button>}
      </div>
      <div className={`pill-text ${box.height > shown ? 'more' : ''}`} style={{ height: shown, top: failure ? (size.height - shown) / 2 : layout.top, left: side }} aria-hidden="true">
        <p ref={measure} className={failure ? '' : 'live-words'} style={{ maxWidth: textWidth, transform: `translateY(${shown - box.height}px)` }}>{copy}</p>
      </div>
      <div className="pill-row" style={{ height: failure || done ? size.height : layout.row }} inert={!open}>
        {(!failure || canRetry) && <button type="button" className={`pill-record ${active ? '' : 'symbol'}`} aria-label={recording ? 'Stop' : failure ? 'Try again' : working ? 'Working' : 'Done'} disabled={busy || !(recording || failure)} onClick={() => void toggle()}><i /><Icon name={failure ? 'redo' : 'check'} size={16} /></button>}
        {recording && <button type="button" className="pill-close pill-pause" aria-label={paused ? 'Resume' : 'Pause'} disabled={busy} onClick={() => void pause()}><Icon name={paused ? 'play' : 'pause'} size={16} /></button>}
        <span className="pill-middle">
          <VoiceWave key={layout.bars} bars={layout.bars} live={recording && !paused} />
          <span key={note} className="pill-note" aria-hidden="true">{note}</span>
        </span>
        {recording && !compact && <ElapsedTime paused={paused} />}
        {!done && <button type="button" className="pill-close pill-dismiss" aria-label={active ? 'Cancel' : 'Close'} disabled={(busy && active) || snapshot?.phase === 'inserting'} onClick={() => { if (active) void cancel(); else { setHidden(snapshot); setFailed(null); } }}><Icon name="close" size={14} /></button>}
      </div>
      <span className="pill-status" role="status">{problem || (active || finished ? label : '')}</span>
    </section>
  </main>;
}
