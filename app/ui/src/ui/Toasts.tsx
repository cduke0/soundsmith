import { X } from 'lucide-react';
import { useLayoutEffect, useRef } from 'react';
import { dropToast, useApp } from '../lib/store';

export function Toasts() {
  const toasts = useApp((s) => s.toasts);
  const ref = useRef<HTMLDivElement>(null);
  // Only a popover can lie on top of an open box, and only if it was opened later.
  useLayoutEffect(() => {
    const el = ref.current!;
    const open = el.matches(':popover-open');
    if (open && (!toasts.length || document.querySelector('dialog[open]'))) el.hidePopover();
    if (toasts.length && !el.matches(':popover-open')) el.showPopover();
  }, [toasts]);
  return (
    <div ref={ref} popover="manual" className="toasts" role="status" aria-live="polite">
      {toasts.map((t) => (
        <div key={t.id} className={`toast ${t.bad ? 'bad' : ''}`}>
          <span>{t.text}</span>
          {t.action && <button onClick={() => { t.action!.run(); dropToast(t.id); }}>{t.action.label}</button>}
          {t.bad && <button aria-label="Close message" onClick={() => dropToast(t.id)}><X size={14} style={{ display: 'block' }} /></button>}
        </div>
      ))}
    </div>
  );
}
