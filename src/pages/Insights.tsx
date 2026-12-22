import { useCallback, useEffect, useMemo, useState } from 'react';
import { demoDictionary, demoInsightsHistory } from '../demoData';
import type { Dictation, SettingsStore } from '../hooks';
import { api, desktopAvailable, errorMessage, type DictionaryEntry, type HistoryEntry } from '../ipc';
import { languageLabel } from '../languages';
import { Button, Empty, Notice, Segments } from '../ui/base';
import { Icon } from '../ui/Icon';
import './insights.css';

type Range = '7d' | '30d' | 'all';

const DAY_MS = 86_400_000;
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
  store,
  onSearchHistory,
  onOpen,
}: {
  dictation: Dictation;
  store: SettingsStore;
  onSearchHistory: (word: string) => void;
  onOpen: (page: 'history' | 'dictionary' | 'writing' | 'models') => void;
}) {
  const [range, setRange] = useState<Range>('30d');
  const [entries, setEntries] = useState<HistoryEntry[] | null>(null);
  const [dictionary, setDictionary] = useState<DictionaryEntry[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const phase = dictation.snapshot?.phase;
  const settled = !phase || ['idle', 'completed', 'cancelled', 'error'].includes(phase);

  const load = useCallback(() => {
    if (!desktopAvailable) return;
    Promise.all([api.listHistory('', 0, 1000), api.listDictionary()])
      .then(([rows, words]) => {
        setEntries(rows);
        setDictionary(words);
      })
      .catch((cause: unknown) => setError(`Could not load insights: ${errorMessage(cause)}`));
  }, []);

  useEffect(() => { if (settled) load(); }, [settled, load]);
  useEffect(() => {
    if (!desktopAvailable) return;
    let active = true;
    const stops: (() => void)[] = [];
    for (const sub of [api.onHistoryChange, api.onDictionaryChange]) {
      sub(() => { if (active) load(); }).then((stop) => { if (active) stops.push(stop); else stop(); }).catch(() => {});
    }
    return () => { active = false; stops.forEach((s) => s()); };
  }, [load]);

  const allEntries = entries ?? (desktopAvailable ? [] : demoInsightsHistory);
  const dictList = dictionary ?? (desktopAvailable ? [] : demoDictionary);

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
    let refined = 0;
    let withAudio = 0;
    let totalEditsRemoved = 0;
    const activeDaysSet = new Set<string>();
    const periodByDay = new Map<string, { words: number; count: number }>();
    const langCounts = new Map<string, number>();
    const wordFreq = new Map<string, number>();
    const removedFreq = new Map<string, number>();
    const slots = [
      { id: 'morning', label: 'Morning', sub: '05–12', count: 0 },
      { id: 'afternoon', label: 'Afternoon', sub: '12–18', count: 0 },
      { id: 'evening', label: 'Evening', sub: '18–23', count: 0 },
      { id: 'night', label: 'Night', sub: '23–05', count: 0 },
    ];

    for (const entry of filtered) {
      const clean = entry.final_text || entry.raw_transcript || '';
      const w = countWords(clean);
      words += w;
      if (entry.has_audio) withAudio++;

      const lang = languageLabel(entry.language);
      langCounts.set(lang, (langCounts.get(lang) ?? 0) + 1);

      if (entry.final_text && entry.raw_transcript && entry.final_text.trim() !== entry.raw_transcript.trim()) {
        refined++;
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

        const hour = d.getHours();
        if (hour >= 5 && hour < 12) slots[0].count++;
        else if (hour >= 12 && hour < 18) slots[1].count++;
        else if (hour >= 18 && hour < 23) slots[2].count++;
        else slots[3].count++;
      }
    }

    // Build real bar chart series: 7 daily bars for 7d, 14 daily bars for 30d, 12 weekly bars for all
    const bars: { key: string; axis: string; tip: string; words: number; count: number }[] = [];
    if (range === '7d' || range === '30d') {
      const span = range === '7d' ? 7 : 14;
      for (let i = span - 1; i >= 0; i--) {
        const d = new Date(today);
        d.setDate(today.getDate() - i);
        const key = dayKey(d);
        const bucket = periodByDay.get(key) ?? { words: 0, count: 0 };
        const axis = range === '7d'
          ? new Intl.DateTimeFormat('en', { weekday: 'short' }).format(d)
          : i === 0 || i === span - 1 || (i % 4 === 0 && i < span - 2)
            ? new Intl.DateTimeFormat('en', { month: 'short', day: 'numeric' }).format(d)
            : '';
        const tipDate = new Intl.DateTimeFormat('en', { weekday: 'short', month: 'short', day: 'numeric' }).format(d);
        bars.push({
          key,
          axis,
          tip: `${tipDate} · ${bucket.words.toLocaleString('en')} words · ${bucket.count} ${bucket.count === 1 ? 'dictation' : 'dictations'}`,
          words: bucket.words,
          count: bucket.count,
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
          ? new Intl.DateTimeFormat('en', { month: 'short', day: 'numeric' }).format(start)
          : '';
        const rangeLabel = `${new Intl.DateTimeFormat('en', { month: 'short', day: 'numeric' }).format(start)}–${new Intl.DateTimeFormat('en', { month: 'short', day: 'numeric' }).format(end)}`;
        bars.push({
          key: dayKey(start),
          axis,
          tip: `${rangeLabel} · ${wWords.toLocaleString('en')} words · ${wCount} ${wCount === 1 ? 'dictation' : 'dictations'}`,
          words: wWords,
          count: wCount,
        });
      }
    }

    const peakWords = Math.max(1, ...bars.map((b) => b.words));
    const sessions = filtered.length;
    const avgWords = sessions ? Math.round(words / sessions) : 0;
    const refinedPct = sessions ? Math.round((refined / sessions) * 100) : 0;
    const languages = [...langCounts.entries()]
      .sort((a, b) => b[1] - a[1])
      .map(([label, count]) => ({ label, count, pct: sessions ? Math.round((count / sessions) * 100) : 0 }));
    const topWords = [...wordFreq.entries()].sort((a, b) => b[1] - a[1]).slice(0, 8);
    const topRemoved = [...removedFreq.entries()].sort((a, b) => b[1] - a[1]).slice(0, 4);
    const maxSlot = Math.max(1, ...slots.map((s) => s.count));

    return {
      words,
      sessions,
      avgWords,
      withAudio,
      refined,
      refinedPct,
      totalEditsRemoved,
      activeDays: activeDaysSet.size,
      streak: hasToday ? streak : 0,
      bestStreak,
      bars,
      peakWords,
      languages,
      topWords,
      topRemoved,
      slots,
      maxSlot,
    };
  }, [allEntries, range]);

  const appStyleCount = Object.keys(store.settings?.app_styles ?? {}).length;
  const modelsReady = Boolean(store.ready?.speech && store.ready?.text);
  const loadedEmpty = desktopAvailable && entries !== null && allEntries.length === 0;

  return (
    <div className="insights">
      <div className="page-heading insights-heading">
        <h1>Insights</h1>
        <Segments
          label="Time range"
          value={range}
          onChange={setRange}
          options={[
            { value: '7d', label: '7 days' },
            { value: '30d', label: '30 days' },
            { value: 'all', label: 'All time' },
          ]}
        />
      </div>

      <Notice danger message={error} />

      {loadedEmpty ? (
        <div className="tile insights-empty">
          <Empty title="No insights yet">
            Dictate a few times and your word counts, daily rhythm and cleanup stats will show up here.
          </Empty>
          <div className="insights-empty-action">
            <Button kind="main" icon="mic" onClick={() => void dictation.toggle()} disabled={dictation.busy}>
              Start dictation
            </Button>
          </div>
        </div>
      ) : (
        <>
          {/* 4 measured summary tiles */}
          <section className="kpi-grid" aria-label="Measured totals">
            <article className="tile kpi-card">
              <span className="kpi-label">Words</span>
              <strong>{data.words.toLocaleString('en')}</strong>
              <small>{data.avgWords} avg. per dictation</small>
            </article>
            <article className="tile kpi-card">
              <span className="kpi-label">Dictations</span>
              <strong>{data.sessions.toLocaleString('en')}</strong>
              <small>{data.withAudio} with saved audio</small>
            </article>
            <article className="tile kpi-card">
              <span className="kpi-label">Active days</span>
              <strong>{data.activeDays}</strong>
              <small>{data.streak > 0 ? `${data.streak}-day streak · Best ${data.bestStreak}` : data.bestStreak > 0 ? `Best streak: ${data.bestStreak} days` : 'Start today'}</small>
            </article>
            <article className="tile kpi-card">
              <span className="kpi-label">AI refined</span>
              <strong>{data.refinedPct}%</strong>
              <small>{data.totalEditsRemoved.toLocaleString('en')} filler & raw edits</small>
            </article>
          </section>

          {/* Main 2-column analytics layout */}
          <section className="insights-grid" aria-label="Activity and breakdown">
            <article className="tile panel-card activity-card">
              <div className="panel-head">
                <div>
                  <h2>Word volume</h2>
                  <p>{range === 'all' ? 'Weekly totals across the last 12 weeks' : range === '30d' ? 'Daily totals across the last 14 days' : 'Daily totals across the last 7 days'}</p>
                </div>
                <span className="badge">{data.peakWords > 1 ? `Peak ${data.peakWords.toLocaleString('en')}` : 'No words'}</span>
              </div>

              <div className="bar-chart" role="img" aria-label="Word volume bar chart">
                {data.bars.map((bar) => {
                  const pct = bar.words > 0 ? Math.max(8, Math.round((bar.words / data.peakWords) * 100)) : 0;
                  return (
                    <div key={bar.key} className="bar-col" data-tooltip={bar.tip}>
                      <div className="bar-track">
                        <span className={`bar-fill ${bar.words === 0 ? 'empty' : ''}`} style={{ height: `${pct}%` }} />
                      </div>
                      <span className="bar-axis">{bar.axis}</span>
                    </div>
                  );
                })}
              </div>

              <div className="rhythm-strip" aria-label="Dictations by time of day">
                <span className="rhythm-title">Time of day</span>
                <div className="rhythm-slots">
                  {data.slots.map((slot) => (
                    <div key={slot.id} className="rhythm-slot" data-tooltip={`${slot.label} (${slot.sub}) · ${slot.count} ${slot.count === 1 ? 'dictation' : 'dictations'}`}>
                      <div className="rhythm-bar"><span style={{ width: `${slot.count ? Math.max(12, Math.round((slot.count / data.maxSlot) * 100)) : 0}%` }} /></div>
                      <div className="rhythm-meta"><span>{slot.label}</span><b>{slot.count}</b></div>
                    </div>
                  ))}
                </div>
              </div>
            </article>

            <article className="tile panel-card breakdown-card">
              <div className="panel-head">
                <div>
                  <h2>Languages & cleanup</h2>
                </div>
              </div>

              <div className="lang-list">
                {data.languages.length > 0 ? data.languages.map((item) => (
                  <div key={item.label} className="lang-row">
                    <div className="lang-row-head">
                      <span>{item.label}</span>
                      <b>{item.pct}% <small>({item.count})</small></b>
                    </div>
                    <div className="lang-bar"><span style={{ width: `${Math.max(4, item.pct)}%` }} /></div>
                  </div>
                )) : <p className="muted-note">No dictations in this period.</p>}
              </div>

              <div className="cleanup-block">
                <span className="cleanup-title">Most cleaned raw words</span>
                {data.topRemoved.length > 0 ? (
                  <div className="chip-list">
                    {data.topRemoved.map(([word, count]) => (
                      <span key={word} className="clean-chip">
                        <span>{word}</span>
                        <b>{count}×</b>
                      </span>
                    ))}
                  </div>
                ) : (
                  <p className="muted-note">Words removed between raw speech and clean text appear here.</p>
                )}
              </div>
            </article>
          </section>

          {/* Bottom interactive row: Searchable top words + Live app shortcuts */}
          <section className="insights-bottom" aria-label="Frequent words and workspace status">
            <article className="tile panel-card">
              <div className="panel-head">
                <div>
                  <h2>Frequent words</h2>
                  <p>Select a word to filter matching dictations in History</p>
                </div>
              </div>
              {data.topWords.length > 0 ? (
                <div className="word-chips">
                  {data.topWords.map(([word, count]) => (
                    <button key={word} type="button" className="word-chip" onClick={() => onSearchHistory(word)}>
                      <span>{word}</span>
                      <b>{count}</b>
                      <Icon name="arrow" size={14} />
                    </button>
                  ))}
                </div>
              ) : (
                <p className="muted-note">Frequent words from this period will appear here.</p>
              )}
            </article>

            <article className="tile panel-card">
              <div className="panel-head">
                <div>
                  <h2>Connected in Riplet</h2>
                </div>
              </div>
              <div className="setup-links">
                <button type="button" className="setup-link" onClick={() => onOpen('history')}>
                  <Icon name="clock" size={16} />
                  <span>Saved history</span>
                  <b>{allEntries.length.toLocaleString('en')} {allEntries.length === 1 ? 'entry' : 'entries'}</b>
                  <Icon name="arrow" size={15} />
                </button>
                <button type="button" className="setup-link" onClick={() => onOpen('dictionary')}>
                  <Icon name="book" size={16} />
                  <span>Custom dictionary</span>
                  <b>{dictList.length} {dictList.length === 1 ? 'word' : 'words'}</b>
                  <Icon name="arrow" size={15} />
                </button>
                <button type="button" className="setup-link" onClick={() => onOpen('writing')}>
                  <Icon name="text" size={16} />
                  <span>App writing styles</span>
                  <b>{appStyleCount} {appStyleCount === 1 ? 'rule' : 'rules'}</b>
                  <Icon name="arrow" size={15} />
                </button>
                <button type="button" className="setup-link" onClick={() => onOpen('models')}>
                  <Icon name="chip" size={16} />
                  <span>Local models</span>
                  <b>{desktopAvailable ? (modelsReady ? 'Ready' : 'Setup needed') : 'Desktop'}</b>
                  <Icon name="arrow" size={15} />
                </button>
              </div>
            </article>
          </section>
        </>
      )}
    </div>
  );
}
