// A small menu that opens from a button, or where the mouse was right-clicked.

import { useEffect, useRef, useState, type ReactNode } from 'react';
import { Btn, type BtnProps } from './controls';

export type MenuItem = { label: string; icon?: ReactNode; run: () => void; bad?: boolean; off?: boolean } | null;
type Spot = { x: number; y: number; right?: boolean; up?: number };

export function Menu({ items, at, onClose }: { items: MenuItem[]; at: Spot; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = ref.current!;
    el.showPopover();
    const { offsetWidth: w, offsetHeight: h } = el;
    const x = at.right ? at.x - w : at.x;
    const below = at.y + h < innerHeight - 8;
    el.style.left = `${Math.max(8, Math.min(x, innerWidth - w - 8))}px`;
    el.style.top = `${below ? at.y : Math.max(8, (at.up ?? at.y) - h)}px`;
    el.style.transformOrigin = `${at.right ? 'right' : 'left'} ${below ? 'top' : 'bottom'}`;
    el.querySelector<HTMLElement>('button:not(:disabled)')?.focus();
  }, [at]);
  const move = (by: number) => {
    const all = [...ref.current!.querySelectorAll<HTMLElement>('button:not(:disabled)')];
    all[(all.indexOf(document.activeElement as HTMLElement) + by + all.length) % all.length]?.focus();
  };
  return (
    <div
      ref={ref} className="menu" popover="auto" role="menu"
      onToggle={(e) => (e as unknown as ToggleEvent).newState === 'closed' && onClose()}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === 'ArrowDown') move(1);
        else if (e.key === 'ArrowUp') move(-1);
        else return;
        e.preventDefault();
      }}
    >
      {items.map((item, i) =>
        item ? (
          <button key={i} type="button" role="menuitem" className={item.bad ? 'bad' : ''} disabled={item.off} onClick={() => { ref.current?.hidePopover(); item.run(); }}>
            {item.icon}{item.label}
          </button>
        ) : <hr key={i} />,
      )}
    </div>
  );
}

export function MenuButton({ items, ...rest }: { items: () => MenuItem[] } & BtnProps) {
  const [at, setAt] = useState<Spot | null>(null);
  return (
    <>
      <Btn
        aria-haspopup="menu" aria-expanded={!!at} {...rest}
        onClick={(e) => {
          e.stopPropagation();
          const r = e.currentTarget.getBoundingClientRect();
          setAt(at ? null : { x: r.right, y: r.bottom + 4, right: true, up: r.top - 4 });
        }}
      />
      {at && <Menu items={items()} at={at} onClose={() => setAt(null)} />}
    </>
  );
}
