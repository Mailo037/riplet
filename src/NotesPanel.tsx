import { useEffect, useRef } from 'react';
import { formatAgo } from './format';
import type { Note } from './ipc';
import { Icon } from './ui/Icon';

// Slides over the sheet. It stays in the page, so opening it needs no layout.
export function NotesPanel({ open, notes, current, query, locked, onSearch, onSelect, onClose }: {
  open: boolean; notes: Note[]; current: number | null; query: string; locked: boolean;
  onSearch: (query: string) => void; onSelect: (id: number) => void; onClose: () => void;
}) {
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => { if (open) field.current?.focus({ preventScroll: true }); }, [open]);
  return <>
    <div className="pad-shade" onPointerDown={onClose} />
    <aside className="pad-notes" aria-label="Notes" inert={!open} onKeyDown={(event) => { if (event.key === 'Escape') onClose(); }}>
      <div className="search">
        <Icon name="search" size={17} />
        <input ref={field} className="field" type="text" aria-label="Search notes" placeholder="Search" value={query} onChange={(event) => onSearch(event.target.value)} />
      </div>
      <nav>
        {notes.map((note) => <button key={note.id} type="button" disabled={locked} aria-current={note.id === current || undefined} onClick={() => onSelect(note.id)}>
          <span>{note.title}</span><small>{formatAgo(note.updated_at)}</small>
        </button>)}
        {!notes.length && <p>{query ? 'Nothing found' : 'No notes yet'}</p>}
      </nav>
    </aside>
  </>;
}
