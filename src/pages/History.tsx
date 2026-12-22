import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { demoEntries } from '../demoData';
import { EntryList } from '../Entries';
import { formatBytes } from '../format';
import { useHistoryVersion, type Dictation } from '../hooks';
import { t } from '../i18n';
import { api, desktopAvailable, errorMessage, type HistoryEntry, type RecoverableRecording } from '../ipc';
import { Button, Empty, IconButton, Notice, Setting } from '../ui/base';
import { Icon } from '../ui/Icon';
import { useLayers } from '../ui/layers';

const PAGE_SIZE = 20;

export function HistoryPage({ dictation, initialQuery = '', learnCorrections = false, action }: { dictation: Dictation; initialQuery?: string; learnCorrections?: boolean; action?: ReactNode }) {
  const { toast, confirm } = useLayers();
  const [search, setSearch] = useState(initialQuery);
  const searchField = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState(initialQuery.trim());
  const [entries, setEntries] = useState<HistoryEntry[] | null>(null);
  const [hasMore, setHasMore] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [lost, setLost] = useState<RecoverableRecording[]>([]);
  const [retrying, setRetrying] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const request = useRef(0);
  const shown = useRef(PAGE_SIZE);
  const phase = dictation.snapshot?.phase;
  const historyVersion = useHistoryVersion();
  const settled = !phase || ['idle', 'completed', 'cancelled', 'error'].includes(phase);

  useEffect(() => {
    setSearch(initialQuery);
    setQuery(initialQuery.trim());
  }, [initialQuery]);

  useEffect(() => {
    const timer = window.setTimeout(() => setQuery(search.trim()), 200);
    return () => window.clearTimeout(timer);
  }, [search]);

  const load = useCallback(async (limit: number) => {
    if (!desktopAvailable) return;
    const id = ++request.current;
    try {
      const rows = await api.listHistory(query, 0, limit);
      if (id !== request.current) return;
      shown.current = limit;
      setEntries(rows);
      setHasMore(rows.length === limit);
    } catch (cause) { if (id === request.current) setError(t('Could not load history: {reason}', { reason: errorMessage(cause) })); }
  }, [query]);
  const loadLost = useCallback(() => {
    if (desktopAvailable) api.listRecoverable().then(setLost).catch((cause: unknown) => setError(t('Could not look for unfinished recordings: {reason}', { reason: errorMessage(cause) })));
  }, []);
  useEffect(() => { shown.current = PAGE_SIZE; }, [query]);
  // History remains useful during an active dictation. Load the saved entries right away
  // instead of waiting for the current recording to settle.
  useEffect(() => { void load(shown.current); loadLost(); }, [load, loadLost, historyVersion]);

  // Ask for the next rows only, so long lists stay quick.
  async function more() {
    const id = request.current;
    const have = entries?.length ?? 0;
    setLoadingMore(true);
    try {
      const rows = await api.listHistory(query, have, PAGE_SIZE);
      if (id !== request.current) return;
      shown.current = have + PAGE_SIZE;
      setEntries((old) => [...(old ?? []), ...rows.filter((row) => !old?.some((entry) => entry.id === row.id))]);
      setHasMore(rows.length === PAGE_SIZE);
    } catch (cause) { setError(t('Could not load more: {reason}', { reason: errorMessage(cause) })); }
    finally { setLoadingMore(false); }
  }

  async function retry(name: string) {
    setRetrying(name);
    setError(null);
    try { await api.retryRecording(name); toast(t('Recording saved as text')); }
    catch (cause) { setError(t('Could not turn the recording into text: {reason}', { reason: errorMessage(cause) })); }
    finally { setRetrying(null); loadLost(); void load(shown.current); }
  }

  async function discard(name: string) {
    if (!await confirm({ title: t('Discard this recording?'), text: t('It is gone for good and cannot be turned into text anymore.'), action: t('Discard') })) return;
    setError(null);
    try { await api.discardRecording(name); toast(t('Deleted')); }
    catch (cause) { setError(t('Could not delete: {reason}', { reason: errorMessage(cause) })); }
    finally { loadLost(); }
  }

  const displayEntries = entries ?? (desktopAvailable ? null : demoEntries.filter((entry) => !query || `${entry.final_text} ${entry.raw_transcript}`.toLowerCase().includes(query.toLowerCase())));

  return <>
    <div className="page-heading history-heading">
      <h1>{t('History')}</h1>
      {displayEntries && displayEntries.length > 0 && <span className="badge">{t('{count} dictations', { count: displayEntries.length })}</span>}
      {action}
    </div>
    <Notice danger message={error} />
    <div className="search">
      <Icon name="search" size={18} />
      <input ref={searchField} className="field" type="text" aria-label={t('Search dictations')} placeholder={t('Search dictations')} value={search} onChange={(event) => setSearch(event.target.value)} onKeyDown={(event) => { if (event.key === 'Escape') setSearch(''); }} />
      <IconButton icon="close" size={16} label={t('Clear search')} disabled={!search} aria-hidden={!search} onClick={() => { setSearch(''); searchField.current?.focus(); }} />
    </div>
    {lost.length > 0 && !query && <section className="fade" aria-label={t('Not finished')}>
      <h2>{t('Not finished')}</h2>
      <div className="stack">{lost.map((item, index) => <Setting key={item.name} title={lost.length > 1 ? `${t('Recording')} ${index + 1}` : t('Recording')} detail={t('{size}, could not be turned into text', { size: formatBytes(item.bytes) })}>
        <Button className="remove" icon="trash" disabled={retrying !== null || !settled} onClick={() => void discard(item.name)}>{t('Discard')}</Button>
        <Button icon="redo" spin={retrying === item.name} disabled={retrying !== null || !settled || !!dictation.snapshot?.review} onClick={() => void retry(item.name)}>{retrying === item.name ? t('Working') : t('Try again')}</Button>
      </Setting>)}</div>
    </section>}
    {displayEntries && (displayEntries.length ? <EntryList learnCorrections={learnCorrections} allowTranscription={desktopAvailable && settled && !dictation.snapshot?.review && !dictation.busy && retrying === null} entries={displayEntries} onChange={() => void load(shown.current)} onError={setError} onRemove={(id) => setEntries((old) => old?.filter((entry) => entry.id !== id) ?? null)} />
      : <Empty key={query ? 'none' : 'empty'} title={query ? t('Nothing found') : t('No dictations yet')}>{query ? t('Try another word.') : t('What you say shows up here.')}</Empty>)}
    {hasMore && <div className="after-list"><Button disabled={loadingMore} onClick={() => void more()}>{loadingMore ? t('Loading') : t('Show more')}</Button></div>}
  </>;
}
