import { useRef, useState } from 'react';

export interface KnobProps {
  name: string;
  value: number;
  min: number;
  max: number;
  step: number;
  /** Where double-click goes back to, and where the arc starts. */
  rest?: number;
  show: (v: number) => string;
  hint?: string;
  /** Makes low values finer, for things like Hz. */
  curve?: number;
  disabled?: boolean;
  onChange: (v: number) => void;
}

/** Reads what was typed the way it is shown: 62 in a knob with percents, 1.2k in one with Hz. */
export function typed(text: string, percent: boolean): number {
  const v = parseFloat(text.replace(',', '.'));
  if (/\d\s*k/i.test(text)) return v * 1000;
  return percent ? v / 100 : v;
}

const SWEEP = 270;
const point = (deg: number, r: number) => {
  const a = ((deg - 90) * Math.PI) / 180;
  return [22 + r * Math.cos(a), 22 + r * Math.sin(a)];
};
function arc(from: number, to: number, r: number) {
  const [a, b] = from < to ? [from, to] : [to, from];
  const [x1, y1] = point(a, r);
  const [x2, y2] = point(b, r);
  return `M${x1.toFixed(2)} ${y1.toFixed(2)}A${r} ${r} 0 ${b - a > 180 ? 1 : 0} 1 ${x2.toFixed(2)} ${y2.toFixed(2)}`;
}

/** Drag up or down, use the arrow keys, or click the number to type. The wheel only scrolls the page. */
export function Knob({ name, value, min, max, step, rest = 0, show, hint, curve = 1, disabled, onChange }: KnobProps) {
  const [typing, setTyping] = useState(false);
  const drag = useRef<{ y: number; at: number } | null>(null);
  const toShare = (v: number) => Math.pow((v - min) / (max - min), 1 / curve);
  const snap = (v: number) => {
    const s = Math.round((v - min) / step) * step + min;
    return Math.min(max, Math.max(min, +s.toFixed(4)));
  };
  const fromShare = (s: number) => snap(min + Math.pow(Math.min(1, Math.max(0, s)), curve) * (max - min));
  const share = toShare(value);
  const angle = (s: number) => -SWEEP / 2 + s * SWEEP;
  const moved = Math.abs(value - rest) > step / 2;
  const send = (v: number) => v !== value && onChange(v);
  const nudge = (by: number) => send(curve === 1 ? snap(value + by * step) : fromShare(share + by * 0.02));
  const percent = show(max).endsWith('%');
  const [mx, my] = point(angle(share), 7);
  const [nx, ny] = point(angle(share), 13);

  return (
    <div className={`knob ${moved ? 'moved' : ''}`} data-tip={hint} style={disabled ? { opacity: 0.4, pointerEvents: 'none' } : undefined}>
      <svg
        className="dial"
        viewBox="0 0 44 44"
        role="slider"
        tabIndex={disabled ? -1 : 0}
        aria-label={name}
        aria-valuemin={min}
        aria-valuemax={max}
        aria-valuenow={value}
        aria-valuetext={show(value)}
        onPointerDown={(e) => {
          if (e.button) return;
          e.currentTarget.setPointerCapture(e.pointerId);
          drag.current = { y: e.clientY, at: share };
        }}
        onPointerMove={(e) => {
          const d = drag.current;
          if (!d) return;
          // Shift gives fine control.
          const by = (d.y - e.clientY) / (e.shiftKey ? 900 : 180);
          drag.current = { y: e.clientY, at: d.at + by };
          send(fromShare(d.at + by));
        }}
        onLostPointerCapture={() => (drag.current = null)}
        onDoubleClick={() => send(rest)}
        onKeyDown={(e) => {
          const by = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1, PageUp: 10, PageDown: -10 }[e.key];
          if (by) nudge(by);
          else if (e.key === 'Home') send(min);
          else if (e.key === 'End') send(max);
          else if (e.key === 'Delete' || e.key === 'Backspace') send(rest);
          else return;
          e.preventDefault();
          e.stopPropagation();
        }}
      >
        <path className="track" d={arc(-SWEEP / 2, SWEEP / 2, 19.5)} />
        {moved && <path className="value" d={arc(angle(toShare(rest)), angle(share), 19.5)} />}
        <circle className="cap" cx="22" cy="22" r="14.5" />
        <path className="mark" d={`M${mx} ${my}L${nx} ${ny}`} />
      </svg>
      <span className="name">{name}</span>
      {typing ? (
        <input
          className="read"
          autoFocus
          defaultValue={percent ? Math.round(value * 100) : +value.toFixed(3)}
          aria-label={`${name} value`}
          onFocus={(e) => e.target.select()}
          onBlur={(e) => {
            const v = typed(e.target.value, percent);
            if (Number.isFinite(v)) send(snap(v));
            setTyping(false);
          }}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === 'Enter') e.currentTarget.blur();
            if (e.key === 'Escape') setTyping(false);
          }}
        />
      ) : (
        <button className="read" tabIndex={-1} onClick={() => setTyping(true)} aria-label={`Type a value for ${name}`}>
          {show(value)}
        </button>
      )}
    </div>
  );
}
