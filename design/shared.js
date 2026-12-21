// Sample data and behaviour used by the design drafts. Nothing here touches the real app.
const P = {
  mic: '<rect x="9" y="2" width="6" height="12" rx="3"/><path d="M5 11a7 7 0 0 0 14 0M12 18v4"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
  book: '<path d="M12 7v13M3 5h5a4 4 0 0 1 4 3 4 4 0 0 1 4-3h5v13h-6a3 3 0 0 0-3 2 3 3 0 0 0-3-2H3z"/>',
  gear: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',
  search: '<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/>',
  copy: '<rect x="9" y="9" width="11" height="11" rx="2.5"/><path d="M5 15a1 1 0 0 1-1-1V6a2 2 0 0 1 2-2h8a1 1 0 0 1 1 1"/>',
  play: '<path d="M8 5.5v13l10-6.5z" fill="currentColor"/>',
  pause: '<path d="M9 6v12M15 6v12"/>',
  redo: '<path d="M4 12a8 8 0 1 0 3-6.2M4 4v4h4"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>',
  x: '<path d="M6 6l12 12M18 6L6 18"/>',
  stop: '<rect x="7" y="7" width="10" height="10" rx="2" fill="currentColor"/>',
  check: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  down: '<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>',
  chev: '<path d="M7 10l5 5 5-5"/>',
  min: '<path d="M6 12h12"/>',
  max: '<rect x="6" y="6" width="12" height="12" rx="1.5"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6L7 7M17 17l1.4 1.4M5.6 18.4L7 17M17 7l1.4-1.4"/>',
  moon: '<path d="M20 14.5A8.5 8.5 0 0 1 9.5 4 8.5 8.5 0 1 0 20 14.5z"/>',
  side: '<rect x="3.5" y="4.5" width="17" height="15" rx="3"/><path d="M9.5 4.5v15"/>',
  arrow: '<path d="M5 12h14M13 6l6 6-6 6"/>',
  chip: '<rect x="6" y="6" width="12" height="12" rx="2.5"/><path d="M10 2.5V6M14 2.5V6M10 18v3.5M14 18v3.5M2.5 10H6M2.5 14H6M18 10h3.5M18 14h3.5"/>',
};
const ic = (n, s = 18) => `<svg width="${s}" height="${s}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${P[n]}</svg>`;
const esc = (t) => String(t).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
const url = new URLSearchParams(location.search);
const S = {
  page: url.get('page') || 'home', theme: url.get('theme') || 'light', mode: url.get('mode') || 'idle', section: url.get('section') || 'recording',
  query: '', sel: 1, raw: false, playing: 0, copied: 0, ask: 0, next: 20, side: true, lang: 'Auto detect', key: 'Ctrl+Win', dev: 'System default',
  entries: [
    { id: 1, day: 'Today', time: '14:32', len: '0:18', text: 'Hi Lena, the new build is ready. I moved the settings into one window and the overlay now stays on the right screen. Could you test it before Friday?', raw: 'hi lena um the new build is ready i moved the settings into one window and the overlay now stays on the the right screen could you test it before friday' },
    { id: 2, day: 'Today', time: '11:05', len: '0:09', text: 'Remind me to send the invoice for November and ask about the open payment.', raw: 'remind me to send the invoice for november and uh ask about the open payment' },
    { id: 3, day: 'Today', time: '09:48', len: '0:24', text: 'Meeting notes: we keep both models, the small one is the default. Downloads start only when someone clicks the button. Next call is on Tuesday at ten.', raw: 'meeting notes we keep both models the small one is the default downloads start only when someone clicks the button next call is on tuesday at ten' },
    { id: 4, day: 'Yesterday', time: '18:20', len: '0:12', text: 'Thanks for the quick reply. I’ll take a look tomorrow morning and get back to you.', raw: 'thanks for the quick reply i’ll take a look tomorrow morning and get back to you' },
    { id: 5, day: 'Yesterday', time: '15:02', len: '0:15', text: 'The shortcut should also work when a full screen game is running, but without stealing the focus.', raw: 'the shortcut should also work when a full screen game is running but without stealing the focus' },
  ],
  words: [{ id: 11, a: 'rip let', b: 'Riplet' }, { id: 12, a: 'tori', b: 'Tauri' }, { id: 13, a: 'nemo speech', b: 'NeMo-Speech' }],
  models: [
    { id: 'nemo', kind: 'Speech recognition', name: 'Nemotron 3.5 ASR', size: '742 MB', state: 'use' },
    { id: 'qwen', kind: 'Text cleanup', name: 'Qwen3.5 4B', size: '2.74 GB', state: 'get' },
  ],
};
const count = (l) => l.reduce((n, e) => n + e.text.split(/\s+/).length, 0);
const today = () => S.entries.filter((e) => e.day === 'Today');
const found = () => S.entries.filter((e) => e.text.toLowerCase().includes(S.query.toLowerCase()));
const groups = (list) => [...new Set(list.map((e) => e.day))].map((d) => [d, list.filter((e) => e.day === d)]);
const wave = (n = 28) => `<span class="wave" aria-hidden="true">${Array.from({ length: n }, (_, i) => `<i style="--h:${(.25 + .75 * Math.abs(Math.sin(i * 1.7) * Math.cos(i * .6))).toFixed(2)};animation-delay:${-i * 93}ms"></i>`).join('')}</span>`;
const choice = (id, list) => `<span class="select"><select id="${id}" data-set="${id}">${list.map((o) => `<option ${S[id] === o ? 'selected' : ''}>${o}</option>`).join('')}</select>${ic('chev', 16)}</span>`;
let timer;
const act = {
  page: (v) => { S.page = v; S.ask = 0; },
  section: (v) => { S.section = v; },
  theme: (v) => { S.theme = v || (S.theme === 'dark' ? 'light' : 'dark'); },
  side: () => { S.side = !S.side; },
  sel: (v) => { S.sel = +v; S.raw = false; S.ask = 0; },
  raw: () => { S.raw = !S.raw; },
  rec: () => {
    clearTimeout(timer);
    if (S.mode !== 'rec') { S.mode = 'rec'; return; }
    S.mode = 'work';
    timer = setTimeout(() => {
      const id = S.next++;
      S.entries.unshift({ id, day: 'Today', time: new Date().toTimeString().slice(0, 5), len: '0:06', text: 'This is a new sample dictation.', raw: 'this is uh a new sample dictation' });
      S.sel = id; S.mode = 'idle'; draw();
    }, 1200);
  },
  redo: () => { S.mode = 'work'; clearTimeout(timer); timer = setTimeout(() => { S.mode = 'idle'; draw(); }, 1200); },
  cancel: () => { clearTimeout(timer); S.mode = 'idle'; },
  copy: (v) => {
    const e = S.entries.find((x) => x.id === +v);
    navigator.clipboard?.writeText(S.raw ? e.raw : e.text).catch(() => {});
    S.copied = +v; setTimeout(() => { S.copied = 0; draw(); }, 1200);
  },
  play: (v) => { S.playing = S.playing === +v ? 0 : +v; },
  ask: (v) => { S.ask = S.ask === +v ? 0 : +v; },
  del: (v) => {
    S.entries = S.entries.filter((e) => e.id !== +v); S.words = S.words.filter((e) => e.id !== +v);
    S.ask = 0; if (S.sel === +v) S.sel = S.entries[0]?.id;
  },
  get: (v) => { const m = S.models.find((x) => x.id === v); m.state = 'load'; setTimeout(() => { m.state = 'use'; draw(); }, 1500); },
};
function draw() {
  const root = document.documentElement, f = document.activeElement, id = f?.id, at = f?.selectionStart;
  const scroll = document.querySelector('.scroll')?.scrollTop;
  root.style.colorScheme = S.theme; root.dataset.theme = S.theme;
  document.getElementById('app').innerHTML = view();
  if (scroll) document.querySelector('.scroll').scrollTop = scroll;
  if (id) { const n = document.getElementById(id); n?.focus(); if (at != null && n?.setSelectionRange) n.setSelectionRange(at, at); }
}
document.addEventListener('click', (e) => { const b = e.target.closest('[data-do]'); if (!b) return; const [n, v] = b.dataset.do.split(':'); act[n](v); draw(); });
document.addEventListener('input', (e) => { if (e.target.id === 'q') { S.query = e.target.value; draw(); } });
document.addEventListener('change', (e) => { if (e.target.dataset.set) { S[e.target.dataset.set] = e.target.value; draw(); } });
document.addEventListener('submit', (e) => {
  e.preventDefault();
  const [a, b] = new FormData(e.target).values();
  if (a.trim() && b.trim()) { S.words.unshift({ id: S.next++, a: a.trim(), b: b.trim() }); draw(); }
});
