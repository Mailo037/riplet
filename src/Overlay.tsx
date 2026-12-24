import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useDictation, useOverlaySettings, useSettings } from './hooks';
import { t, translate as translateMessage } from './i18n';
import { api, desktopAvailable, errorMessage, type Dock, type Snapshot } from './ipc';
import { phaseDetails } from './phase';
import { AFTER_HINT, LOADING_HINT, useSaying } from './sayings';
import { Icon } from './ui/Icon';
import { loudness } from './ui/base';

const REST = { width: 64, height: 24 };
const REST_HOVER = { width: 96, height: 36, translate: 28 };
const REST_COMPACT = { width: 48, height: 14 };
const REST_HOVER_COMPACT = { width: 80, height: 28, translate: 26 };
// At the left and right edge the pill stands upright.
const REST_HOVER_UPRIGHT = { width: 36, height: 64, translate: 28 };
const REST_HOVER_UPRIGHT_COMPACT = { width: 28, height: 48, translate: 24 };
// The text has two widths only, so the lines stay still while you speak.
const NORMAL = { row: 44, minWidth: 284, textWidth: 364, side: 20, top: 14, lines: 4, bars: 19, noteWidth: 284, done: { width: 88, height: 36 }, upright: { length: 236, noteLength: 236, textWidth: 220, lines: 8, bars: 13, done: { width: 36, height: 64 } } };
const COMPACT = { row: 36, minWidth: 172, textWidth: 260, side: 12, top: 8, lines: 2, bars: 9, noteWidth: 196, done: { width: 76, height: 28 }, upright: { length: 172, noteLength: 196, textWidth: 180, lines: 6, bars: 9, done: { width: 28, height: 48 } } };
// The same sizes as in `dock.rs`. The resting pill is always in the middle of the window.
// The stage is the part it grows into, away from the edge of the screen.
const WINDOW = { width: 840, height: 480 };
const STAGE = { width: 440, height: 260 };
const DRAG_START = 5;
const EDGE = 8;
const LINE = 23;
const PROBLEM = { textWidth: 308, line: 20, padding: 24, actions: 72 };
const GROW_MS = 280;
// A quick start needs no message.
const LOADING_HINT_MS = 700;
const VOICE_THRESHOLD = 0.18;
const WAVE_HEIGHT = 24;
const DOT = 3;

// Your voice starts in the middle and runs outwards. Silence stays flat.
// Drawn frame by frame outside React, and only while something moves.
export function VoiceWave({ live, bars, upright }: { live: boolean; bars: number; upright: boolean }) {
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
        const cut = `${(WAVE_HEIGHT - DOT) * (1 - size) / 2}px`;
        item.style.clipPath = `inset(${upright ? `0 ${cut}` : `${cut} 0`} round ${DOT / 2}px)`;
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
  }, [live, bars, upright]);
  return <span ref={wave} className="pill-wave" aria-hidden="true">{Array.from({ length: bars }, (_, index) => <i key={index} />)}</span>;
}

const isSide = (dock: Dock) => dock === 'left' || dock === 'right';
const turn = (size: { width: number; height: number }, turned: boolean) => turned ? { width: size.height, height: size.width } : size;
const painted = () => new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));

// The left top corner of the stage inside the window, like `stage` in `dock.rs`.
function stageCorner(dock: Dock) {
  const rest = turn(REST, isSide(dock));
  const along = (start: boolean, end: boolean, stage: number, own: number) => start ? EDGE : end ? stage - EDGE - own : (stage - own) / 2;
  return {
    left: (WINDOW.width - rest.width) / 2 - along(dock.endsWith('left'), dock.endsWith('right'), STAGE.width, rest.width),
    top: (WINDOW.height - rest.height) / 2 - along(dock.startsWith('top'), dock.startsWith('bottom'), STAGE.height, rest.height),
  };
}

