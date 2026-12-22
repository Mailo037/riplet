import { createContext, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, type MouseEvent, type PointerEvent, type ReactNode } from 'react';
import { t } from '../i18n';
import { Button, Scroll } from './base';
import { Icon, type IconName } from './Icon';

export interface MenuItem { label: string; detail?: string; tooltip?: string; action?: ReactNode; icon?: IconName; checked?: boolean; danger?: boolean; disabled?: boolean; run: () => void }
interface Question { title: string; text: string; action: string }
type MenuAnchor = { x: number; y: number } | DOMRect;
interface Layers {
  openMenu: (items: MenuItem[], anchor: MenuAnchor) => void;
  toast: (text: string) => void;
  confirm: (question: Question) => Promise<boolean>;
}

const Context = createContext<Layers | null>(null);
export function useLayers() {
  const layers = useContext(Context);
  if (!layers) throw new Error('LayersProvider is missing.');
  return layers;
}

// Menu, question and toast live here once. They stay in the page and fade in and out.
export function LayersProvider({ children }: { children: ReactNode }) {
  const [menu, setMenu] = useState<{ items: MenuItem[]; anchor: MenuAnchor; open: boolean }>({ items: [], anchor: { x: 0, y: 0 }, open: false });
  const [note, setNote] = useState({ text: '', open: false });
  const [question, setQuestion] = useState<Question & { open: boolean }>({ title: '', text: '', action: '', open: false });
  const menuRef = useRef<HTMLDivElement>(null);
  const keepRef = useRef<HTMLButtonElement>(null);
  const doRef = useRef<HTMLButtonElement>(null);
  const before = useRef<HTMLElement | null>(null);
  const answer = useRef<((yes: boolean) => void) | null>(null);
  const timer = useRef(0);
  // This press on the menu's own button closed it. The click that follows must not open it again.
  const closedByPress = useRef(false);

  const layers = useMemo<Layers>(() => ({
    openMenu: (items, anchor) => {
      const closed = closedByPress.current;
      closedByPress.current = false;
      if (closed && 'bottom' in anchor) return;
      if (!menuRef.current?.contains(document.activeElement)) before.current = document.activeElement as HTMLElement | null;
      setMenu({ items, anchor, open: true });
    },
    toast: (text) => {
      window.clearTimeout(timer.current);
      setNote({ text, open: true });
      timer.current = window.setTimeout(() => setNote((old) => ({ ...old, open: false })), 1800);
    },
    confirm: (next) => {
      before.current = document.activeElement as HTMLElement | null;
      setQuestion({ ...next, open: true });
      return new Promise((resolve) => { answer.current?.(false); answer.current = resolve; });
    },
  }), []);

  const closeMenu = (refocus = true) => {
    setMenu((old) => old.open ? { ...old, open: false } : old);
    if (refocus) before.current?.focus();
  };
  const reply = (yes: boolean) => {
    setQuestion((old) => ({ ...old, open: false }));
    answer.current?.(yes);
    answer.current = null;
    before.current?.focus();
  };

  useLayoutEffect(() => {
    const element = menuRef.current;
    if (!menu.open || !element) return;
    const { anchor } = menu;
    let { x, y } = anchor;
    element.style.maxHeight = '';
    element.style.minWidth = '';
    if ('bottom' in anchor) {
      element.style.minWidth = `${anchor.width}px`;
      const above = anchor.top - 12;
      const below = innerHeight - anchor.bottom - 12;
      const flip = element.offsetHeight > below && above > below;
      element.style.maxHeight = `${flip ? above : below}px`;
      x = anchor.right - element.offsetWidth;
      y = flip ? anchor.top - element.offsetHeight - 4 : anchor.bottom + 4;
    }
    // Grows out of the place it was opened from.
    element.style.transformOrigin = 'bottom' in anchor ? `right ${y < anchor.y ? 'bottom' : 'top'}` : 'left top';
    element.style.left = `${Math.max(8, Math.min(x, innerWidth - element.offsetWidth - 8))}px`;
    element.style.top = `${Math.max(8, Math.min(y, innerHeight - element.offsetHeight - 8))}px`;
    (element.querySelector<HTMLElement>('[aria-checked=true]') ?? element.querySelector<HTMLElement>('button:not(:disabled)'))?.focus();
  }, [menu]);
  useEffect(() => {
    const forget = () => { closedByPress.current = false; };
    document.addEventListener('pointerdown', forget, true);
    document.addEventListener('keydown', forget, true);
    return () => {
      document.removeEventListener('pointerdown', forget, true);
      document.removeEventListener('keydown', forget, true);
    };
  }, []);
  useEffect(() => {
    if (!menu.open) return;
    const { anchor } = menu;
    const press = (event: globalThis.PointerEvent) => {
      const { clientX: x, clientY: y } = event;
      if (event.button === 0 && 'bottom' in anchor && x >= anchor.left && x <= anchor.right && y >= anchor.top && y <= anchor.bottom) closedByPress.current = true;
      outside(event);
    };
    const outside = (event: Event) => { if (!(event.target instanceof Node && menuRef.current?.contains(event.target))) closeMenu(false); };
    const scroll = (event: Event) => {
      // A long file path scrolls back to its start on blur, without moving the menu anchor.
      if (event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement) return;
      outside(event);
    };
    const leave = () => closeMenu(false);
    document.addEventListener('pointerdown', press, true);
    document.addEventListener('scroll', scroll, true);
    window.addEventListener('resize', leave);
    window.addEventListener('blur', leave);
    return () => {
      document.removeEventListener('pointerdown', press, true);
      document.removeEventListener('scroll', scroll, true);
      window.removeEventListener('resize', leave);
      window.removeEventListener('blur', leave);
    };
  }, [menu.open, menu.anchor]);
  useEffect(() => { if (question.open) keepRef.current?.focus(); }, [question.open]);

  return <Context.Provider value={layers}>
    {children}
    <div ref={menuRef} className={`menu ${menu.open ? 'on' : ''}`} role="menu" inert={!menu.open} onContextMenu={(event) => event.preventDefault()} onPointerMove={(event) => {
      // Scrolling with the keyboard also reports a move, but without any distance.
      if (event.pointerType === 'touch' || (!event.movementX && !event.movementY)) return;
      const button = (event.target as Element).closest<HTMLElement>('button:not(:disabled)');
      if (button && button !== document.activeElement) button.focus({ preventScroll: true });
    }} onKeyDown={(event) => {
      const buttons = [...event.currentTarget.querySelectorAll<HTMLElement>('button:not(:disabled)')];
      const at = buttons.indexOf(document.activeElement as HTMLElement);
      const step = { ArrowDown: at + 1, ArrowUp: at - 1 + buttons.length, Home: 0, End: buttons.length - 1 }[event.key];
      if (step !== undefined) { event.preventDefault(); buttons[step % buttons.length]?.focus(); }
      // In long menus, a letter jumps to the next entry that starts with it.
      if (event.key.length === 1 && event.key !== ' ' && !event.ctrlKey && !event.altKey && !event.metaKey) {
        const key = event.key.toLowerCase();
        const next = [...buttons.slice(at + 1), ...buttons.slice(0, at + 1)].find((button) => button.dataset.label?.toLowerCase().startsWith(key));
        if (next) { event.preventDefault(); next.focus(); }
      }
      if (event.key === 'Escape' || event.key === 'Tab') { event.preventDefault(); event.stopPropagation(); closeMenu(); }
    }}>
      <Scroll>{(() => {
        const hasIcons = menu.items.some((item) => item.icon || item.checked !== undefined);
        return menu.items.map((item) => <button key={item.label} type="button" data-label={item.label} data-tooltip={item.tooltip} disabled={item.disabled} className={item.danger ? 'danger' : ''}
          role={item.checked === undefined ? 'menuitem' : 'menuitemradio'} aria-checked={item.checked}
          onClick={() => { closeMenu(); item.run(); }}>
          {hasIcons && <span className="menu-icon">{item.icon ? <Icon name={item.icon} size={16} /> : item.checked && <Icon name="check" size={16} />}</span>}
          <span>{item.label}{item.detail && <small className="menu-detail">{item.detail}</small>}</span>
          {item.action && <span className="menu-action">{item.action}</span>}
          {hasIcons && item.icon && <span className="menu-check">{item.checked && <Icon name="check" size={16} />}</span>}
        </button>);
      })()}</Scroll>
    </div>
    <div className={`shade ${question.open ? 'on' : ''}`} inert={!question.open} onPointerDown={(event) => { if (event.target === event.currentTarget) reply(false); }} onKeyDown={(event) => {
      if (event.key === 'Escape') reply(false);
      if (event.key === 'Tab') { event.preventDefault(); (document.activeElement === keepRef.current ? doRef : keepRef).current?.focus(); }
    }}>
      <div className="question" role="alertdialog" aria-modal="true" aria-labelledby="question-title" aria-describedby="question-text">
        <strong id="question-title">{question.title}</strong><p id="question-text">{question.text}</p>
        <div className="actions"><Button ref={keepRef} onClick={() => reply(false)}>{t('Keep')}</Button><Button ref={doRef} kind="danger" onClick={() => reply(true)}>{question.action}</Button></div>
      </div>
    </div>
    <div className={`toast ${note.open ? 'on' : ''}`} role="status">{note.text}</div>
  </Context.Provider>;
}

