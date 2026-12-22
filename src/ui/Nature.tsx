import type { CSSProperties, ReactNode } from 'react';
import { t } from '../i18n';

// Drawn nature for the Insights page. Every shape comes from a seed, so a day keeps its tree.
// Colours live in insights.css.
function random(seed: string) {
  let state = 2166136261;
  for (const letter of seed) state = Math.imul(state ^ letter.charCodeAt(0), 16777619);
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const f = (value: number) => value.toFixed(1);

/** A spruce, 100 wide and 240 tall, standing on its lower edge. */
export function Spruce({ seed, style }: { seed: string; style?: CSSProperties }) {
  const next = random(seed);
  const tiers = 8 + Math.floor(next() * 3);
  const tips: string[] = [];
  const half = (side: 1 | -1) => {
    let path = 'M50 2';
    let above = 2;
    for (let i = 1; i <= tiers; i++) {
      const t = i / tiers;
      const y = 6 + t ** 1.08 * 210;
      const reach = (4 + 40 * t ** 0.85) * (0.8 + next() * 0.32);
      const at = (part: number) => f(50 + side * reach * part);
      const droop = y + 3 + t * 6;
      path += `Q${at(0.34)} ${f(above + (y - above) * 0.62)} ${at(1)} ${f(droop)}`;
      path += `L${at(0.78)} ${f(y + 1)}L${at(0.68)} ${f(y + 6 + t * 3)}L${at(0.5)} ${f(y)}L${at(0.36)} ${f(y + 4 + t * 2)}L${at(0.24)} ${f(y - 2)}`;
      if (side < 0 && i > 1) tips.push(`M${at(0.16)} ${f(y - 9 - t * 4)}Q${at(0.45)} ${f(y - 6)} ${at(0.82)} ${f(droop - 3)}`);
      above = y - 4;
    }
    return `${path}L50 ${f(above + 6)}Z`;
  };
  return <svg className="spruce" viewBox="0 0 100 240" style={style} aria-hidden="true">
    <path className="trunk" d="M46 200h8l2 40H44Z" />
    <path className="tree-light" d={half(-1)} />
    <path className="tree-dark" d={half(1)} />
    <path className="tree-line" d={tips.join('')} />
  </svg>;
}

/** A tuft of grass for a day without words. */
export function Grass({ seed }: { seed: string }) {
  const next = random(seed);
  const blades = Array.from({ length: 4 }, (_, i) => {
    const x = 7 + i * 3.4;
    return `M${f(x)} 16Q${f(x + (next() - 0.5) * 3)} ${f(9 - next() * 3)} ${f(x + (i - 1.5) * 2.6)} ${f(3 + next() * 5)}`;
  });
  return <svg className="grass" viewBox="0 0 24 16" aria-hidden="true"><path d={blades.join('')} /></svg>;
}

const ridge = (x: number, base: number, size: number, shift: number) =>
  base + Math.sin(x / 130 + shift) * size + Math.sin(x / 47 + shift * 2) * size * 0.35;

function hill(seed: string, base: number, size: number, shift: number, tree: number) {
  const next = random(seed);
  let path = `M-20 360L-20 ${f(ridge(-20, base, size, shift))}`;
  for (let x = -20; x < 1240;) {
    const width = tree * (0.34 + next() * 0.3);
    const height = tree * (0.55 + next() * 0.75);
    const foot = ridge(x + width, base, size, shift);
    path += `L${f(x + width * 0.3)} ${f(foot - height * 0.42)}L${f(x + width * 0.24)} ${f(foot - height * 0.46)}L${f(x + width / 2)} ${f(foot - height)}`
      + `L${f(x + width * 0.76)} ${f(foot - height * 0.46)}L${f(x + width * 0.7)} ${f(foot - height * 0.42)}L${f(x + width)} ${f(foot)}`;
    x += width + next() * tree * 0.12;
  }
  return `${path}L1240 360Z`;
}

const mountains = `M-20 360${Array.from({ length: 64 }, (_, i) => `L${i * 20 - 20} ${f(ridge(i * 20, 168, 24, 0.6))}`).join('')}V360Z`;
const farTrees = hill('far', 208, 17, 2.4, 20);
const nearTrees = hill('near', 256, 13, 4.4, 38);
const ground = `M-20 360${Array.from({ length: 64 }, (_, i) => `L${i * 20 - 20} ${f(ridge(i * 20, 303, 3, 1))}`).join('')}V360Z`;

/** Sky, misty hills and the ground. Children stand in front. */
export function Landscape({ children }: { children?: ReactNode }) {
  return <>
    <div className="scene" aria-hidden="true">
      <div className="scene-sun" />
      <div className="scene-stars" />
      <svg className="scene-birds" viewBox="0 0 80 30"><path d="M4 14q6-7 11 0q5-7 11 0M34 7q5-6 9 0q4-6 9 0M52 22q4-5 7 0q3-5 7 0" /></svg>
      <svg className="scene-hills" viewBox="0 0 1200 340" preserveAspectRatio="xMidYMax slice"><path className="hill-far" d={mountains} /><path className="hill-mid" d={farTrees} /></svg>
      <div className="mist" />
      <svg className="scene-hills" viewBox="0 0 1200 340" preserveAspectRatio="xMidYMax slice"><path className="hill-near" d={nearTrees} /></svg>
      <div className="mist low" />
      <svg className="scene-hills" viewBox="0 0 1200 340" preserveAspectRatio="xMidYMax slice"><path className="hill-ground" d={ground} /></svg>
    </div>
    {children}
    <div className="fireflies" aria-hidden="true">{Array.from({ length: 9 }, (_, i) => <i key={i} />)}</div>
  </>;
}

const LEAF = 'M0 0C6-11 22-14 34-3C24 7 8 8 0 0Z';

/** One leaf for every day of the streak, up to 12. The newest is orange once today counts. */
export function StreakPlant({ days, today }: { days: number; today: boolean }) {
  const leaves = Math.min(days, 12);
  const top = 112 - (leaves ? 22 + leaves * 6.4 : 0);
  const stemX = (y: number) => 120 + Math.sin((112 - y) / 24) * 5;
  let stem = 'M120 114';
  for (let y = 112; y >= top; y -= 4) stem += `L${f(stemX(y))} ${y}`;
  return <div className="drawing streak" aria-hidden="true">
    <svg className={leaves ? 'plant' : ''} viewBox="0 0 240 132">{leaves ? <>
      <path className="stem" d={stem} />
      {Array.from({ length: leaves }, (_, i) => {
        const last = i === leaves - 1;
        const y = last ? top : 100 - i * 6.6;
        const left = i % 2 === 1;
        const size = last ? 0.9 : 1.5 - i * 0.055;
        const turn = last ? -78 : -14 - i * 3;
        return <g key={i} transform={`translate(${f(stemX(y))} ${y}) scale(${left && !last ? -size : size} ${size}) rotate(${turn})`}>
          <g className="leaf-grow" style={{ animationDelay: `${120 + i * 45}ms` }}><path className={last && today ? 'leaf new' : 'leaf'} d={LEAF} /><path className="vein" d="M3-.5Q16-5 28-3" /></g>
        </g>;
      })}
    </> : <><path className="seed" d="M112 116C112 106 128 106 128 116C128 124 112 124 112 116Z" /><path className="stem" d="M120 109q-1-6 4-9" /></>}</svg>
    <svg viewBox="0 0 240 132"><path className="soil" d="M52 120Q84 108 120 110T188 120Q196 126 178 127H62Q44 126 52 120Z" /></svg>
  </div>;
}

/** A rising sun with one ray for every hour, from 5 in the morning on the left. */
export function SunRays({ hours, peak }: { hours: number[]; peak: (hour: number) => boolean }) {
  const most = Math.max(1, ...hours);
  return <svg className="drawing" viewBox="0 0 240 132" aria-hidden="true">
    {hours.map((_, i) => {
      const hour = (i + 5) % 24;
      const count = hours[hour];
      const angle = Math.PI * (1 - (i + 0.5) / 24);
      const from = 42;
      const to = from + (count ? 8 + (count / most) * 52 : 0.1);
      const point = (radius: number) => `${f(120 + Math.cos(angle) * radius)} ${f(116 - Math.sin(angle) * radius)}`;
      return <g key={hour} data-tooltip={`${String(hour).padStart(2, '0')}:00 · ${t('{count} dictations', { count })}`}>
        <path className="ray-hit" d={`M${point(from)}L${point(104)}`} />
        <path className={`ray ${count ? peak(hour) ? 'peak' : 'some' : ''}`} d={`M${point(from)}L${point(to)}`} />
      </g>;
    })}
    <path className="sun" d="M88 116a32 32 0 0 1 64 0Z" />
    <path className="soil" d="M8 121Q60 111 120 114T232 121Q236 126 224 127H16Q4 126 8 121Z" />
  </svg>;
}

/** A twig that lets go of the words Riplet tidied away. */
export function FallingLeaves({ words }: { words: [string, number][] }) {
  return <div className="drawing leaves">
    <svg className="twig" viewBox="0 0 240 40" aria-hidden="true"><path d="M-4 9Q60 22 124 13T226 20M58 16q12 9 26 9M150 13q10-9 22-9" /><g className="twig-leaves"><path d={LEAF} transform="translate(224 20) rotate(14) scale(.5)" /><path d={LEAF} transform="translate(172 4) rotate(4) scale(.5)" /><path d={LEAF} transform="translate(84 25) rotate(20) scale(.5)" /></g></svg>
    {words.map(([word, count]) => <span key={word} className="word-leaf" data-tooltip={`${word} · ${t('{count} times', { count })}`}>
      <svg viewBox="0 0 100 44" preserveAspectRatio="none" aria-hidden="true"><path d="M2 24C14 2 60-4 98 18C84 42 30 50 2 24Z" /><path className="vein" d="M2 24Q46 14 92 19" /></svg>
      <b>{word}</b>
    </span>)}
  </div>;
}

/** A flat stone. Its width is set outside. */
export function Stone({ seed }: { seed: string }) {
  const next = random(seed);
  const a = 6 + next() * 8;
  const b = 4 + next() * 8;
  return <svg className="stone" viewBox="0 0 100 40" preserveAspectRatio="none" aria-hidden="true">
    <path d={`M2 24C2 ${f(a)} 22 ${f(b - 3)} 48 ${f(b - 2)}S98 ${f(a)} 98 23S78 39 50 39S2 38 2 24Z`} />
    <path className="stone-shade" d="M2 24C10 33 32 33 54 32S92 28 98 22C99 34 78 39 50 39S2 38 2 24Z" />
    <path className="stone-light" d={`M14 ${f(a + 5)}Q28 ${f(b + 1)} 52 ${f(b + 2)}`} />
  </svg>;
}

/** A lily pad behind a word, with a flower on the most used one. */
export function LilyPad({ flower }: { flower: boolean }) {
  return <>
    <svg className="lily-leaf" viewBox="0 0 100 44" preserveAspectRatio="none" aria-hidden="true">
      <path d="M78 6C64-1 26-2 9 9C-4 19 4 37 30 42C62 47 98 38 98 22C98 18 96 15 93 12L70 17Z" />
      <path className="vein" d="M68 18L20 12M66 20L12 27M68 22L44 38M72 21L84 33" />
    </svg>
    {flower && <svg className="lily" viewBox="0 0 40 30" aria-hidden="true"><path className="petal back" d="M20 24C8 18 10 6 14 3C18 7 20 14 20 24C20 14 22 7 26 3C30 6 32 18 20 24Z" /><path className="petal" d="M20 25C9 26 3 18 2 12C10 12 17 17 20 25C23 17 30 12 38 12C37 18 31 26 20 25ZM20 25C14 18 16 8 20 5C24 8 26 18 20 25Z" /><circle cx="20" cy="22" r="3" /></svg>}
  </>;
}