// Keeps the end of a long dictation. Each word keeps its number, so only new words fade in.
export function lastWords(text: string) {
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
  const { preview, compact, dock, setDock, shortcutOnly } = useOverlaySettings();
  const settings = useSettings(0);
  const translation = settings.settings?.translation ?? 'off';
  const translateTo = translation === 'de' ? t('Translate to German') : t('Translate to English');
  const layout = compact ? COMPACT : NORMAL;
  const [failed, setFailed] = useState<string | null>(null);
  const [hidden, setHidden] = useState<Snapshot | null>(null);
  const [hover, setHover] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const menuCloseTimer = useRef(0);
  const menuRef = useRef<HTMLDivElement>(null);
  // Dragged: where the pill would land. Settling: drawn anew for that place, without a movement.
  const [near, setNear] = useState<Dock | null>(null);
  const [settling, setSettling] = useState(false);
  const pressed = useRef<{ x: number; y: number } | null>(null);
  const dragged = useRef(false);
  // This press closed the menu, so it does nothing else.
  const dismissed = useRef(false);
  useEffect(() => {
    const suppressNativeMenu = (event: MouseEvent) => event.preventDefault();
    document.addEventListener('contextmenu', suppressNativeMenu, true);
    return () => document.removeEventListener('contextmenu', suppressNativeMenu, true);
  }, []);
  const [box, setBox] = useState({ width: 0, height: 0 });
  const measure = useRef<HTMLParagraphElement>(null);
  const speak = useRef<HTMLSpanElement>(null);
  const [speakWidth, setSpeakWidth] = useState(0);
  const { mode, step, label } = phaseDetails(snapshot);
  const recording = mode === 'recording';
  const paused = recording && !!snapshot?.paused;
  const working = mode === 'processing';
  const active = recording || working;
  const starting = snapshot?.phase === 'starting';

  const problem = failed || error || (snapshot?.error && translateMessage(snapshot.error)) || null;
  // With only a hint the text has already arrived.
  const canRetry = !!problem && (!!failed || !!error || snapshot?.phase !== 'completed') && (!snapshot?.mode || snapshot.mode === 'dictate');
  const finished = snapshot?.phase === 'completed' && !snapshot.review;
  // A result or a problem stays for a moment, then the pill goes back to rest.
  const lingering = !active && (!!failed || (snapshot !== hidden && (!!problem || finished)));
  function dismiss() {
    setHidden(snapshot);
    setFailed(null);
    if (desktopAvailable) void api.dismissOverlay().catch(() => undefined);
  }
  useEffect(() => {
    if (active) { setFailed(null); return; }
    if (!lingering) return;
    const timer = window.setTimeout(dismiss, problem ? 4000 : 900);
    return () => window.clearTimeout(timer);
  }, [active, lingering, snapshot, problem]);

  const dragging = near !== null;
  // Scratchpad shows its own dictation. Only a problem of the pill itself still opens it.
  const quiet = !!snapshot?.in_scratchpad && !failed && !error;
  const open = (active || lingering) && !dragging && !quiet;
  useEffect(() => {
    if (shortcutOnly && !open) {
      setMenuOpen(false);
      setHover(false);
    }
  }, [shortcutOnly, open]);
  const failure = open && !active ? problem : null;
  const atSide = isSide(dock);
  // Problems need whole sentences, so they stay level everywhere.
  const upright = atSide && !failure;
  const done = open && !active && !failure;
  // The words stay while you pause and while they are cleaned up. Once typed, only a short "Done" is left.
  const spoken = active && preview ? snapshot?.final_text || snapshot?.raw_transcript || '' : '';
  // Without words the pill looks broken, so it says why there are none yet.
  const loading = recording && preview && !spoken && snapshot?.words === 'loading';
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    if (!loading) return;
    const timer = window.setTimeout(() => setSlow(true), LOADING_HINT_MS);
    return () => { window.clearTimeout(timer); setSlow(false); };
  }, [loading]);
  const hint = useSaying(!recording || !preview || paused || spoken ? '' : snapshot?.words === 'after' ? AFTER_HINT : loading && slow ? LOADING_HINT : '', false);
  const text = failure ?? (spoken || hint);
  const note = useSaying(paused ? 'Paused' : working && !starting ? step : done ? 'Done' : '', true);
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
  // "Speak" is longer in some languages, so the pill wakes up as wide as its word needs.
  useEffect(() => {
    if (!speak.current) return;
    const observer = new ResizeObserver(([entry]) => setSpeakWidth(Math.ceil(entry.contentRect.width)));
    observer.observe(speak.current);
    return () => observer.disconnect();
  }, []);

  const side = failure ? NORMAL.side : upright && dock === 'left' ? layout.row + 4 : layout.side;
  const textWidth = failure ? PROBLEM.textWidth : upright ? layout.upright.textWidth : layout.textWidth;
  const shown = text ? Math.min(box.height, failure ? PROBLEM.line * NORMAL.lines : LINE * (upright ? layout.upright.lines : layout.lines)) : 0;
  const wide = !!text && box.width + layout.side * 2 > layout.minWidth;
  const awake = hover && !open && !dragging;
  const wake = atSide ? (compact ? REST_HOVER_UPRIGHT_COMPACT : REST_HOVER_UPRIGHT) : compact ? REST_HOVER_COMPACT : REST_HOVER;
  const beside = translation !== 'off' ? wake.translate : 0;
  const still = turn(compact && !dragging ? REST_COMPACT : REST, atSide);
  const rest = !awake ? still : atSide ? { width: wake.width, height: wake.height + beside } : { width: Math.max(wake.width, speakWidth + (compact ? 24 : 32)) + beside, height: wake.height };
  const size = failure ? { width: side + box.width + (canRetry ? PROBLEM.actions : 44), height: Math.max(NORMAL.row, shown + PROBLEM.padding) }
    : done ? (upright ? layout.upright.done : layout.done)
    : open && upright ? { width: layout.row + (text ? layout.upright.textWidth + layout.side + 4 : 0), height: working && !starting ? layout.upright.noteLength : layout.upright.length }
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
    if (menuOpen) { tell(STAGE.width, STAGE.height); return; }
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

  // The menu opens next to the pill, on the side away from the edge, but never past the stage.
  useLayoutEffect(() => {
    const menu = menuRef.current;
    if (!menu || !menuOpen) return;
    const away = (length: number, room: number, own: number) => `${Math.max(8, Math.min(length + 16, room - own - 8))}px`;
    const { width: innerWidth, height: innerHeight } = STAGE;
    const across = atSide ? away(size.width, innerWidth, menu.offsetWidth) : '8px';
    const down = away(size.height, innerHeight, menu.offsetHeight);
    const centre = !atSide && (dock === 'top' || dock === 'bottom');
    menu.style.left = centre ? '50%' : dock.endsWith('left') ? across : 'auto';
    menu.style.right = !centre && dock.endsWith('right') ? across : 'auto';
    menu.style.setProperty('--shift', centre ? '-50%' : '0px');
    menu.style.top = atSide ? `${(innerHeight - menu.offsetHeight) / 2}px` : dock.startsWith('top') ? down : 'auto';
    menu.style.bottom = dock.startsWith('bottom') ? down : 'auto';
  }, [menuOpen, size.width, size.height, dock, atSide]);

  useEffect(() => {
    if (!desktopAvailable) return;
    const subscription = api.onOverlayNear((next) => setNear((old) => old && next)).catch(() => undefined);
    return () => { void subscription.then((stop) => stop?.()); };
  }, []);

  // Only macOS sends this. Its web view knows clicks, but not a pointer that just rests on the pill.
  const openMenu = useRef(menuOpen);
  openMenu.current = menuOpen;
  useEffect(() => {
    if (!desktopAvailable) return;
    let under: Element | null = null;
    const subscription = api.onOverlayPointer((place) => {
      const found = place && document.elementFromPoint(...place);
      const button = found?.closest('button') ?? null;
      if (button !== under) {
        under?.classList.remove('hover');
        button?.classList.add('hover');
        under = button;
      }
      setHover(!!found?.closest('.pill'));
      if (!openMenu.current) return;
      if (found?.closest('.overlay-context-menu')) cancelMenuClose();
      else if (!place) scheduleMenuClose();
    }).catch(() => undefined);
    return () => { void subscription.then((stop) => stop?.()); };
  }, []);

  // The system moves the pill until the button is released and it has slid to its new place.
  // The turned pill and the upright one look the same there, so swapping them must not be animated.
  async function drag() {
    dragged.current = true;
    pressed.current = null;
    setHover(false);
    setNear(dock);
    const next = await api.dragOverlay().catch(() => dock);
    setSettling(true);
    setDock(next);
    setNear(next);
    await painted();
    setSettling(false);
    setNear(null);
    await api.settleOverlay().catch(() => { /* It stays where it was dropped until the next start. */ });
  }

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
  const copy = useMemo(() => <>{lastWords(text).map(({ word, id }) => <span key={hint ? `hint-${id}` : id}>{word} </span>)}{!failure && !hint && recording && !paused && <i className="caret" />}</>, [text, hint, failure, recording, paused]);

  const finishMenuAction = (action: () => void) => { setMenuOpen(false); action(); };
  const cancelMenuClose = () => window.clearTimeout(menuCloseTimer.current);
  const scheduleMenuClose = () => {
    cancelMenuClose();
    menuCloseTimer.current = window.setTimeout(() => setMenuOpen(false), 250);
  };
  return <main className="overlay" data-dock={dock} style={{ ...STAGE, ...stageCorner(dock), visibility: shortcutOnly && !open ? 'hidden' : undefined }}
    onPointerDownCapture={(event) => {
      dragged.current = false;
      dismissed.current = menuOpen && !menuRef.current?.contains(event.target as Node);
      if (dismissed.current) { cancelMenuClose(); setMenuOpen(false); }
      pressed.current = desktopAvailable && !shortcutOnly && !menuOpen && !dragging && event.button === 0 && event.pointerType === 'mouse' ? { x: event.screenX, y: event.screenY } : null;
    }}
    onPointerUpCapture={() => { pressed.current = null; }}
    onPointerMoveCapture={(event) => {
      const start = pressed.current;
      if (start && event.buttons & 1 && Math.hypot(event.screenX - start.x, event.screenY - start.y) > DRAG_START) void drag();
    }}
    onClickCapture={(event) => { if (dragged.current || dismissed.current) { event.preventDefault(); event.stopPropagation(); } }}
    onContextMenuCapture={(event) => { event.preventDefault(); event.stopPropagation(); if (dragging || dismissed.current) return; cancelMenuClose(); setMenuOpen(true); }}>
    <div ref={menuRef} className={`menu overlay-context-menu ${menuOpen ? 'on' : ''}`} role="menu" onPointerDown={(event) => event.stopPropagation()} onPointerEnter={cancelMenuClose} onPointerLeave={scheduleMenuClose}>
      <button type="button" role="menuitem" disabled={busy} onClick={() => finishMenuAction(() => void toggle())}><span className="menu-icon"><Icon name={recording ? 'stop' : 'mic'} size={16} /></span><span>{recording ? t('Stop dictation') : t('Start dictation')}</span></button>
      {translation !== 'off' && <button type="button" role="menuitem" disabled={busy} onClick={() => finishMenuAction(() => void translate())}><span className="menu-icon"><Icon name="text" size={16} /></span><span>{translateTo}</span></button>}
      <button type="button" role="menuitem" onClick={() => finishMenuAction(() => { api.openMain().catch((cause: unknown) => setFailed(errorMessage(cause))); })}><span className="menu-icon"><Icon name="popout" size={16} /></span><span>{t('Open Riplet')}</span></button>
      <button type="button" role="menuitemradio" aria-checked={compact} onClick={() => finishMenuAction(() => { void settings.save('compact_overlay', !compact); })}><span className="menu-icon"><Icon name="sidebar" size={16} /></span><span>{t('Compact bar')}</span><span className="menu-check">{compact && <Icon name="check" size={16} />}</span></button>
      <button type="button" role="menuitem" className="danger" onClick={() => finishMenuAction(() => { api.quit().catch((cause: unknown) => setFailed(errorMessage(cause))); })}><span className="menu-icon"><Icon name="close" size={16} /></span><span>{t('Quit Riplet')}</span></button>
    </div>
    <section className={`pill ${compact ? 'compact' : ''} ${open ? 'open' : ''} ${recording ? 'recording' : ''} ${snapshot?.prompt ? 'prompt' : ''} ${working ? 'working' : ''} ${starting ? 'starting' : ''} ${paused ? 'paused' : ''} ${done ? 'done' : ''} ${failure ? 'failed' : ''} ${upright ? 'upright' : ''} ${awake ? 'awake' : ''} ${dragging ? 'dragging' : ''} ${near && isSide(near) !== atSide ? 'turned' : ''} ${settling ? 'settling' : ''}`} style={size} aria-label={t('Dictation')}
      onPointerEnter={() => setHover(true)} onPointerMove={() => setHover(!dragging)} onPointerLeave={() => setHover(false)}>
      <div className="pill-rest" inert={open}>
        <button type="button" className="pill-rest-start" aria-label={snapshot?.review ? t('Review dictation') : recording ? t('Stop dictation') : t('Start dictation')} disabled={!desktopAvailable || busy || mode === 'waiting' || working} onClick={() => void toggle()}>
          <span className="pill-dots" aria-hidden="true">{Array.from({ length: 5 }, (_, i) => <i key={i} />)}</span>
          <span className="pill-speak" style={atSide ? { bottom: beside } : { right: beside }}><span ref={speak}><Icon name={snapshot?.review ? 'text' : recording ? 'stop' : 'mic'} size={compact ? 14 : 16} />{!atSide && !recording && (snapshot?.review ? t('Review') : t('Speak'))}</span></span>
        </button>
        {translation !== 'off' && <button type="button" className="pill-rest-translate" aria-label={translateTo} title={translateTo} disabled={!desktopAvailable || busy || mode === 'waiting' || active} onClick={() => void translate()}>{translation === 'de' ? 'De' : 'En'}</button>}
      </div>
      <div className={`pill-text ${box.height > shown ? 'more' : ''}`} style={{ height: shown, top: failure || upright ? (size.height - shown) / 2 : dock.startsWith('top') ? layout.row : layout.top, left: side }} aria-hidden="true">
        <p ref={measure} className={failure ? '' : hint ? 'pill-hint' : 'live-words'} style={{ maxWidth: textWidth, transform: `translateY(${shown - box.height}px)` }}>{copy}</p>
      </div>
      <div className="pill-row" style={upright ? { width: done ? size.width : layout.row } : { height: failure || done ? size.height : layout.row }} inert={!open}>
        {(!failure || canRetry) && <button type="button" className={`pill-record ${active ? '' : 'symbol'}`} aria-label={recording ? t('Stop') : failure ? t('Try again') : working ? t('Working') : t('Done')} disabled={busy || !(recording || failure)} onClick={() => void toggle()}><i /><Icon name={failure ? 'redo' : 'check'} size={16} /></button>}
        {recording && <button type="button" className="pill-close pill-pause" aria-label={paused ? t('Resume') : t('Pause')} disabled={busy} onClick={() => void pause()}><Icon name={paused ? 'play' : 'pause'} size={16} /></button>}
        <span className="pill-middle">
          <VoiceWave upright={upright} bars={upright ? layout.upright.bars : layout.bars} live={recording && !paused && !quiet} />
          <span key={note} className="pill-note" aria-hidden="true">{note}</span>
        </span>
        {recording && snapshot?.prompt ? <span className="pill-time pill-prompt" aria-hidden="true">{t('AI')}</span> : recording && !compact && <ElapsedTime paused={paused} />}
        {!done && <button type="button" className="pill-close pill-dismiss" aria-label={active ? t('Cancel') : t('Close')} disabled={(busy && active) || snapshot?.phase === 'inserting'} onClick={() => { if (active) void cancel(); else dismiss(); }}><Icon name="close" size={14} /></button>}
      </div>
      <span className="pill-status" role="status">{quiet ? '' : problem || (active || finished ? label : '')}</span>
    </section>
  </main>;
}
