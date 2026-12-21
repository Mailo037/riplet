// Render the real React icons into a portable review sheet. Run from the project root.
import { readFileSync, writeFileSync } from 'node:fs';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { runnerImport } from 'vite';

const { module: { Icon } } = await runnerImport('./src/ui/Icon.tsx');
const { module: { iconCatalog } } = await runnerImport('./src/ui/iconCatalog.ts');
const read = path => readFileSync(path, 'utf8').replaceAll('\r\n', '\n');
const font = 'node_modules/@fontsource-variable/figtree';
const groups = new Map();
for (const [name, { group, use, sizes }] of Object.entries(iconCatalog)) {
  const label = sizes.length ? name : `${name} · reserve`;
  const button = createElement('button', {
    type: 'button', 'data-name': name, 'data-use': use, 'data-sizes': sizes.join(' · '),
    'aria-pressed': name === 'mic',
  }, createElement(Icon, { name, size: 24 }), createElement('span', null, label));
  if (!groups.has(group)) groups.set(group, []);
  groups.get(group).push(button);
}
const sheet = Array.from(groups, ([group, buttons]) => renderToStaticMarkup(
  createElement('section', null, createElement('h2', null, group), ...buttons)
)).join('\n');

const html = read('scripts/icon-catalog.html')
  .replace('/* tokens */', () => read('src/tokens.css'))
  .replace('/* license */', () => `/* ${read(font + '/LICENSE')} */`)
  .replace('FONT_DATA', readFileSync(font + '/files/figtree-latin-wght-normal.woff2').toString('base64'))
  .replace('<!-- icons -->', () => sheet);
const output = 'docs/riplet-icons.html';
if (process.argv.includes('--check')) {
  if (read(output) !== html) throw new Error('Icon sheet is out of date. Run npm run icons:catalog.');
} else {
  writeFileSync(output, html);
}
console.log(`${Object.keys(iconCatalog).length} Riplet icons in ${output}`);
