// Draws the Riplet icon and writes every size. Run: node scripts/icons.mjs
// The mark: a flat microphone with a fine light edge for depth.
// Dark mode: silver on black. Light mode: black on white.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const themes = {
  dark: {
    tile: { face: ['#1a1a1b', '#000000'], edge: ['#5a5a5d', '#1c1c1d'] },
    mark: { face: ['#e6e6e8', '#939398'], edge: ['#ffffff', '#e8e8ea'] },
    shadow: .5,
  },
  light: {
    tile: { face: ['#ffffff', '#e6e5e1'], edge: ['#f4f3f0', '#cfcec9'] },
    mark: { face: ['#3b3b3d', '#060606'], edge: ['#8c8c90', '#3a3a3c'] },
    shadow: .22,
  },
};

const fade = (id, [from, to], x1, y1, x2, y2) => `<linearGradient id="${id}" gradientUnits="userSpaceOnUse" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}"><stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient>`;

// `line` is the holder's width. `edge` is how wide the light edge is.
const drawing = (theme, { line, edge, zoom }) => {
  const { tile, mark, shadow } = themes[theme];
  const id = (name) => `${theme}-${name}`, use = (name) => `url(#${id(name)})`;
  // The microphone, made smaller on every side by `inset`.
  const microphone = (paint, inset, opacity = 1) => `<g opacity="${opacity}"><rect x="${384 + inset}" y="${158 + inset}" width="${256 - 2 * inset}" height="${430 - 2 * inset}" rx="${128 - inset}" fill="${paint}"/><path d="M272 476A240 240 0 0 0 752 476M512 716V828" fill="none" stroke="${paint}" stroke-linecap="round" stroke-width="${line - 2 * inset}"/></g>`;
  // Thin see-through layers let the light edge melt into the flat face.
  const steps = 5;
  const layers = Array.from({ length: steps }, (_, i) => microphone(use('markFace'), edge * (i + 1) / steps, i + 1 < steps ? .4 : 1));
  return `<g class="${theme}">
  <defs>
    ${fade(id('tileFace'), tile.face, 330, 0, 694, 1024)}
    ${fade(id('tileEdge'), tile.edge, 330, 0, 694, 1024)}
    ${fade(id('markFace'), mark.face, 390, 170, 634, 850)}
    ${fade(id('markEdge'), mark.edge, 390, 170, 634, 850)}
    <filter id="${id('shadow')}" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="20"/></filter>
  </defs>
  <rect width="1024" height="1024" rx="230" fill="${use('tileEdge')}"/>
  <rect x="7" y="7" width="1010" height="1010" rx="223" fill="${use('tileFace')}"/>
  <g transform="translate(512 512) scale(${zoom}) translate(-512 -512)">
    <g filter="${use('shadow')}" transform="translate(0 18)">${microphone('#000', 0, shadow)}</g>
    ${microphone(use('markEdge'), 0)}
    ${layers.join('\n    ')}
  </g>
</g>`;
};
const svg = (content) => `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
${content}
</svg>
`;
const large = { line: 76, edge: 12, zoom: 1 };
// Small sizes get a thicker holder and fill more of the tile.
const small = { line: 92, edge: 8, zoom: 1.12 };

const out = 'src-tauri/icons';
const temp = mkdtempSync(join(tmpdir(), 'riplet-icons-'));
function png(size, theme = 'dark') {
  const source = join(temp, `${size}.svg`);
  writeFileSync(source, svg(drawing(theme, size <= 32 ? small : large)));
  execFileSync(process.execPath, ['node_modules/@tauri-apps/cli/tauri.js', 'icon', source, '-o', temp, '-p', String(size)], { stdio: 'pipe' });
  return readFileSync(join(temp, `${size}x${size}.png`));
}
try {
  writeFileSync(`${out}/icon.svg`, svg(drawing('dark', large)));
  // One file for the interface; it picks the version that fits light or dark mode.
  const pick = '<style>.dark{display:none}@media (prefers-color-scheme:dark){.dark{display:inline}.light{display:none}}</style>';
  writeFileSync('public/icon.svg', svg([pick, drawing('light', small), drawing('dark', small)].join('\n')));
  // The running window swaps between these (title and taskbar icon).
  for (const theme of ['light', 'dark']) for (const size of [32, 64]) writeFileSync(`${out}/${theme}-${size}.png`, png(size, theme));
  writeFileSync(`${out}/32x32.png`, png(32));
  writeFileSync(`${out}/128x128.png`, png(128));
  writeFileSync(`${out}/icon.png`, png(512));

  // 32 comes first because Tauri uses the first entry as the window icon.
  const sizes = [32, 16, 24, 48, 64, 128, 256];
  const images = sizes.map((size) => png(size));
  const header = Buffer.alloc(6 + 16 * sizes.length);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(sizes.length, 4);
  let offset = header.length;
  sizes.forEach((size, i) => {
    const at = 6 + 16 * i;
    header[at] = header[at + 1] = size % 256;
    header.writeUInt16LE(1, at + 4);
    header.writeUInt16LE(32, at + 6);
    header.writeUInt32LE(images[i].length, at + 8);
    header.writeUInt32LE(offset, at + 12);
    offset += images[i].length;
  });
  writeFileSync(`${out}/icon.ico`, Buffer.concat([header, ...images]));
} finally { rmSync(temp, { recursive: true, force: true }); }
