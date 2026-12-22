import { useEffect, useState } from 'react';
import { detectCorrection, type Correction } from './corrections';
import { locale, t } from './i18n';
import { api, desktopAvailable, errorMessage, isCancelled, type HistoryEntry } from './ipc';
import { languageOptions } from './languages';
import { Icon } from './ui/Icon';
import { useHistoryCleanup, usePlayback } from './hooks';
import { Button, IconButton, Reveal, Select } from './ui/base';
import { useItemMenu, useLayers, type MenuItem } from './ui/layers';

export function startOfDay(date: Date) {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
}

function dayLabel(value: string) {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return t('Earlier');
  const now = new Date();
  const day = startOfDay(date);
  if (day === startOfDay(now)) return t('Today');
  if (day === new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1).getTime()) return t('Yesterday');
  const year = date.getFullYear() === now.getFullYear() ? undefined : 'numeric';
  return new Intl.DateTimeFormat(locale(), { weekday: 'long', month: 'short', day: 'numeric', year }).format(date);
}

function formatTime(value: string) {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? '' : new Intl.DateTimeFormat(locale(), { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(date);
}

interface RowProps {
  entry: HistoryEntry;
  open: boolean;
  playing: boolean;
  loading: boolean;
  working: boolean;
  cleanupBusy: boolean;
  allowTranscription: boolean;
  learnCorrections: boolean;
  onOpen: () => void;
  onPlay: () => void;
  onCopy: (text: string) => Promise<boolean>;
  onReprocess: () => void;
  onTranscribe: (language: string) => Promise<void>;
  onEdit: (text: string) => Promise<void>;
  onLearn: (correction: Correction) => Promise<void>;
  onDelete: () => Promise<boolean>;
  onGone: () => void;
}

function EntryRow({ entry, open, playing, loading, working, cleanupBusy, allowTranscription, learnCorrections, onOpen, onPlay, onCopy, onReprocess, onTranscribe, onEdit, onLearn, onDelete, onGone }: RowProps) {
  const { openMenu } = useLayers();
  const [raw, setRaw] = useState(false);
  const [choosingLanguage, setChoosingLanguage] = useState(false);
  const [language, setLanguage] = useState(entry.language);
  const [transcribing, setTranscribing] = useState(false);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(entry.final_text || entry.raw_transcript);
  const [editedText, setEditedText] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [suggestion, setSuggestion] = useState<Correction | null>(null);
  const [adding, setAdding] = useState(false);
  const canTranscribe = allowTranscription && !working && !transcribing;
  useEffect(() => { if (!open) setChoosingLanguage(false); }, [open]);
  useEffect(() => {
    setDraft(entry.final_text || entry.raw_transcript);
    setEditedText(null);
    setEditing(false);
  }, [entry.id, entry.final_text, entry.raw_transcript]);
  function chooseLanguage() {
    if (!open) onOpen();
    setChoosingLanguage(true);
  }
  async function transcribe() {
    setTranscribing(true);
    try { await onTranscribe(language); }
    finally { setTranscribing(false); }
  }
  const [gone, setGone] = useState(false);
  const [copied, setCopied] = useState(0);
  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(0), 1400);
    return () => window.clearTimeout(timer);
  }, [copied]);
  const copyNow = async (value: string) => { if (await onCopy(value)) setCopied(Date.now()); };
  const clean = editedText ?? (entry.final_text || entry.raw_transcript);
  const hasRaw = !!entry.final_text && !!entry.raw_transcript && entry.raw_transcript !== entry.final_text;
  const text = raw && hasRaw ? entry.raw_transcript : clean;
  const playback = playing ? { label: t('Stop'), icon: 'stop' } as const : { label: t('Play'), icon: 'play' } as const;

  function startEditing() {
    if (!open) onOpen();
    setRaw(false);
    setDraft(clean);
    setEditing(true);
  }

  async function saveEdit() {
    const next = draft.trim();
    if (!next || saving) return;
    if (next === clean) { setEditing(false); return; }
    setSaving(true);
    try {
      await onEdit(next);
      setEditedText(next);
      setEditing(false);
      setSuggestion(learnCorrections ? detectCorrection(clean, next) : null);
    } catch {
      // The parent has already shown the save error and keeps the editor open.
    } finally { setSaving(false); }
  }

  async function saveCorrection() {
    if (!suggestion || adding) return;
    setAdding(true);
    try {
      await onLearn(suggestion);
      setSuggestion(null);
    } catch { /* The parent reports the save error. */ }
    finally { setAdding(false); }
  }

  async function remove() {
    if (!await onDelete()) return;
    setGone(true);
    window.setTimeout(onGone, 240);
  }
  // The rarer actions. The same ones are in the right-click menu and behind the three dots.
  function moreItems() {
    const items: MenuItem[] = [];
    if (entry.raw_transcript) items.push({ label: t('Clean up again'), icon: 'redo', disabled: cleanupBusy || transcribing, run: onReprocess });
    if (entry.has_audio) items.push({ label: t('Transcribe again'), icon: 'mic', disabled: !canTranscribe, run: chooseLanguage });
    items.push({ label: t('Delete'), icon: 'trash', danger: true, disabled: working || transcribing, run: () => void remove() });
    return items;
  }
  const menu = useItemMenu(() => {
    const items: MenuItem[] = [{ label: open ? t('Close') : t('Open'), icon: 'text', run: onOpen }];
    if (entry.has_audio) items.push({ ...playback, run: onPlay });
    if (clean) items.push({ label: t('Copy'), icon: 'copy', run: () => void copyNow(clean) });
    if (clean) items.push({ label: t('Edit text'), icon: 'pencil', run: startEditing });
    if (hasRaw) items.push({ label: t('Copy raw text'), icon: 'copy', run: () => void copyNow(entry.raw_transcript) });
    return [...items, ...moreItems()];
  });

  return <div className={`row-slot fade ${gone ? 'gone' : ''}`} inert={gone}>
    <article className={`tile row entry ${open ? 'open' : ''}`} {...menu}>
      <button type="button" className="row-main" aria-expanded={open} onClick={onOpen}>
        <time dateTime={entry.created_at}>{formatTime(entry.created_at)}</time>
        <span className="row-text">{clean || t('No text')}</span>
      </button>
      <div className="line">
        {working && <span className="badge cleanup-status" role="status"><Icon name="redo" size={14} />{t('Cleaning up')}</span>}
        {!working && !entry.final_text && entry.raw_transcript && <span className="badge">{t('Raw')}</span>}
        <div className="row-actions">
          {entry.has_audio && <IconButton {...playback} disabled={loading} onClick={onPlay} />}
          {clean && <IconButton icon={copied ? 'check' : 'copy'} label={t('Copy')} onClick={() => void copyNow(text)} />}
        </div>
      </div>
      <Reveal open={open}>
        <div className="row-more">
          {editing ? <div className="entry-edit fade">
            <textarea aria-label={t('Edit dictation text')} value={draft} onChange={(event) => setDraft(event.target.value)} autoFocus />
            <div className="actions">
              <Button disabled={saving} onClick={() => { setEditing(false); setDraft(clean); }}>{t('Cancel')}</Button>
              <Button kind="main" icon="check" disabled={saving || !draft.trim() || draft.trim() === clean} onClick={() => void saveEdit()}>{saving ? t('Saving') : t('Save text')}</Button>
            </div>
          </div> : <>
            <p key={raw ? 'raw' : 'clean'} className="fade" dir="auto" lang={entry.language === 'auto' ? undefined : entry.language}>{text || t('No text')}</p>
            <div className="actions">
              {clean && <Button icon="pencil" onClick={startEditing}>{t('Edit text')}</Button>}
              {hasRaw && <Button onClick={() => setRaw(!raw)}>{raw ? t('Show clean') : t('Show raw')}</Button>}
              <IconButton icon="more" label={t('More')} aria-haspopup="menu" onClick={(event) => openMenu(moreItems(), event.currentTarget.getBoundingClientRect())} />
            </div>
          </>}
          {suggestion && <section className="tile history-learn fade" role="status">
            <div>{t('Save this correction to Dictionary?')}</div>
            <p>“{suggestion.phrase}” → <strong>“{suggestion.replacement}”</strong></p>
            <div className="actions">
              <Button onClick={() => setSuggestion(null)}>{t('Dismiss')}</Button>
              <Button disabled={adding} onClick={() => void saveCorrection()}>{adding ? t('Adding') : t('Add word')}</Button>
            </div>
          </section>}
          {entry.has_audio && choosingLanguage && <div className="transcribe-options fade">
            <span>{t('Choose the language in the recording.')}</span>
            <div className="actions">
              <Select label={t('Recording language')} disabled={!canTranscribe} value={language} options={languageOptions()} onChange={setLanguage} />
              <Button disabled={transcribing} onClick={() => setChoosingLanguage(false)}>{t('Cancel')}</Button>
              <Button kind="main" disabled={!canTranscribe} onClick={() => void transcribe()}>{transcribing ? t('Working') : t('Preview')}</Button>
            </div>
          </div>}
        </div>
      </Reveal>
    </article>
  </div>;
}