// Right click and long press open the same menu.
export function useItemMenu(items: () => MenuItem[]) {
  const { openMenu } = useLayers();
  const timer = useRef(0);
  const held = useRef(false);
  const stop = () => window.clearTimeout(timer.current);
  return {
    onContextMenu: (event: MouseEvent<HTMLElement>) => {
      event.preventDefault();
      if (held.current) return;
      const box = event.currentTarget.getBoundingClientRect();
      const keyboard = !event.clientX && !event.clientY;
      openMenu(items(), keyboard ? { x: box.left + 16, y: box.top + 32 } : { x: event.clientX, y: event.clientY });
    },
    onPointerDown: (event: PointerEvent<HTMLElement>) => {
      held.current = false;
      if (event.pointerType !== 'touch') return;
      const { clientX, clientY } = event;
      timer.current = window.setTimeout(() => { held.current = true; openMenu(items(), { x: clientX, y: clientY }); }, 470);
    },
    onPointerUp: stop,
    onPointerCancel: stop,
    onPointerMove: (event: PointerEvent<HTMLElement>) => { if (Math.hypot(event.movementX, event.movementY) > 4) stop(); },
    onClickCapture: (event: MouseEvent<HTMLElement>) => { if (held.current) { event.preventDefault(); event.stopPropagation(); held.current = false; } },
  };
}
