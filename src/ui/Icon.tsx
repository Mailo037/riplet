import { useState, type CSSProperties, type ReactNode } from 'react';

// Keep joined strokes in one path so translucent colours paint each pixel once.
const panelPath = (x: number) => `M6.5 4.5h11a3 3 0 0 1 3 3v9a3 3 0 0 1-3 3h-11a3 3 0 0 1-3-3v-9a3 3 0 0 1 3-3ZM${x} 4.5v15`;

// One set: 24 grid, 1.9 line, round ends. Rules are in docs/ICONS.md.
const shapes = {
  mic: <><rect x="9" y="2" width="6" height="12" rx="3" /><path d="M5 11a7 7 0 0 0 14 0M12 18v4" /></>,
  stop: <rect x="5" y="5" width="14" height="14" rx="3" fill="currentColor" stroke="none" />,
  clock: <><circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" /></>,
  chart: <path d="M5 19v-6M12 19V5M19 19v-9" />,
  book: <path d="M12 6.5v13M3 4.5h5a4 4 0 0 1 4 3 4 4 0 0 1 4-3h5v13h-6a3 3 0 0 0-3 2 3 3 0 0 0-3-2H3z" />,
  note: <path d="M5 5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v9l-6 7H7a2 2 0 0 1-2-2zM13 21v-5a2 2 0 0 1 2-2h4M9 8h6M9 12h2" />,
  popout: <path d="M14 4h6v6M20 4l-8.5 8.5M18 14.5V17a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3V9a3 3 0 0 1 3-3h2.5" />,
  sliders: <path d="M3 7h9M18 7h3M3 17h3M12 17h9M12 7a3 3 0 1 0 6 0 3 3 0 1 0-6 0ZM6 17a3 3 0 1 0 6 0 3 3 0 1 0-6 0Z" />,
  search: <path d="M4 11a7 7 0 1 0 14 0 7 7 0 1 0-14 0ZM20 20l-4-4" />,
  copy: <><rect x="9" y="9" width="11" height="11" rx="2.5" /><path d="M5 15a1 1 0 0 1-1-1V6a2 2 0 0 1 2-2h8a1 1 0 0 1 1 1" /></>,
  play: <path d="M6.5 5.7c0-1.6 1.75-2.56 3.1-1.7l10 6.3a2 2 0 0 1 0 3.4l-10 6.3C8.25 20.86 6.5 19.9 6.5 18.3Z" fill="currentColor" stroke="none" />,
  pause: <path d="M9 6v12M15 6v12" />,
  redo: <path d="M4 12a8 8 0 1 0 3-6.2M4 4v4h4" />,
  trash: <path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13" />,
  pencil: <path d="M4 20l1-4L16 5a2 2 0 0 1 3 3L8 19z" />,
  close: <path d="M6 6l12 12M18 6L6 18" />,
  check: <path d="M5 12.5l4.5 4.5L19 7.5" />,
  download: <path d="M12 4v11M7 11l5 5 5-5M5 20h14" />,
  chevron: <path d="M7 9.5l5 5 5-5" />,
  plus: <path d="M12 5v14M5 12h14" />,
  arrow: <path d="M5 12h14M13 6l6 6-6 6" />,
  text: <path d="M5 7h14M5 12h14M5 17h8" />,
  sun: <><circle cx="12" cy="12" r="4" /><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6L7 7M17 17l1.4 1.4M5.6 18.4L7 17M17 7l1.4-1.4" /></>,
  moon: <path d="M19.5 15.5A8 8 0 0 1 8.5 4.5a8.5 8.5 0 1 0 11 11Z" />,
  monitor: <><rect x="3.5" y="4.5" width="17" height="12" rx="2" /><path d="M8 20h8M12 16.5V20" /></>,
  chip: <path d="M8.5 6h7A2.5 2.5 0 0 1 18 8.5v7a2.5 2.5 0 0 1-2.5 2.5h-7A2.5 2.5 0 0 1 6 15.5v-7A2.5 2.5 0 0 1 8.5 6ZM10 2.5V6M14 2.5V6M10 18v3.5M14 18v3.5M2.5 10H6M2.5 14H6M18 10h3.5M18 14h3.5" />,
  sidebar: <path className="icon-panel" d={panelPath(9.5)} style={{ '--collapsed-panel': `path("${panelPath(6.9)}")` } as CSSProperties} />,
  keyboard: <path d="M5.5 6h13A2.5 2.5 0 0 1 21 8.5v7a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 15.5v-7A2.5 2.5 0 0 1 5.5 6ZM7 10h.01M10.3 10h.01M13.7 10h.01M17 10h.01M8.5 14h7" />,
  backspace: <path d="M9 5.5h9A2.5 2.5 0 0 1 20.5 8v8a2.5 2.5 0 0 1-2.5 2.5H9L3 12ZM11 9.5l5 5M16 9.5l-5 5" />,
  enter: <path d="M19.5 5.5V11a3 3 0 0 1-3 3H5M9 10l-4 4 4 4" />,
  windows: <path d="M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z" fill="currentColor" stroke="none" />,
  pin: <path d="M9 3h6l-1 7 3 3v2H7v-2l3-3zM12 15v6" />,
  pinned: <path d="M9 2h6a1 1 0 0 1 .99 1.14l-.93 6.5 2.65 2.65A1 1 0 0 1 18 13v2a1 1 0 0 1-1 1h-4v5a1 1 0 0 1-2 0v-5H7a1 1 0 0 1-1-1v-2a1 1 0 0 1 .29-.71l2.65-2.65-.93-6.5A1 1 0 0 1 9 2Z" fill="currentColor" stroke="none" />,
  minimize: <path d="M6 12h12" />,
  maximize: <rect x="6" y="6" width="12" height="12" rx="1.5" />,
  restore: <><rect x="5" y="9" width="10" height="10" rx="1.5" /><path d="M9 6.5A1.5 1.5 0 0 1 10.5 5H17.5A1.5 1.5 0 0 1 19 6.5V13.5A1.5 1.5 0 0 1 17.5 15" /></>,
} satisfies Record<string, ReactNode>;

export type IconName = keyof typeof shapes;

// Same swap as in Glyph: the old icon shrinks and blurs out while the new one grows and gets sharp. Nothing turns.
// Pin and pinned are the same shape, so they only blur softly. The blur is in icon units, so it is the same at every size.
function swapStyle(old: IconName, now: IconName, size: number) {
  const same = `${old}ned` === now || `${now}ned` === old;
  return {
    '--swap-scale': same ? .8 : .42,
    '--swap-blur': `${(same ? 1.5 : 2.4) * 24 / size}px`,
  } as CSSProperties;
}

export function Icon({ name, size = 18 }: { name: IconName; size?: number }) {
  const [swap, setSwap] = useState<{ now: IconName; old: IconName | null }>({ now: name, old: null });
  if (swap.now !== name) setSwap({ now: name, old: swap.now });
  return <svg className="icon" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" style={swap.old ? swapStyle(swap.old, swap.now, size) : undefined}>
    {swap.old && <g key={`old-${swap.old}`} className="icon-out">{shapes[swap.old]}</g>}
    <g key={swap.now} className={swap.old ? 'icon-in' : undefined} onAnimationEnd={() => setSwap((last) => ({ ...last, old: null }))}>{shapes[swap.now]}</g>
  </svg>;
}
