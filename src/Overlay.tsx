import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useDictation, useOverlaySettings, useSettings, useSoundLevels } from './hooks';
import { api, desktopAvailable, errorMessage, type Snapshot } from './ipc';
import { phaseDetails } from './phase';
import { Icon } from './ui/Icon';
import { loudness } from './ui/base';

const REST = { width: 64, height: 24 };
const REST_HOVER = { width: 132, height: 36 };
const REST_COMPACT = { width: 48, height: 14 };
const REST_HOVER_COMPACT = { width: 120, height: 26 };
const NORMAL = { row: 44, minWidth: 284, textWidth: 364, side: 20, top: 14, lines: 4, dots: 13 };
const COMPACT = { row: 36, minWidth: 164, textWidth: 260, side: 12, top: 8, lines: 2, dots: 7 };
const LINE = 23;
const GROW_MS = 340;
const VOICE_THRESHOLD = 0.18;

// Silence stays flat. New sound enters on the right.
function SoundWave({ recording, dots }: { recording: boolean; dots: number }) {
  const levels = useSoundLevels(recording, dots);
  const speaking = recording && levels.some((level) => loudness(level) > VOICE_THRESHOLD);
  return <span className={`pill-wave ${speaking ? 'speaking' : ''}`} aria-hidden="true">{levels.map((level, index) => {
    const signal = loudness(level);
    const height = 4 + (signal > VOICE_THRESHOLD ? signal * 18 : 0);
    return <i key={index} style={{ height, animationDelay: `${index * -70}ms` }} />;
  })}</span>;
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

  const problem = failed || error || snapshot?.error || null;
  const canRetry = !!problem && (!snapshot?.mode || snapshot.mode === 'dictate');
  const finished = snapshot?.phase === 'completed' && !snapshot.review;
  // A result or a problem stays for a moment, then the pill goes back to rest.
  const lingering = !active && (!!failed || (snapshot !== hidden && (!!problem || finished)));
  useEffect(() => {
    if (active) { setFailed(null); return; }
    if (!lingering) return;
    const timer = window.setTimeout(() => { setHidden(snapshot); setFailed(null); }, problem ? 4000 : 1000);
    return () => window.clearTimeout(timer);
  }, [active, lingering, snapshot, problem]);

  const open = active || lingering;
  const text = !open ? '' : !active && problem ? problem : paused ? 'Paused'
    : working && (snapshot?.mode === 'import' || snapshot?.mode === 'retry') ? label
    : !preview ? '' : (snapshot?.final_text || snapshot?.raw_transcript || '').slice(-1200);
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

  const shown = text ? Math.min(box.height, LINE * (problem ? NORMAL.lines : layout.lines)) : 0;
  const size = open
    ? { width: Math.max(layout.minWidth, text ? box.width + layout.side * 2 : 0), height: layout.row + (shown ? shown + layout.top : 0) }
    : compact ? (hover ? REST_HOVER_COMPACT : REST_COMPACT) : (hover ? REST_HOVER : REST);

  // Only the pill takes clicks; the rest of its window lets them through.
  const last = useRef({ width: 0, height: 0 });
  useEffect(() => {
    if (!desktopAvailable) return;
    if (menuOpen) return;
    const tell = (width: number, height: number) => {
      if (width === last.current.width && height === last.current.height) return;
      last.current = { width, height };
      api.setOverlayArea(width, height).catch(() => { /* The pill still works. */ });
    };
    // First make room for growing, then take away what is no longer needed.
    tell(Math.max(size.width, last.current.width), Math.max(size.height, last.current.height));
    if (size.width === last.current.width && size.height === last.current.height) return;
    const timer = window.setTimeout(() => tell(size.width, size.height), GROW_MS + 60);
    return () => window.clearTimeout(timer);
  }, [size.width, size.height, menuOpen]);

  useEffect(() => {
    if (!desktopAvailable) return;
    api.setOverlayArea(menuOpen ? 440 : size.width, menuOpen ? 190 : size.height).catch(() => { /* The pill still works. */ });
    if (!menuOpen) return;
    const close = () => setMenuOpen(false);
    const escape = (event: KeyboardEvent) => { if (event.key === 'Escape') close(); };
    window.addEventListener('keydown', escape);
    return () => { window.removeEventListener('keydown', escape); };
  }, [menuOpen, size.width, size.height]);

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
  const copy = useMemo(() => <>{text.split(/\s+/).filter(Boolean).map((word, index) => <span key={index}>{word} </span>)}{preview && active && !paused && <i className="caret" />}</>, [text, preview, active, paused]);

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
    <section className={`pill ${compact ? 'compact' : ''} ${open ? 'open' : ''} ${recording ? 'recording' : ''} ${working ? 'working' : ''} ${paused ? 'paused' : ''}`} style={size} aria-label="Dictation"
      onPointerEnter={() => setHover(true)} onPointerLeave={() => setHover(false)}>
      <div className="pill-rest" inert={open}>
        <button type="button" className="pill-rest-start" aria-label={snapshot?.review ? 'Review dictation' : 'Start dictation'} disabled={!desktopAvailable || busy || mode === 'waiting'} onClick={() => void toggle()}>
          <span className="pill-dots" aria-hidden="true">{Array.from({ length: 5 }, (_, i) => <i key={i} />)}</span>
          <span className="pill-speak"><Icon name={snapshot?.review ? 'text' : 'mic'} size={16} />{snapshot?.review ? 'Review' : 'Speak'}</span>
        </button>
        {translation !== 'off' && <button type="button" className="pill-rest-translate" aria-label={`Translate to ${translation === 'de' ? 'German' : 'English'}`} title={`Translate to ${translation === 'de' ? 'German' : 'English'}`} disabled={!desktopAvailable || busy || mode === 'waiting'} onClick={() => void translate()}><Icon name="text" size={16} /></button>}
      </div>
      <div className="pill-text" style={{ height: shown, top: layout.top, left: layout.side }} aria-hidden="true">
        <p ref={measure} className={active || !problem ? 'live-words' : ''} style={{ maxWidth: problem ? NORMAL.textWidth : layout.textWidth, transform: `translateY(${shown - box.height}px)` }}>{copy}</p>
      </div>
      <div className="pill-row" style={{ height: layout.row }} inert={!open}>
        <button type="button" className={`pill-record ${active ? '' : 'symbol'}`} aria-label={recording ? 'Stop' : working ? 'Working' : canRetry ? 'Try again' : problem ? 'Error' : 'Done'} disabled={busy || working || (!active && !canRetry)} onClick={() => void toggle()}><i /><Icon name={!active && problem ? 'redo' : 'check'} size={16} /></button>
        {recording && <button type="button" className="pill-close pill-pause" aria-label={paused ? 'Resume' : 'Pause'} disabled={busy} onClick={() => void pause()}><Icon name={paused ? 'play' : 'pause'} size={16} /></button>}
        <SoundWave key={layout.dots} dots={layout.dots} recording={recording && !paused} />
        {recording && !compact && <ElapsedTime paused={paused} />}
        <button type="button" className="pill-close" aria-label={active ? 'Cancel' : 'Close'} disabled={(busy && active) || snapshot?.phase === 'inserting'} onClick={() => { if (active) void cancel(); else { setHidden(snapshot); setFailed(null); } }}><Icon name="close" size={14} /></button>
      </div>
      <span className="pill-status" role="status">{problem || (active || finished ? label : '')}</span>
    </section>
  </main>;
}
