import { useCallback, useEffect, useMemo, useState, type CSSProperties } from 'react';
import { demoInsightsHistory } from '../demoData';
import type { Dictation } from '../hooks';
import { locale, t, type Text } from '../i18n';
import { api, desktopAvailable, errorMessage, type HistoryEntry } from '../ipc';
import { languageLabel } from '../languages';
import { Button, Notice, Segments } from '../ui/base';
import { FallingLeaves, Grass, Landscape, LilyPad, Spruce, Stone, StreakPlant, SunRays } from '../ui/Nature';
import './insights.css';

type Range = '7d' | '30d' | 'all';

const DAY_MS = 86_400_000;
const DAY_PARTS: { label: Text; has: (hour: number) => boolean }[] = [
  { label: 'Mostly in the morning', has: (hour: number) => hour >= 5 && hour < 12 },
  { label: 'Mostly in the afternoon', has: (hour: number) => hour >= 12 && hour < 18 },
  { label: 'Mostly in the evening', has: (hour: number) => hour >= 18 && hour < 23 },
  { label: 'Mostly at night', has: (hour: number) => hour >= 23 || hour < 5 },
];
const STOP_WORDS = new Set([
  'the', 'and', 'for', 'that', 'with', 'this', 'you', 'your', 'are', 'from', 'have', 'not', 'but', 'can', 'will', 'all', 'just', 'into', 'our', 'was', 'out', 'make', 'sure', 'also', 'let',
  'und', 'der', 'die', 'das', 'den', 'dem', 'ein', 'eine', 'einen', 'ist', 'sind', 'nicht', 'auch', 'mit', 'für', 'auf', 'von', 'wie', 'wir', 'ich', 'du', 'sie', 'es', 'noch', 'dass', 'bei', 'mal', 'so', 'zu',
]);

function dayKey(date: Date) {
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;
}

// Chinese and Japanese don't put spaces between words.
const unspaced = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u;
const segmenter = new Intl.Segmenter(undefined, { granularity: 'word' });
const segments = (text: string) => [...segmenter.segment(text)].filter((part) => part.isWordLike).map((part) => part.segment);

