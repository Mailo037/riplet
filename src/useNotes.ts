import { useCallback, useEffect, useRef, useState } from 'react';
import { api, desktopAvailable, errorMessage, type Note } from './ipc';

// A new note has no id until its first save.
export interface OpenNote { id: number | null }

// The notes on disk and the one on screen. Every change is saved shortly after it was made.
export function useNotes(setError: (message: string | null) => void) {
  const [list, setList] = useState<Note[]>([]);
  const [query, setQuery] = useState('');
  const [open, setOpen] = useState<OpenNote>({ id: null });
  const [text, setText] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const current = useRef(open);
  const search = useRef('');
  const unsaved = useRef(new Map<OpenNote, string>());
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const timer = useRef(0);
  const request = useRef(0);

  const reload = useCallback(async () => {
    const asked = search.current;
    const next = await api.listNotes(asked);
    if (asked === search.current) setList(next);
    return next;
  }, []);

  const flush = useCallback(() => {
    window.clearTimeout(timer.current);
    if (!unsaved.current.size) return queue.current;
    const changes = [...unsaved.current];
    unsaved.current.clear();
    queue.current = queue.current.then(async () => {
      try {
        for (const [note, content] of changes) {
          if (note.id === null && !content.trim()) continue;
          note.id = await api.saveNote(note.id, content);
        }
        setSaveError(null);
      } catch (cause) {
        // Newer text wins. Everything else waits for the next try.
        for (const [note, content] of changes) if (!unsaved.current.has(note)) unsaved.current.set(note, content);
        setSaveError(`Could not save: ${errorMessage(cause)}`);
        return;
      }
      await reload().catch(() => { /* The note itself is saved. */ });
    });
    return queue.current;
  }, [reload]);

  const update = useCallback((value: string) => {
    setText(value);
    unsaved.current.set(current.current, value);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => void flush(), 400);
  }, [flush]);

  const show = useCallback((note: OpenNote, content: string) => {
    request.current += 1;
    current.current = note;
    setOpen(note);
    setText(content);
  }, []);

  const create = useCallback(() => {
    void flush();
    show({ id: null }, '');
  }, [flush, show]);

  const select = useCallback(async (id: number) => {
    if (current.current.id === id) return true;
    const asked = ++request.current;
    await flush();
    try {
      const content = await api.getNote(id);
      if (asked !== request.current) return false;
      show({ id }, content);
      return true;
    } catch (cause) { setError(errorMessage(cause)); return false; }
  }, [flush, show, setError]);

  // Opens the note below, and returns what brings the deleted one back.
  const remove = useCallback((content: string) => {
    const note = current.current;
    unsaved.current.delete(note);
    const at = list.findIndex((item) => item.id === note.id);
    const next = at < 0 ? list[0] : list[at + 1] ?? list[at - 1];
    show({ id: null }, '');
    queue.current = queue.current.then(async () => {
      if (note.id !== null) await api.deleteNote(note.id);
      await reload();
    }).catch((cause: unknown) => setError(`Could not delete: ${errorMessage(cause)}`));
    if (next) void select(next.id);
    return () => { void flush(); show(note, content); update(content); void flush(); };
  }, [list, reload, select, show, update, flush, setError]);

  useEffect(() => {
    if (!desktopAvailable) return;
    let active = true;
    reload().then(async ([latest]) => {
      const content = latest ? await api.getNote(latest.id) : '';
      if (active) show({ id: latest?.id ?? null }, content);
    }).catch((cause: unknown) => { if (active) setError(errorMessage(cause)); });
    const save = () => void flush();
    window.addEventListener('blur', save);
    return () => { active = false; window.removeEventListener('blur', save); save(); };
  }, [reload, flush, show, setError]);

  const find = useCallback((value: string) => {
    search.current = value;
    setQuery(value);
    reload().catch((cause: unknown) => setError(errorMessage(cause)));
  }, [reload, setError]);

  return { list, query, find, open, text, update, flush, create, select, remove, saveError };
}
