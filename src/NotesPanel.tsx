import { useEffect, useLayoutEffect, useRef } from 'react';
import { formatAgo } from './format';
import { t } from './i18n';
import type { Note } from './ipc';
import { IconButton } from './ui/base';
import { Icon } from './ui/Icon';

// Slides over the sheet. It stays in the page, so opening it needs no layout.
export function NotesPanel({ open, notes, current, query, locked, onSearch, onSelect, onWindow, onPin, onDelete, onClose }: {
  open: boolean; notes: Note[]; current: number | null; query: string; locked: boolean;
  onSearch: (query: string) => void; onSelect: (id: number) => void; onWindow: (id: number) => void;
  onPin: (note: Note) => void; onDelete: (id: number) => void; onClose: () => void;
}) {
  const field = useRef<HTMLInputElement>(null);
  const rows = useRef(new Map<number, HTMLElement>());
  const places = useRef(new Map<number, number>());
  useEffect(() => { if (open) field.current?.focus({ preventScroll: true }); }, [open]);

  // Rows slide to their new place when a note is pinned or deleted.
  useLayoutEffect(() => {
    const next = new Map<number, number>();
    const still = !open || matchMedia('(prefers-reduced-motion: reduce)').matches;
    for (const [id, row] of rows.current) {
      const top = row.offsetTop;
      const old = places.current.get(id);
      if (!still && old !== undefined && old !== top) {
        row.animate([{ transform: `translateY(${old - top}px)` }, { transform: 'none' }], { duration: 220, easing: 'cubic-bezier(.2, .8, .2, 1)' });
      }
      next.set(id, top);
    }
    places.current = next;
  }, [notes, open]);

  return <>
    <div className="pad-shade" onPointerDown={onClose} />
    <aside className="pad-notes" aria-label={t('Notes')} inert={!open} onKeyDown={(event) => { if (event.key === 'Escape') onClose(); }}>
      <div className="search">
        <Icon name="search" size={17} />
        <input ref={field} className="field" type="text" aria-label={t('Search notes')} placeholder={t('Search')} value={query} onChange={(event) => onSearch(event.target.value)} />
      </div>
      <nav>
        {notes.map((note) => <div key={note.id} ref={(row) => { if (row) rows.current.set(note.id, row); else rows.current.delete(note.id); }}
          className={`pad-row ${note.pinned ? 'pinned' : ''}`} aria-current={note.id === current || undefined}>
          <button type="button" disabled={locked} onClick={() => onSelect(note.id)}>
            <span>{note.title}</span><small>{formatAgo(note.updated_at)}</small>
          </button>
          <div className="pad-row-actions">
            {note.id !== current && <IconButton icon="popout" size={16} label={t('Open in new window')} onClick={() => onWindow(note.id)} />}
            {/* The row is gone afterwards, so the focus needs a new home. */}
            <IconButton className="remove" icon="trash" size={16} label={t('Delete')} disabled={locked} onClick={() => { field.current?.focus({ preventScroll: true }); onDelete(note.id); }} />
            <IconButton className="pad-row-pin" icon={note.pinned ? 'pinned' : 'pin'} size={16} label={note.pinned ? t('Unpin') : t('Pin to top')} aria-pressed={note.pinned} onClick={() => onPin(note)} />
          </div>
        </div>)}
        {!notes.length && <p>{query ? t('Nothing found') : t('No notes yet')}</p>}
      </nav>
    </aside>
  </>;
}
