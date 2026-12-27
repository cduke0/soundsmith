// Dragging a sound from a list onto a gun. Windows gives file drops to the app
// only when the page's own drag and drop is off, so this uses the pointer.

import type { Source } from './api';
import { targetAt } from './files';
import { useSounds } from './store';

const FAR_ENOUGH = 6;

/** Put on `onPointerDown`. A press that does not move stays a click. */
export function dragSound(e: React.PointerEvent, name: string, sources: () => Source[], dropOn: (target: string, sources: Source[]) => void = useSounds) {
  if (e.button || (e.target as Element).closest('button')) return;
  const from = { x: e.clientX, y: e.clientY };
  let ghost: HTMLElement | null = null;
  let over: HTMLElement | null = null;
  const mark = (el: HTMLElement | null) => {
    if (el === over) return;
    over?.classList.remove('drop-on');
    el?.classList.add('drop-on');
    over = el;
  };
  const move = (m: PointerEvent) => {
    if (!ghost) {
      if (Math.hypot(m.clientX - from.x, m.clientY - from.y) < FAR_ENOUGH) return;
      ghost = document.createElement('div');
      ghost.className = 'ghost';
      ghost.textContent = name;
      document.body.append(ghost);
      document.body.classList.add('dragging');
    }
    ghost.style.transform = `translate(${m.clientX + 12}px, ${m.clientY + 10}px)`;
    mark(targetAt(m.clientX, m.clientY));
  };
  const end = (m: Event) => {
    removeEventListener('pointermove', move);
    removeEventListener('pointerup', end);
    removeEventListener('pointercancel', end);
    removeEventListener('keydown', escape, true);
    const target = over?.dataset.drop;
    mark(null);
    if (!ghost) return;
    ghost.remove();
    document.body.classList.remove('dragging');
    // The click that follows belongs to the drag, not to what is under it.
    addEventListener('click', swallow, { capture: true, once: true });
    setTimeout(() => removeEventListener('click', swallow, true));
    if (m.type === 'pointerup' && target) dropOn(target, sources());
  };
  const escape = (k: KeyboardEvent) => k.key === 'Escape' && (k.stopPropagation(), end(k));
  addEventListener('pointermove', move);
  addEventListener('pointerup', end);
  addEventListener('pointercancel', end);
  addEventListener('keydown', escape, true);
}
const swallow = (e: Event) => {
  e.stopPropagation();
  e.preventDefault();
};