function wordsOf(text: string): string[] {
  const lower = text.toLowerCase();
  // Combining marks (\p{M}) belong to the word, for example in Hindi.
  return unspaced.test(lower) ? segments(lower) : lower.match(/[\p{L}\p{M}\p{N}'-]+/gu) ?? [];
}

function countWords(text: string): number {
  if (unspaced.test(text)) return segments(text).length;
  const trimmed = text.trim();
  return trimmed ? trimmed.split(/\s+/).length : 0;
}

export function InsightsPage({
  dictation,
  onSearchHistory,
}: {
  dictation: Dictation;
  onSearchHistory: (word: string) => void;
}) {
  const [range, setRange] = useState<Range>('30d');
  const [entries, setEntries] = useState<HistoryEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const phase = dictation.snapshot?.phase;
  const settled = !phase || ['idle', 'completed', 'cancelled', 'error'].includes(phase);

  const load = useCallback(() => {
    if (!desktopAvailable) return;
    api.listHistory('', 0, 1000)
      .then(setEntries)
      .catch((cause: unknown) => setError(t('Could not load insights: {reason}', { reason: errorMessage(cause) })));
  }, []);

  useEffect(() => { if (settled) load(); }, [settled, load]);
  useEffect(() => {
    if (!desktopAvailable) return;
    let active = true;
    let stop = () => {};
    api.onHistoryChange(() => { if (active) load(); }).then((off) => { if (active) stop = off; else off(); }).catch(() => {});
    return () => { active = false; stop(); };
  }, [load]);

  const allEntries = entries ?? (desktopAvailable ? [] : demoInsightsHistory);

  const data = useMemo(() => {
    const today = new Date();
    today.setHours(0, 0, 0, 0);
    const cutoff = range === '7d' ? today.getTime() - 6 * DAY_MS : range === '30d' ? today.getTime() - 29 * DAY_MS : 0;

    const filtered = allEntries.filter((entry) => {
      if (!cutoff) return true;
      const t = Date.parse(entry.created_at);
      return Number.isFinite(t) && t >= cutoff;
    });

    // Streak always comes from full local history so it stays consistent across range filters.
    const allByDay = new Map<string, number>();
    for (const entry of allEntries) {
      const d = new Date(entry.created_at);
      if (!Number.isNaN(d.getTime())) {
        const key = dayKey(d);
        allByDay.set(key, (allByDay.get(key) ?? 0) + countWords(entry.final_text || entry.raw_transcript || ''));
      }
    }
    const todayKey = dayKey(today);
    const hasToday = (allByDay.get(todayKey) ?? 0) > 0;
    let streak = 0;
    const cursor = new Date(today);
    if (!hasToday) cursor.setDate(cursor.getDate() - 1);
    while ((allByDay.get(dayKey(cursor)) ?? 0) > 0) {
      streak++;
      cursor.setDate(cursor.getDate() - 1);
    }
    const activeAllDates = [...allByDay.entries()].filter(([, w]) => w > 0).map(([k]) => k).sort();
    let bestStreak = 0;
    let run = 0;
    let prev = -Infinity;
    for (const key of activeAllDates) {
      const [y, m, d] = key.split('-').map(Number);
      const t = new Date(y, m - 1, d).getTime();
      run = Math.round((t - prev) / DAY_MS) === 1 ? run + 1 : 1;
      if (run > bestStreak) bestStreak = run;
      prev = t;
    }

    // Period metrics (100% directly measured from filtered entries)
    let words = 0;
    let totalEditsRemoved = 0;
    const activeDaysSet = new Set<string>();
    const periodByDay = new Map<string, { words: number; count: number }>();
    const langCounts = new Map<string, number>();
    const wordFreq = new Map<string, number>();
    const removedFreq = new Map<string, number>();
    const hours = Array<number>(24).fill(0);

    for (const entry of filtered) {
      const clean = entry.final_text || entry.raw_transcript || '';
      const w = countWords(clean);
      words += w;

      const lang = languageLabel(entry.language);
      langCounts.set(lang, (langCounts.get(lang) ?? 0) + 1);

      if (entry.final_text && entry.raw_transcript && entry.final_text.trim() !== entry.raw_transcript.trim()) {
        const finalBag = new Map<string, number>();
        for (const token of wordsOf(entry.final_text)) finalBag.set(token, (finalBag.get(token) ?? 0) + 1);
        for (const token of wordsOf(entry.raw_transcript)) {
          const left = finalBag.get(token) ?? 0;
          if (left > 0) finalBag.set(token, left - 1);
          else if (token.length >= 2) {
            totalEditsRemoved++;
            removedFreq.set(token, (removedFreq.get(token) ?? 0) + 1);
          }
        }
      }

      for (const token of wordsOf(clean)) {
        if (token.length >= 3 && !STOP_WORDS.has(token)) {
          wordFreq.set(token, (wordFreq.get(token) ?? 0) + 1);
        }
      }

      const d = new Date(entry.created_at);
      if (!Number.isNaN(d.getTime())) {
        const key = dayKey(d);
        activeDaysSet.add(key);
        const existing = periodByDay.get(key) ?? { words: 0, count: 0 };
        existing.words += w;
        existing.count += 1;
        periodByDay.set(key, existing);

        hours[d.getHours()]++;
      }
    }

    // One tree per day for 7 and 30 days, one per week for the last 12 weeks otherwise.
    const trees: { key: string; name: string; axis: string; tip: string; words: number }[] = [];
    if (range === '7d' || range === '30d') {
      const span = range === '7d' ? 7 : 30;
      for (let i = span - 1; i >= 0; i--) {
        const d = new Date(today);
        d.setDate(today.getDate() - i);
        const key = dayKey(d);
        const bucket = periodByDay.get(key) ?? { words: 0, count: 0 };
        const axis = range === '7d'
          ? new Intl.DateTimeFormat(locale(), { weekday: 'short' }).format(d)
          : i === 0 || i === span - 1 || i === 10 || i === 20
            ? new Intl.DateTimeFormat(locale(), { month: 'short', day: 'numeric' }).format(d)
            : '';
        const tipDate = new Intl.DateTimeFormat(locale(), { weekday: 'short', month: 'short', day: 'numeric' }).format(d);
        trees.push({
          key,
          name: tipDate,
          axis,
          tip: `${tipDate} · ${t('{count} words', { count: bucket.words })} · ${t('{count} dictations', { count: bucket.count })}`,
          words: bucket.words,
        });
      }
    } else {
      const weeks = 12;
      for (let w = weeks - 1; w >= 0; w--) {
        const end = new Date(today);
        end.setDate(today.getDate() - w * 7);
        const start = new Date(end);
        start.setDate(end.getDate() - 6);
        let wWords = 0;
        let wCount = 0;
        for (let d = 0; d < 7; d++) {
          const cur = new Date(start);
          cur.setDate(start.getDate() + d);
          const bucket = periodByDay.get(dayKey(cur));
          if (bucket) { wWords += bucket.words; wCount += bucket.count; }
        }
        const axis = w === 0 || w === weeks - 1 || w % 3 === 0
          ? new Intl.DateTimeFormat(locale(), { month: 'short', day: 'numeric' }).format(start)
          : '';
        const rangeLabel = `${new Intl.DateTimeFormat(locale(), { month: 'short', day: 'numeric' }).format(start)}–${new Intl.DateTimeFormat(locale(), { month: 'short', day: 'numeric' }).format(end)}`;
        trees.push({
          key: dayKey(start),
          name: rangeLabel,
          axis,
          tip: `${rangeLabel} · ${t('{count} words', { count: wWords })} · ${t('{count} dictations', { count: wCount })}`,
          words: wWords,
        });
      }
    }

    const best = trees.reduce((top, tree) => (tree.words > top.words ? tree : top), trees[0]);
    const sessions = filtered.length;
    // Shares are whole numbers. Everything after the first three counts as one stone. The biggest stone lies at the bottom.
    const byLanguage = [...langCounts.entries()].sort((x, y) => y[1] - x[1]);
    const shown = byLanguage.length > 4 ? byLanguage.slice(0, 3) : byLanguage;
    const rest = byLanguage.slice(shown.length).reduce((sum, [, count]) => sum + count, 0);
    const languages = [...shown, ...(rest ? [[t('Others'), rest] as [string, number]] : [])]
      .sort((x, y) => y[1] - x[1])
      .map(([label, count]) => ({ label, count, pct: sessions ? Math.round((count / sessions) * 100) : 0 }));
    const topWords = [...wordFreq.entries()].sort((x, y) => y[1] - x[1]).slice(0, 8);
    const topRemoved = [...removedFreq.entries()].sort((x, y) => y[1] - x[1]).slice(0, 4);
    const peak = DAY_PARTS
      .map((part) => ({ ...part, count: hours.reduce((sum, count, hour) => sum + (part.has(hour) ? count : 0), 0) }))
      .reduce((top, part) => (part.count > top.count ? part : top));

    return { words, sessions, totalEditsRemoved, activeDays: activeDaysSet.size, streak, hasToday, bestStreak, trees, best, todayKey, languages, topWords, topRemoved, hours, peak };
  }, [allEntries, range, locale()]);

  const loadedEmpty = desktopAvailable && entries !== null && allEntries.length === 0;
  const mostUsed = data.topWords[0]?.[1] ?? 1;

  return (
    <div className="insights">
      <div className="page-heading insights-heading">
        <h1>{t('Insights')}</h1>
        <Segments
          label={t('Time range')}
          value={range}
          onChange={setRange}
          options={[
            { value: '7d', label: t('{count} days', { count: 7 }) },
            { value: '30d', label: t('{count} days', { count: 30 }) },
            { value: 'all', label: t('All time') },
          ]}
        />
      </div>

      <Notice danger message={error} />

      {loadedEmpty ? (
        <section className="forest forest-empty">
          <Landscape>
            <div className="forest-text">
              <h2>{t('Your forest starts with one word')}</h2>
              <p>{t('Every day you speak grows a tree.')}</p>
              <Button kind="main" icon="mic" onClick={() => void dictation.toggle()} disabled={dictation.busy}>{t('Start dictation')}</Button>
            </div>
          </Landscape>
        </section>
      ) : (
        <>
          <section className="forest" role="group" aria-label={t('Words over time')}>
            <Landscape>
              <div className="forest-text">
                <h2>{t('{count} words', { count: data.words })}</h2>
                <p>{data.sessions ? `${t('{count} dictations', { count: data.sessions })} ${t('on {count} days', { count: data.activeDays })} · ${range === 'all' ? t('one tree a week') : t('one tree a day')}` : t('Nothing here yet. Speak to grow a tree.')}</p>
              </div>
              {data.best.words > 0 && <div className="forest-best"><span>{range === 'all' ? t('Best week') : t('Best day')}</span><b>{data.best.name}</b><span>{t('{count} words', { count: data.best.words })}</span></div>}
              <div key={range} className={`trees trees-${range}`} role="img" aria-label={`${range === 'all' ? t('one tree a week') : t('one tree a day')}. ${data.trees.filter((tree) => tree.words > 0).map((tree) => tree.tip).join('. ')}`}>
                {data.trees.map((tree, i) => {
                  const height = tree.words ? Math.max(12, Math.round((tree.words / data.best.words) * 100)) : 0;
                  const now = range === 'all' ? i === data.trees.length - 1 : tree.key === data.todayKey;
                  return (
                    <div key={tree.key} className={`tree ${now ? 'now' : ''}`} data-tooltip={tree.tip} style={{ zIndex: 101 - height }}>
                      <div className="tree-sway" style={{ animationDelay: `${(i * 0.37) % 5 - 5}s` }}>
                        <div className="tree-grow" style={{ animationDelay: `${Math.round((i / data.trees.length) * 420)}ms` }}>
                          {tree.words ? <Spruce seed={tree.key} style={{ height: `${height}%` }} /> : <Grass seed={tree.key} />}
                        </div>
                      </div>
                      <span className="tree-date">{tree.axis}</span>
                    </div>
                  );
                })}
              </div>
            </Landscape>
          </section>

          <section className="nature-stats" aria-label={t('Your habits')}>
            <article className="tile nature-stat">
              <StreakPlant days={data.streak} today={data.hasToday} />
              <h2>{data.streak ? t('{count} days in a row', { count: data.streak }) : t('Plant a new streak')}</h2>
              <p>{!data.hasToday ? data.streak ? t('Speak today to keep it growing') : t('Speak today to start') : data.bestStreak > data.streak ? t('Longest: {count} days', { count: data.bestStreak }) : t('Your longest yet')}</p>
            </article>
            <article className="tile nature-stat">
              <SunRays hours={data.hours} peak={data.peak.has} />
              <h2>{data.sessions ? t(data.peak.label) : t('Your time of day')}</h2>
              <p>{data.sessions ? t('{part} of {count} dictations', { part: data.peak.count, count: data.sessions }) : t('Shows when you speak most')}</p>
            </article>
            <article className="tile nature-stat">
              <FallingLeaves words={data.topRemoved} />
              <h2>{t('{count} words tidied up', { count: data.totalEditsRemoved })}</h2>
              <p>{data.topRemoved.length ? t('Most often “{word}”', { word: data.topRemoved[0][0] }) : t('Ums and slips fall away here')}</p>
            </article>
          </section>

          <section className="nature-wide" aria-label={t('Your words and languages')}>
            <article className="pond">
              <h2>{t('Words you use most')}</h2>
              {data.topWords.length > 0 ? (
                <div className="pads">
                  {data.topWords.map(([word, count], i) => (
                    <button key={word} type="button" className="lily-pad" aria-label={`${word}, ${t('{count} times', { count })}. ${t('Find in History')}`} data-tooltip={`${t('{count} times', { count })} · ${t('Find in History')}`} style={{ '--used': count / mostUsed } as CSSProperties} onClick={() => onSearchHistory(word)}>
                      <LilyPad flower={i === 0} />
                      <span>{word}</span>
                    </button>
                  ))}
                </div>
              ) : <p>{t('They will float here.')}</p>}
            </article>
            <article className="tile nature-stat cairn">
              <h2>{t('Languages')}</h2>
              {data.languages.length > 0 ? (
                <ul style={{ '--stones': data.languages.length } as CSSProperties}>
                  {[...data.languages].reverse().map((item) => (
                    <li key={item.label} data-tooltip={t('{count} dictations', { count: item.count })}>
                      <div><div style={{ width: `${Math.max(16, item.pct)}%` }}><Stone seed={item.label} /></div></div>
                      <span>{item.label}</span>
                      <b>{item.pct}%</b>
                    </li>
                  ))}
                </ul>
              ) : <p>{t('Each language you speak becomes a stone.')}</p>}
            </article>
          </section>
        </>
      )}
    </div>
  );
}
