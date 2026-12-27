// One tooltip for the whole app. Anything with `data-tip` gets it. The first
// waits a moment; while moving along a row of buttons the next come at once.

import { useEffect, useRef } from 'react';

const WAIT = 450;
const WARM = 500;

export function Tips() {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const tip = ref.current!;
    let timer: ReturnType<typeof setTimeout>;
    let on: HTMLElement | null = null;
    let hidden = 0;
    const hide = () => {
      clearTimeout(timer);
      if (tip.classList.contains('show')) hidden = performance.now();
      tip.classList.remove('show');
      if (tip.matches(':popover-open')) tip.hidePopover();
      on = null;
    };
    const show = (el: HTMLElement) => {
      if (!el.isConnected) return;
      tip.textContent = el.dataset.tip!;
      if (el.dataset.keys) {
        const keys = document.createElement('kbd');
        keys.textContent = el.dataset.keys;
        tip.append(keys);
      }
      // A popover, so that it also lies above an open box.
      tip.showPopover();
      const r = el.getBoundingClientRect();
      const { offsetWidth: w, offsetHeight: h } = tip;
      const below = r.bottom + 8 + h < innerHeight;
      tip.style.left = `${Math.max(8, Math.min(r.left + r.width / 2 - w / 2, innerWidth - w - 8))}px`;
      tip.style.top = `${below ? r.bottom + 8 : r.top - 8 - h}px`;
      tip.classList.add('show');
    };
    const enter = (e: Event) => {
      const el = (e.target as Element).closest?.<HTMLElement>('[data-tip]') ?? null;
      if (el === on) return;
      hide();
      if (!el?.dataset.tip) return;
      on = el;
      timer = setTimeout(() => show(el), performance.now() - hidden < WARM ? 0 : WAIT);
    };
    const focus = (e: Event) => (e.target as Element).matches?.(':focus-visible') && enter(e);
    document.addEventListener('pointerover', enter);
    document.addEventListener('focusin', focus);
    for (const gone of ['pointerdown', 'keydown', 'wheel', 'focusout']) document.addEventListener(gone, hide, { passive: true, capture: true });
    return () => {
      document.removeEventListener('pointerover', enter);
      document.removeEventListener('focusin', focus);
      for (const gone of ['pointerdown', 'keydown', 'wheel', 'focusout']) document.removeEventListener(gone, hide, { capture: true });
    };
  }, []);
  return <div ref={ref} popover="manual" className="tip" role="tooltip" />;
}
