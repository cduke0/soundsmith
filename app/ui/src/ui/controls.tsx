// The small parts every screen is made of.

import { getCurrentWindow } from '@tauri-apps/api/window';
import { Minus, Search } from 'lucide-react';
import { useLayoutEffect, useRef, type ButtonHTMLAttributes, type ReactNode } from 'react';
import { inApp } from '../lib/call';

type Look = 'key' | 'plain' | 'bad' | 'big' | 'tiny' | 'icon' | 'on';
export interface BtnProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  /** Space-separated: `key` is the main action, `plain` has no background. */
  look?: Look | `${Look} ${Look}` | `${Look} ${Look} ${Look}`;
  tip?: string;
  /** A shortcut to show in the tip. */
  keys?: string;
}
export function Btn({ look = '' as Look, tip, keys, className = '', ...rest }: BtnProps) {
  return <button type="button" className={`btn ${look} ${className}`} data-tip={tip} data-keys={keys} aria-label={rest['aria-label'] ?? (look.includes('icon') ? tip : undefined)} {...rest} />;
}

export function Segmented<T extends string>({ value, options, onChange, label, full }: {
  value: T;
  options: [T, ReactNode, string?][];
  onChange: (v: T) => void;
  label: string;
  full?: boolean;
}) {
  return (
    <div
      className={`seg ${full ? 'full' : ''}`}
      role="radiogroup"
      aria-label={label}
      onKeyDown={(e) => {
        const by = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
        if (!by) return;
        e.preventDefault();
        e.stopPropagation();
        const next = (options.findIndex((o) => o[0] === value) + by + options.length) % options.length;
        (e.currentTarget.children[next] as HTMLElement).focus();
        onChange(options[next][0]);
      }}
    >
      {options.map(([key, text, tip]) => (
        <button key={key} type="button" role="radio" aria-checked={key === value} tabIndex={key === value ? 0 : -1} data-tip={tip} onClick={() => onChange(key)}>
          {text}
        </button>
      ))}
    </div>
  );
}

/** `list` is for a list that is moved through while the field has the keyboard: its id, and the id of the row that is on. */
export function SearchField({ value, onChange, placeholder, list }: { value: string; onChange: (v: string) => void; placeholder: string; list?: [string, string | undefined] }) {
  return (
    <label className="search grow">
      <Search size={14} />
      <input
        className="field"
        type="search"
        value={value}
        placeholder={placeholder}
        aria-label={placeholder}
        spellCheck={false}
        {...(list && { role: 'combobox', 'aria-expanded': true, 'aria-controls': list[0], 'aria-activedescendant': list[1] })}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Escape' && value) {
            e.stopPropagation();
            onChange('');
          }
        }}
      />
    </label>
  );
}

export const Chip = ({ on, onClick, children, tip }: { on: boolean; onClick: () => void; children: ReactNode; tip?: string }) => (
  <button type="button" className="chip" aria-pressed={on} onClick={onClick} data-tip={tip}>{children}</button>
);

export function Switch({ on, onChange, label, about }: { on: boolean; onChange: (on: boolean) => void; label: string; about?: ReactNode }) {
  return (
    <label className="switch">
      <input type="checkbox" role="switch" checked={on} onChange={(e) => onChange(e.target.checked)} />
      <i aria-hidden="true" />
      <span>
        <span style={{ fontWeight: 560 }}>{label}</span>
        {about && <span className="small dim" style={{ display: 'block' }}>{about}</span>}
      </span>
    </label>
  );
}

export function Slider({ value, min, max, step, onChange, onReset, label, show }: {
  value: number; min: number; max: number; step: number; onChange: (v: number) => void; onReset?: () => void; label: string; show?: (v: number) => string;
}) {
  return (
    <input
      type="range" className="slider" min={min} max={max} step={step} value={value} aria-label={label} aria-valuetext={show?.(value)}
      style={{ '--at': `${((value - min) / (max - min)) * 100}%` } as React.CSSProperties}
      onChange={(e) => onChange(+e.target.value)} onDoubleClick={onReset}
    />
  );
}

/** A box covers the title bar, so the window needs another way to be moved and put away. */
const WindowStrip = () => (
  <div className="window-strip" data-tauri-drag-region>
    <button type="button" tabIndex={-1} aria-label="Minimise" onClick={() => void getCurrentWindow().minimize()}><Minus size={15} /></button>
  </div>
);

/** A modal box. Closes with Escape or a click outside, unless `busy`. */
export function Dialog({ onClose, children, wide, busy, label }: { onClose: () => void; children: ReactNode; wide?: boolean; busy?: boolean; label: string }) {
  const ref = useRef<HTMLDialogElement>(null);
  const downOutside = useRef(false);
  useLayoutEffect(() => {
    const box = ref.current!;
    box.showModal();
    // A dialog focuses its first button by itself, which is often Cancel.
    box.querySelector<HTMLElement>('[data-first]')?.focus();
    // Closing it gives the keyboard back to where it was.
    return () => box.close();
  }, []);
  const outside = (e: React.PointerEvent) => e.target === ref.current;
  return (
    <dialog
      ref={ref} className={`box ${wide ? 'wide' : ''}`} aria-label={label}
      onCancel={(e) => {
        e.preventDefault();
        if (!busy) onClose();
      }}
      // The browser lets a second Escape through whatever the page says.
      onClose={() => {
        if (!ref.current || ref.current.open) return;
        if (busy) ref.current.showModal();
        else onClose();
      }}
      onPointerDown={(e) => (downOutside.current = outside(e))}
      onPointerUp={(e) => !busy && downOutside.current && outside(e) && onClose()}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (busy && e.key === 'Escape') e.preventDefault();
      }}
    >
      {/* A click on padding is still inside the box. */}
      <div style={{ margin: -20, padding: 20 }}>{children}</div>
      {inApp && <WindowStrip />}
    </dialog>
  );
}
