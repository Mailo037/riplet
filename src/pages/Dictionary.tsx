import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react';
import { demoDictionary } from '../demoData';
import { api, desktopAvailable, errorMessage, type DictionaryEntry } from '../ipc';
import { Button, Empty, IconButton, Notice, Reveal, Segments } from '../ui/base';
import { FeatureCard } from '../ui/FeatureCard';
import { Icon } from '../ui/Icon';
import { useItemMenu, useLayers } from '../ui/layers';
import './dictionary.css';

type Section = 'words' | 'snippets';
const sections: { value: Section; label: string }[] = [{ value: 'words', label: 'Words' }, { value: 'snippets', label: 'Snippets' }];
const snippetKey = (phrase: string) => phrase.trim().replace(/[.,!? ]+$/u, '').replace(/\s+/gu, ' ').toLowerCase();
// The database's NOCASE collation folds ASCII letters only.
const storageKey = (phrase: string) => phrase.replace(/[A-Z]/g, (letter) => letter.toLowerCase());

function WordRow({ entry, editing, onEdit, onCopy, onDelete, onGone }: { entry: DictionaryEntry; editing: boolean; onEdit: () => void; onCopy: () => void; onDelete: () => Promise<boolean>; onGone: () => void }) {
  const [gone, setGone] = useState(false);
  async function remove() {
    if (!await onDelete()) return;
    setGone(true);
    window.setTimeout(onGone, 240);
  }
  const menu = useItemMenu(() => [
    { label: 'Edit', icon: 'pencil', run: onEdit },
    { label: 'Copy', icon: 'copy', run: onCopy },
    { label: 'Delete', icon: 'trash', danger: true, run: () => void remove() },
  ]);
  return <div className={`row-slot fade ${gone ? 'gone' : ''}`} inert={gone}>
    <article className="tile row" aria-current={editing || undefined} {...menu}>
      <div className="line">
        <div className="row-main words"><span className="word-from">{entry.phrase}</span><Icon name="arrow" size={16} /><strong className="row-text">{entry.replacement}</strong>{!entry.enabled && <span className="badge">Off</span>}</div>
        <div className="row-actions">
          <IconButton icon="pencil" label="Edit" onClick={onEdit} />
          <IconButton icon="trash" label="Delete" onClick={() => void remove()} />
        </div>
      </div>
    </article>
  </div>;
}

export function DictionaryPage({ showCards, onHideCards }: { showCards: boolean; onHideCards: () => void }) {
  const [section, setSection] = useState<Section>('words');
  return <Vocabulary key={section} section={section} change={setSection} showCards={showCards} onHideCards={onHideCards} />;
}

