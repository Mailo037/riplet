import { getCurrentWindow } from '@tauri-apps/api/window';
import { useCallback, useEffect, useRef, useState } from 'react';
import { t } from './i18n';
import { api, desktopAvailable, errorMessage, type Note } from './ipc';

// The first window only hides when it is closed, and starts with the latest note. Every further one ends.
export const firstWindow = !desktopAvailable || getCurrentWindow().label === 'scratchpad';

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

  // One note is open in one window only, or two windows would overwrite each other.
  const claim = useCallback(() => { api.claimNote(current.current.id).catch(() => { /* Only a second window would notice. */ }); }, []);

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
          const added = note.id === null;
          note.id = await api.saveNote(note.id, content);
          if (added && note === current.current) claim();
        }
        setSaveError(null);
      } catch (cause) {
        // Newer text wins. Everything else waits for the next try.
        for (const [note, content] of changes) if (!unsaved.current.has(note)) unsaved.current.set(note, content);
        setSaveError(t('Could not save: {reason}', { reason: errorMessage(cause) }));
        return;
      }
      await reload().catch(() => { /* The note itself is saved. */ });
    });
    return queue.current;
  }, [reload, claim]);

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
    claim();
  }, [claim]);

  const create = useCallback(() => {
    void flush();
    show({ id: null }, '');
  }, [flush, show]);

  // A note that is open elsewhere stays there. Its window comes to the front if `focus` is set.
  const select = useCallback(async (id: number, focus = true) => {
    if (current.current.id === id) return true;
    const asked = ++request.current;
    await flush();
    try {
      if (!await api.claimNote(id, focus)) return false;
      const content = await api.getNote(id);
      if (asked === request.current) { show({ id }, content); return true; }
    } catch (cause) { setError(errorMessage(cause)); }
    claim();
    return false;
  }, [flush, show, claim, setError]);

  // Runs after everything that is still being saved.
  const run = useCallback((failure: string, job: () => Promise<unknown>) => {
    queue.current = queue.current.then(async () => { await job(); await reload(); })
      .catch((cause: unknown) => setError(`${failure}: ${errorMessage(cause)}`));
  }, [reload, setError]);

  const pin = useCallback((id: number, pinned: boolean) => run(t('Could not pin'), () => api.pinNote(id, pinned)), [run]);

  // Deletes any note and returns what brings it back. In place of the one on screen, the note below opens.
  const remove = useCallback((id: number | null) => {
    const note = current.current;
    const at = list.findIndex((item) => item.id === id);
    const pinned = !!list[at]?.pinned;
    if (id !== null && id !== note.id) {
      let content = '';
      run(t('Could not delete'), async () => { content = await api.getNote(id); await api.deleteNote(id); });
      return () => run(t('Could not restore'), async () => {
        if (!content) return;
        await api.saveNote(id, content);
        if (pinned) await api.pinNote(id, true);
      });
    }
    const content = text ?? '';
    unsaved.current.delete(note);
    const next = at < 0 ? list[0] : list[at + 1] ?? list[at - 1];
    show({ id: null }, '');
    run(t('Could not delete'), async () => { if (note.id !== null) await api.deleteNote(note.id); });
    if (next) void select(next.id, false);
    return () => {
      void flush();
      show(note, content);
      update(content);
      void flush();
      if (pinned && note.id !== null) pin(note.id, true);
    };
  }, [list, text, run, select, show, update, flush, pin]);

  useEffect(() => {
    if (!desktopAvailable) return;
    let active = true;
    const failed = (cause: unknown) => { if (active) setError(errorMessage(cause)); };
    Promise.all([reload(), api.windowNote()]).then(async ([notes, wanted]) => {
      // Pinned notes come first in the list, but the latest one opens.
      const latest = firstWindow ? notes.reduce<Note | null>((last, note) => last && last.updated_at >= note.updated_at ? last : note, null) : null;
      let id = wanted ?? latest?.id ?? null;
      if (id !== null && !await api.claimNote(id)) id = null;
      const content = id === null ? '' : await api.getNote(id);
      if (active) show({ id }, content);
    }).catch(failed);
    const changes = api.onNotesChange(({ by, deleted }) => {
      const window = getCurrentWindow();
      if (!active || by === window.label) return;
      if (deleted !== null && deleted === current.current.id) {
        unsaved.current.delete(current.current);
        if (!firstWindow) { void window.destroy(); return; }
        show({ id: null }, '');
      }
      reload().catch(failed);
    }).catch(failed);
    // A window that ends has to save first. If that fails, it stays and says so.
    const closing = firstWindow ? null : getCurrentWindow().onCloseRequested(async (event) => {
      await flush();
      if (unsaved.current.size) event.preventDefault();
    }).catch(failed);
    const save = () => void flush();
    // A hidden window sleeps and may have missed that its note was deleted.
    const wake = () => {
      const note = current.current;
      reload().catch(failed);
      if (note.id !== null && !unsaved.current.size) {
        api.getNote(note.id).catch((cause: unknown) => {
          if (active && note === current.current && cause === 'This note no longer exists.') show({ id: null }, '');
        });
      }
    };
    window.addEventListener('blur', save);
    window.addEventListener('focus', wake);
    return () => {
      active = false;
      window.removeEventListener('blur', save);
      window.removeEventListener('focus', wake);
      void changes.then((stop) => stop?.());
      void closing?.then((stop) => stop?.());
      save();
    };
  }, [reload, flush, show, setError]);

  const find = useCallback((value: string) => {
    search.current = value;
    setQuery(value);
    reload().catch((cause: unknown) => setError(errorMessage(cause)));
  }, [reload, setError]);

  return { list, query, find, open, text, update, flush, create, select, pin, remove, saveError };
}