export function EntryList({ entries, allowTranscription, learnCorrections, onChange, onRemove, onError }: {
  entries: HistoryEntry[];
  allowTranscription: boolean;
  learnCorrections?: boolean;
  onChange: () => void;
  onRemove: (id: number) => void;
  onError: (message: string | null) => void;
}) {
  const { toast, confirm } = useLayers();
  const playback = usePlayback(onError);
  const [openId, setOpenId] = useState<number | null>(null);
  const { working, clean } = useHistoryCleanup();

  async function copy(text: string) {
    onError(null);
    try { await api.copyText(text); toast(t('Copied')); return true; }
    catch (cause) { onError(t('Could not copy: {reason}', { reason: errorMessage(cause) })); return false; }
  }
  async function reprocess(id: number) {
    onError(null);
    try { if (await clean(id)) toast(t('Cleaned up again')); }
    catch (cause) { onError(t('Could not clean up: {reason}', { reason: errorMessage(cause) })); }
  }
  async function edit(id: number, text: string) {
    onError(null);
    try {
      if (desktopAvailable) await api.editHistory(id, text);
      toast(t('Text saved'));
      onChange();
    } catch (cause) {
      onError(t('Could not save text: {reason}', { reason: errorMessage(cause) }));
      throw cause;
    }
  }
  async function learn(correction: Correction) {
    try {
      const words = await api.listDictionary();
      if (words.some((item) => item.phrase.toLowerCase() === correction.phrase.toLowerCase())) toast(t('Already saved. Edit this word in Dictionary.'));
      else { await api.upsertDictionary(correction.phrase, correction.replacement); toast(t('Added to Dictionary')); }
    } catch (cause) {
      onError(t('Could not save correction: {reason}', { reason: errorMessage(cause) }));
      throw cause;
    }
  }
  async function transcribe(id: number, language: string) {
    onError(null);
    if (playback.playing !== null) void playback.toggle(playback.playing);
    try { await api.retranscribe(id, language); }
    catch (cause) {
      if (!isCancelled(cause)) onError(t('Could not transcribe again: {reason}', { reason: errorMessage(cause) }));
    }
  }
  async function remove(id: number) {
    if (!await confirm({ title: t('Delete this dictation?'), text: t('Its text and recording are gone for good.'), action: t('Delete') })) return false;
    onError(null);
    if (playback.playing === id) void playback.toggle(id);
    try { await api.deleteHistory(id); toast(t('Deleted')); return true; }
    catch (cause) { onError(t('Could not delete: {reason}', { reason: errorMessage(cause) })); onChange(); return false; }
  }

  const days: { label: string; items: HistoryEntry[] }[] = [];
  for (const entry of entries) {
    const label = dayLabel(entry.created_at);
    const last = days[days.length - 1];
    if (last?.label === label) last.items.push(entry); else days.push({ label, items: [entry] });
  }
  return <>{days.map((day) => <section key={day.label} className="entry-day" aria-label={day.label}>
    <h2>{day.label}</h2>
    {day.items.map((entry) => <EntryRow key={entry.id} entry={entry} open={openId === entry.id}
      playing={playback.playing === entry.id} loading={playback.loading === entry.id} working={working === entry.id} cleanupBusy={working !== null}
      learnCorrections={learnCorrections ?? false}
      onOpen={() => setOpenId(openId === entry.id ? null : entry.id)} onPlay={() => void playback.toggle(entry.id)}
      onCopy={copy} onReprocess={() => void reprocess(entry.id)} onEdit={(text) => edit(entry.id, text)} onLearn={learn}
      allowTranscription={allowTranscription && working === null} onTranscribe={(language) => transcribe(entry.id, language)}
      onDelete={() => remove(entry.id)} onGone={() => onRemove(entry.id)} />)}
  </section>)}</>;
}
