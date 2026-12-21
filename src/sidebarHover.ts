import { useEffect, type RefObject } from 'react';

export function useSidebarHover(ref: RefObject<HTMLElement | null>, overlay: boolean) {
  useEffect(() => {
    const list = ref.current;
    if (!list || overlay) return;
    const pill = document.createElement('span');
    pill.className = 'nav-hover-pill';
    pill.setAttribute('aria-hidden', 'true');
    list.append(pill);
    let row: HTMLElement | null = null;
    let pointer: { x: number; y: number } | null = null;
    let frame = 0;
    const find = (target: EventTarget | null) => {
      const next = target instanceof Element ? target.closest<HTMLElement>('.nav-link') : null;
      return next && list.contains(next) ? next : null;
    };
    const hide = () => {
      row?.removeAttribute('data-pill-target');
      row = null;
      list.classList.remove('is-hovering');
      pill.classList.remove('visible');
    };
    const move = (next: HTMLElement) => {
      const first = !row || row.parentElement !== next.parentElement;
      if (row !== next) row?.removeAttribute('data-pill-target');
      if (first) pill.classList.add('no-anim');
      const box = next.getBoundingClientRect();
      const parent = list.getBoundingClientRect();
      pill.style.transform = `translate3d(${box.left - parent.left}px, ${box.top - parent.top + list.scrollTop}px, 0)`;
      pill.style.width = `${box.width}px`;
      pill.style.height = `${box.height}px`;
      if (first) { void pill.offsetWidth; pill.classList.remove('no-anim'); }
      row = next;
      list.classList.add('is-hovering');
      row.setAttribute('data-pill-target', '');
      pill.classList.toggle('pill-active', next.getAttribute('aria-current') === 'page');
      pill.classList.add('visible');
    };
    const track = (target: EventTarget | null) => {
      const next = find(target);
      if (next) move(next);
      // Keep the travelling surface through the gaps between sibling rows.
      // Leaving this group, including heading towards the footer, releases it.
      else if (!(row && target instanceof Node && row.parentElement?.contains(target))) hide();
    };
    const retarget = () => {
      if (pointer) {
        track(document.elementFromPoint(pointer.x, pointer.y));
      } else if (row) move(row);
    };
    const onPointer = (event: PointerEvent) => {
      if (event.pointerType === 'touch') return;
      pointer = { x: event.clientX, y: event.clientY };
      track(event.target);
    };
    const onLeave = () => {
      pointer = null;
      const focused = find(document.activeElement);
      if (focused?.matches(':focus-visible')) move(focused); else hide();
    };
    const onFocus = (event: FocusEvent) => {
      if (pointer) return;
      const next = find(event.target);
      if (next?.matches(':focus-visible')) move(next);
    };
    const onBlur = (event: FocusEvent) => {
      if (!pointer && !find(event.relatedTarget)) hide();
    };
    const onLayoutStart = (event: TransitionEvent) => {
      if (event.target !== list || event.propertyName !== 'width' || frame) return;
      // Follow the sidebar's real width each frame rather than adding a second
      // width animation that trails behind its layout.
      pill.classList.add('layout-tracking');
      const update = () => { retarget(); frame = requestAnimationFrame(update); };
      frame = requestAnimationFrame(update);
    };
    const onLayoutEnd = (event: TransitionEvent) => {
      if (event.target !== list || event.propertyName !== 'width') return;
      cancelAnimationFrame(frame);
      frame = 0;
      retarget();
      pill.classList.remove('layout-tracking');
    };
    const observer = new ResizeObserver(retarget);
    observer.observe(list);
    const selectionObserver = new MutationObserver(retarget);
    selectionObserver.observe(list, { subtree: true, attributes: true, attributeFilter: ['aria-current'] });
    list.addEventListener('pointerover', onPointer);
    list.addEventListener('pointermove', onPointer);
    list.addEventListener('pointerleave', onLeave);
    list.addEventListener('focusin', onFocus);
    list.addEventListener('focusout', onBlur);
    list.addEventListener('transitionrun', onLayoutStart);
    list.addEventListener('transitionend', onLayoutEnd);
    list.addEventListener('transitioncancel', onLayoutEnd);
    document.addEventListener('scroll', retarget, true);
    window.addEventListener('resize', retarget);
    return () => {
      hide();
      cancelAnimationFrame(frame);
      pill.remove();
      observer.disconnect();
      selectionObserver.disconnect();
      list.removeEventListener('pointerover', onPointer);
      list.removeEventListener('pointermove', onPointer);
      list.removeEventListener('pointerleave', onLeave);
      list.removeEventListener('focusin', onFocus);
      list.removeEventListener('focusout', onBlur);
      list.removeEventListener('transitionrun', onLayoutStart);
      list.removeEventListener('transitionend', onLayoutEnd);
      list.removeEventListener('transitioncancel', onLayoutEnd);
      document.removeEventListener('scroll', retarget, true);
      window.removeEventListener('resize', retarget);
    };
  }, [ref, overlay]);
}
