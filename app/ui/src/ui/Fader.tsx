// A mixer channel's fader. The bottom is off, and most of the travel is
// around 0 dB, where small changes matter.

import { useRef } from 'react';
import { db } from '../lib/format';

export const OFF = -60;
const ZERO = 0.68;
const LOW = -40;
const HIGH = 24;

export const toShare = (v: number) => (v <= OFF ? 0 : v <= 0 ? Math.max(0.04, 0.04 + ((v - LOW) / -LOW) * (ZERO - 0.04)) : ZERO + (v / HIGH) * (1 - ZERO));
export function fromShare(s: number): number {
  if (s < 0.025) return OFF;
  if (s <= ZERO) return Math.round(LOW + ((Math.max(s, 0.04) - 0.04) / (ZERO - 0.04)) * -LOW);
  return Math.round(((s - ZERO) / (1 - ZERO)) * HIGH);
}
const MARKS = [24, 12, 0, -10, -20, -40];

export function Fader({ value, onChange, label, mixed }: { value: number; onChange: (v: number) => void; label: string; mixed?: boolean }) {
  const track = useRef<HTMLDivElement>(null);
  const grab = useRef<number | null>(null);
  const share = toShare(value);
  const shareAt = (e: React.PointerEvent) => {
    const r = track.current!.getBoundingClientRect();
    return Math.min(1, Math.max(0, 1 - (e.clientY - r.top) / r.height));
  };
  const send = (v: number) => v !== value && onChange(v);
  return (
    <div
      className={`fader ${value !== 0 || mixed ? 'moved' : ''}`} role="slider" tabIndex={0} aria-orientation="vertical" aria-label={label} aria-valuemin={OFF} aria-valuemax={HIGH} aria-valuenow={value} aria-valuetext={mixed ? 'Mixed' : db(value)}
      onPointerDown={(e) => {
        if (e.button) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        // Grabbing the cap moves it from where it is. A click elsewhere jumps there.
        const on = shareAt(e);
        grab.current = Math.abs(on - share) < 0.07 ? on - share : 0;
        if (!grab.current) send(fromShare(on));
      }}
      onPointerMove={(e) => grab.current != null && send(fromShare(shareAt(e) - grab.current))}
      onLostPointerCapture={() => (grab.current = null)}
      onDoubleClick={() => send(0)}
      onKeyDown={(e) => {
        const by = { ArrowUp: 1, ArrowDown: -1, PageUp: 6, PageDown: -6 }[e.key];
        if (by) send(value <= OFF ? (by > 0 ? LOW : OFF) : value + by < LOW ? OFF : Math.min(HIGH, value + by));
        else if (e.key === 'Home') send(OFF);
        else if (e.key === 'Delete' || e.key === 'Backspace') send(0);
        else return;
        e.preventDefault();
        e.stopPropagation();
      }}
    >
      <div className="marks" aria-hidden="true">{MARKS.map((m) => <i key={m} className={m === 0 ? 'zero' : ''} style={{ bottom: `${toShare(m) * 100}%` }}>{m > 0 ? `+${m}` : m}</i>)}</div>
      <div className="slot" ref={track}><b style={{ bottom: `${share * 100}%` }} /></div>
    </div>
  );
}