function Vocabulary({ section, change, showCards, onHideCards }: {
  section: Section; change: (section: Section) => void; showCards: boolean; onHideCards: () => void;
}) {
  const snippets = section === 'snippets';
  const { toast, confirm } = useLayers();
  const [entries, setEntries] = useState<DictionaryEntry[] | null>(null);
  const [phrase, setPhrase] = useState('');
  const [replacement, setReplacement] = useState('');
  const [editing, setEditing] = useState<DictionaryEntry | null>(null);
  const [busy, setBusy] = useState(false);
  const [showForm, setShowForm] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const phraseRef = useRef<HTMLInputElement>(null);
  const replacementRef = useRef<HTMLInputElement>(null);
  const snippetRef = useRef<HTMLTextAreaElement>(null);

  const reload = useCallback(async () => setEntries(await (snippets ? api.listSnippets() : api.listDictionary())), [snippets]);
  useEffect(() => {
    if (!desktopAvailable) return;
    const load = () => reload().catch((cause: unknown) => setError(`Could not load the dictionary: ${errorMessage(cause)}`));
    void load();
    if (snippets) return;
    const subscription = api.onDictionaryChange(load).catch(() => undefined);
    return () => { void subscription.then((stop) => stop?.()); };
  }, [reload, snippets]);

  function clear() { setEditing(null); setPhrase(''); setReplacement(''); }
  const deleteEntry = snippets ? api.deleteSnippet : api.deleteDictionary;
  const keyOf = snippets ? snippetKey : (value: string) => value.trim().toLowerCase();
  async function switchSection(next: Section) {
    if (busy || next === section) return;
    if (showForm && (phrase !== (editing?.phrase ?? '') || replacement !== (editing?.replacement ?? ''))
      && !await confirm({ title: 'Discard changes?', text: 'Your edits have not been saved.', action: 'Discard' })) return;
    change(next);
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    const from = phrase.trim();
    const to = snippets ? replacement : replacement.trim();
    if (!from || !to.trim() || busy || !entries) return;
    if (snippets && !snippetKey(from)) return setError('Use a spoken phrase for this snippet.');
    if (entries.some((entry) => entry.id !== editing?.id && keyOf(entry.phrase) === keyOf(from))) {
      return setError('This phrase is already saved. Edit the existing entry instead.');
    }
    setBusy(true);
    setError(null);
    try {
      await (snippets ? api.upsertSnippet : api.upsertDictionary)(from, to);
      // Words are stored by what you say, so a new spelling there replaces the old row.
      if (editing && storageKey(editing.phrase) !== storageKey(from)) await deleteEntry(editing.id);
      await reload();
      clear();
      toast('Saved');
      window.requestAnimationFrame(() => phraseRef.current?.focus());
    } catch (cause) { setError(`Could not save: ${errorMessage(cause)}`); }
    finally { setBusy(false); }
  }
  async function remove(entry: DictionaryEntry) {
    if (!await confirm({ title: `Delete “${entry.phrase}”?`, text: snippets ? 'This removes the saved text and its spoken phrase.' : `Riplet stops writing it as “${entry.replacement}”.`, action: 'Delete' })) return false;
    setError(null);
    try { await deleteEntry(entry.id); if (editing?.id === entry.id) clear(); toast('Deleted'); return true; }
    catch (cause) { setError(`Could not delete: ${errorMessage(cause)}`); return false; }
  }
  async function copy(text: string) {
    try { await api.copyText(text); toast('Copied'); }
    catch (cause) { setError(`Could not copy: ${errorMessage(cause)}`); }
  }

  function openNew() {
    clear();
    setShowForm(true);
    window.setTimeout(() => phraseRef.current?.focus(), 60);
  }

  const displayEntries = entries ?? (desktopAvailable || snippets ? [] : demoDictionary);
  const snippetHelp = 'Say a phrase on its own to insert the full text, including links and line breaks.';
  const countLabel = `${displayEntries.length} ${displayEntries.length === 1 ? 'word' : 'words'}`;

  return <>
    <div className="page-heading dictionary-heading">
      <h1>Dictionary</h1>
      <div className="heading-actions">
        <Segments label="Dictionary section" value={section} options={sections} onChange={(next) => void switchSection(next)} />
        <Button disabled={busy} icon={showForm ? 'close' : 'plus'} kind={showForm ? undefined : 'main'} onClick={() => showForm ? (clear(), setShowForm(false)) : openNew()}>
          {showForm ? 'Close' : snippets ? 'Add snippet' : 'Add word'}
        </Button>
      </div>
    </div>
    <Notice danger message={error} />
    {snippets && !showCards && <p className="snippet-help">{snippetHelp}</p>}
    <FeatureCard show={showCards && !showForm} onHide={onHideCards}
      image={snippets ? '/cards/card-stones.jpg' : '/cards/dictionary-canopy.jpg'}
      title={snippets ? 'Say a little, write a lot.' : 'Spell names your way.'}
      description={snippets ? snippetHelp : 'Teach Riplet the names and terms you use often.'} />
    <Reveal open={showForm}>
      <form className={`word-form dictionary-form ${snippets ? 'snippet-form' : ''}`} onSubmit={(event) => void save(event)} onKeyDown={(event) => { if (event.key === 'Escape' && !busy) { clear(); setShowForm(false); } }}>
        <input ref={phraseRef} className="field" aria-label="When you say" placeholder={snippets ? 'Spoken phrase, e.g. my signature' : 'When you say'} maxLength={200} value={phrase} disabled={!desktopAvailable || busy} onChange={(event) => setPhrase(event.target.value)} />
        {snippets ? <>
          <textarea ref={snippetRef} className="field" aria-label="Snippet text" placeholder="Text to insert" rows={5} maxLength={10000} value={replacement} disabled={!desktopAvailable || busy} onChange={(event) => setReplacement(event.target.value)} />
          <span className="snippet-count">{replacement.length.toLocaleString('en-US')} / 10,000</span>
        </> : <input ref={replacementRef} className="field" aria-label="Write instead" placeholder="Write instead" maxLength={200} value={replacement} disabled={!desktopAvailable || busy} onChange={(event) => setReplacement(event.target.value)} />}
        {editing && <Button className="fade" disabled={busy} onClick={clear}>Cancel</Button>}
        <Button type="submit" kind="main" disabled={!entries || busy || !phrase.trim() || !replacement.trim()}>{editing ? 'Save' : 'Add'}</Button>
      </form>
    </Reveal>
    {!snippets && displayEntries.length > 0 && <h2 className="word-count">{countLabel} saved</h2>}
    {displayEntries.length ? <div className={`dictionary-list ${snippets ? 'snippet-list' : ''}`} inert={busy}>{displayEntries.map((entry) => <WordRow key={entry.id} entry={entry} editing={editing?.id === entry.id}
      onEdit={() => { setShowForm(true); setError(null); setEditing(entry); setPhrase(entry.phrase); setReplacement(entry.replacement); window.setTimeout(() => (snippets ? snippetRef : replacementRef).current?.select(), 60); }}
      onCopy={() => void copy(entry.replacement)} onDelete={() => remove(entry)} onGone={() => setEntries((old) => old?.filter((item) => item.id !== entry.id) ?? null)} />)}</div>
      : snippets ? <Empty title="No snippets yet">Try a signature or a reply you often send.</Empty>
      : <Empty title="No words yet">Add names and words that Riplet writes wrong.</Empty>}
  </>;
}
