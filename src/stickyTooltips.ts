import { useEffect } from 'react';

export function useStickyTooltips() {
  useEffect(() => {
    const tip = document.createElement('div');
    tip.className = 'sticky-tooltip';
    tip.id = 'riplet-tooltip';
    tip.setAttribute('role', 'tooltip');
    const label = document.createElement('span');
    label.className = 'sticky-tooltip-label';
    tip.append(label);
    document.body.append(tip);
    let control: HTMLElement | null = null;
    let anchor: HTMLElement | null = null;
    let timer = 0;
    let grace = 0;
    const find = (target: EventTarget | null) => target instanceof Element ? target.closest<HTMLElement>('[data-tooltip]') : null;
    const neighbours = (a: HTMLElement | null, b: HTMLElement | null) => !!a && !!b && a !== b && a.parentElement === b.parentElement;
    const unlink = () => {
      if (!anchor) return;
      const ids = (anchor.getAttribute('aria-describedby') ?? '').split(' ').filter(id => id && id !== tip.id);
      if (ids.length) anchor.setAttribute('aria-describedby', ids.join(' ')); else anchor.removeAttribute('aria-describedby');
    };
    const drop = () => { unlink(); anchor = null; tip.classList.remove('visible'); };
    const hide = () => { clearTimeout(timer); clearTimeout(grace); drop(); };
    const show = (next: HTMLElement, travel: boolean) => {
      const text = next.dataset.tooltip;
      if (!text || !next.isConnected) { hide(); return; }
      const sidebar = next.closest('.sidebar');
      if (next.classList.contains('nav-link') && sidebar && !sidebar.closest('.sidebar-collapsed')) { hide(); return; }
      // Beside the sidebar and menus, so the tip never covers the next row.
      // A menu is still growing while it opens, so its final place comes from its layout.
      const menu = next.closest<HTMLElement>('.menu');
      const beside = sidebar ?? menu;
      const box = next.getBoundingClientRect();
      const left = menu ? menu.offsetLeft : box.left;
      const right = menu ? left + menu.offsetWidth : box.right;
      const from = travel ? tip.getBoundingClientRect() : null;
      label.textContent = text;
      const size = tip.getBoundingClientRect();
      const maxX = Math.max(8, innerWidth - size.width - 8);
      const maxY = Math.max(8, innerHeight - size.height - 8);
      let x = beside ? right + 12 : box.left + (box.width - size.width) / 2;
      let y = beside ? box.top + (box.height - size.height) / 2 : box.bottom + 8;
      if (beside && x > maxX) x = left - size.width - 12;
      if (!beside && y > maxY) y = box.top - size.height - 8;
      x = Math.max(8, Math.min(Math.round(x), maxX));
      y = Math.max(8, Math.min(Math.round(y), maxY));
      label.classList.add('no-anim');
      label.style.transform = `translate3d(${from ? x - from.left : 0}px, ${from ? y - from.top : 0}px, 0)`;
      label.style.opacity = from ? '0' : '1';
      void label.offsetWidth;
      label.classList.remove('no-anim');
      label.style.transform = 'translate3d(0, 0, 0)';
      label.style.opacity = '1';
      if (!travel) tip.classList.add('no-anim');
      tip.style.transform = `translate3d(${x}px, ${y}px, 0)`;
      if (!travel) { void tip.offsetWidth; tip.classList.remove('no-anim'); }
      unlink();
      anchor = next;
      const ids = new Set((next.getAttribute('aria-describedby') ?? '').split(' ').filter(Boolean));
      ids.add(tip.id);
      next.setAttribute('aria-describedby', [...ids].join(' '));
      tip.classList.add('visible');
    };
    const enter = (next: HTMLElement, immediate: boolean) => {
      if (control === next && anchor === next) return;
      control = next;
      clearTimeout(timer); clearTimeout(grace);
      const travel = tip.classList.contains('visible') && neighbours(anchor, next);
      if (travel || immediate) show(next, travel);
      else { drop(); timer = window.setTimeout(() => show(next, false), 350); }
    };
    const leave = (event: PointerEvent | FocusEvent) => {
      const previous = find(event.target);
      if (!previous || previous.contains(event.relatedTarget as Node | null)) return;
      control = null;
      clearTimeout(timer);
      if (neighbours(anchor, find(event.relatedTarget))) return;
      clearTimeout(grace);
      grace = window.setTimeout(drop, 90);
    };
    const onPointer = (event: PointerEvent) => {
      if (event.pointerType === 'touch' || !matchMedia('(hover: hover)').matches) return;
      const next = find(event.target);
      if (next) enter(next, false);
    };
    const onFocus = (event: FocusEvent) => {
      const next = find(event.target);
      if (next?.matches(':focus-visible')) enter(next, true);
    };
    const onKey = (event: KeyboardEvent) => { if (event.key === 'Escape') hide(); };
    // A click may change a label, close a view or fold the rail under the tip.
    document.addEventListener('pointerover', onPointer);
    document.addEventListener('pointerout', leave);
    document.addEventListener('focusin', onFocus);
    document.addEventListener('focusout', leave);
    document.addEventListener('pointerdown', hide, true);
    document.addEventListener('keydown', onKey);
    window.addEventListener('scroll', hide, true);
    window.addEventListener('resize', hide);
    return () => {
      hide(); tip.remove();
      document.removeEventListener('pointerover', onPointer);
      document.removeEventListener('pointerout', leave);
      document.removeEventListener('focusin', onFocus);
      document.removeEventListener('focusout', leave);
      document.removeEventListener('pointerdown', hide, true);
      document.removeEventListener('keydown', onKey);
      window.removeEventListener('scroll', hide, true);
      window.removeEventListener('resize', hide);
    };
  }, []);
}
