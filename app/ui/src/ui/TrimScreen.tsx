// The big waveform: drag the edges to trim, the dots to fade, scroll to zoom.

import { useEffect, useRef, useState } from 'react';
import type { SoundId } from '../lib/api';
import { seconds as time } from '../lib/format';
import { outlineOf, useOutline } from '../lib/outlines';
import { Wave } from './Wave';

export interface Cut {
  start: number;
  end: number | null;
  fade_in: number;
  fade_out: number;
}
interface Props {
  file: SoundId;
  cut: Cut;
  onCut: (cut: Partial<Cut>, join: string) => void;
  /** Where playback is in the source, in seconds. */
  head?: number | null;
  reverse?: boolean;
}

const LEAST = 0.01;
type Grip = 'start' | 'end' | 'fade_in' | 'fade_out' | 'new';

/** Tick spacing that leaves about one label every 80 pixels. */
function ticks(from: number, to: number, width: number) {
  const about = ((to - from) / Math.max(width, 1)) * 80;
  const step = [0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1, 2, 5, 10, 30, 60, 300].find((s) => s >= about) ?? 600;
  const out: number[] = [];
  for (let t = Math.ceil(from / step) * step; t < to; t += step) out.push(+t.toFixed(4));
  return out;
}

export function TrimScreen({ file, cut, onCut, head, reverse }: Props) {
  const area = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const whole = useOutline(file, () => outlineOf(file, 900));
  const total = whole.outline?.seconds ?? 0;
  const [view, setView] = useState<{ from: number; to: number } | null>(null);
  const from = view?.from ?? 0;
  const to = view?.to ?? total;
  const near = useOutline(view ? `${file}|${from}|${to}` : null, () => outlineOf(file, 900, from, to), 60);
  const grip = useRef<{ which: Grip; at: number; x: number; moved: boolean } | null>(null);

  useEffect(() => setView(null), [file]);
  useEffect(() => {
    const el = area.current!;
    const look = new ResizeObserver(() => setWidth(el.clientWidth));
    look.observe(el);
    // React listens passively, which cannot stop the page from scrolling.
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      zoom.current(e);
    };
    el.addEventListener('wheel', wheel, { passive: false });
    return () => {
      look.disconnect();
      el.removeEventListener('wheel', wheel);
    };
  }, []);

  const start = Math.min(cut.start, Math.max(total - LEAST, 0));
  const end = Math.min(cut.end ?? total, total);
  const x = (t: number) => (total ? ((t - from) / (to - from)) * 100 : 0);
  const timeAt = (e: { clientX: number }) => {
    const r = area.current!.getBoundingClientRect();
    return from + ((e.clientX - r.left) / r.width) * (to - from);
  };
  const clamp = (t: number, a: number, b: number) => Math.min(Math.max(t, a), b);

  function look(a: number, b: number) {
    const span = clamp(b - a, Math.min(0.03, total), total);
    if (span >= total * 0.999) return setView(null);
    const left = clamp(a, 0, total - span);
    setView({ from: left, to: left + span });
  }
  const zoom = useRef((_: WheelEvent) => {});
  zoom.current = (e) => {
    if (!total) return;
    const span = to - from;
    if (e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) {
      const by = ((e.deltaX || e.deltaY) / 800) * span;
      return look(from + by, to + by);
    }
    const next = span * Math.exp(e.deltaY / 500);
    const t = timeAt(e);
    const share = (t - from) / span;
    look(t - next * share, t + next * (1 - share));
  };

  function set(which: Exclude<Grip, 'new'>, t: number) {
    if (which === 'start') onCut({ start: clamp(t, 0, end - LEAST) }, 'trim');
    else if (which === 'end') {
      const to = clamp(t, start + LEAST, total);
      onCut({ end: to >= total - 0.0005 ? null : to }, 'trim');
    } else if (which === 'fade_in') onCut({ fade_in: clamp(t - start, 0, end - start) }, 'fade');
    else onCut({ fade_out: clamp(end - t, 0, end - start) }, 'fade');
  }
  const nudge = (e: React.KeyboardEvent, which: Exclude<Grip, 'new'>, t: number) => {
    const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (!by) return;
    e.preventDefault();
    e.stopPropagation();
    set(which, t + by * (e.shiftKey ? 0.05 : 0.005));
  };

  const handle = (which: 'start' | 'end', t: number, label: string) => (
    <div
      className={`grip ${which}`} style={{ left: `${x(t)}%` }} hidden={t < from - 1e-4 || t > to + 1e-4} data-grip={which}
      role="slider" tabIndex={0} aria-label={label} aria-valuemin={0} aria-valuemax={total} aria-valuenow={t} aria-valuetext={time(t)} onKeyDown={(e) => nudge(e, which, t)}
    />
  );
  const dot = (which: 'fade_in' | 'fade_out', t: number, label: string) => (
    <div
      className="fade-dot" style={{ left: `${x(t)}%` }} hidden={t < from - 1e-4 || t > to + 1e-4} data-grip={which} data-tip={label}
      role="slider" tabIndex={0} aria-label={label} aria-valuemin={0} aria-valuemax={end - start} aria-valuenow={cut[which]} aria-valuetext={time(cut[which])} onKeyDown={(e) => nudge(e, which, t)}
    />
  );

  /** Labels under the trim handles could not be read. */
  const clear = (t: number) => [start, end].every((g) => { const px = ((x(g) - x(t)) / 100) * width; return px < -12 || px > 44; });

  return (
    <div
      ref={area} className="screen trim"
      onPointerDown={(e) => {
        if (e.button || !total) return;
        const which = ((e.target as HTMLElement).dataset.grip as Grip) ?? 'new';
        grip.current = { which, at: timeAt(e), x: e.clientX, moved: false };
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => {
        const g = grip.current;
        if (!g) return;
        const t = clamp(timeAt(e), 0, total);
        if (g.which !== 'new') return set(g.which, t);
        // Dragging across the wave marks a new part. A small slip is not a drag.
        if (!g.moved && Math.abs(e.clientX - g.x) < 5) return;
        g.moved = true;
        const [a, b] = [Math.min(g.at, t), Math.max(g.at, t)];
        if (b - a >= LEAST) onCut({ start: a, end: b >= total - 0.0005 ? null : b }, 'trim');
      }}
      onLostPointerCapture={() => (grip.current = null)}
      onDoubleClick={() => (view ? setView(null) : onCut({ start: 0, end: null }, 'trim'))}
    >
      {whole.error && <p className="screen-note">{whole.error}</p>}
      <Wave outline={(view && near.outline) || whole.outline} from={x(start) / 100} to={x(end) / 100} />
      {total > 0 && (
        <>
          <svg className="fades" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
            {cut.fade_in > 0 && <path d={`M${x(start)} 100L${x(start + cut.fade_in)} 0`} />}
            {cut.fade_out > 0 && <path d={`M${x(end - cut.fade_out)} 0L${x(end)} 100`} />}
          </svg>
          <div className="ruler" aria-hidden="true">{ticks(from, to, width).filter((t) => clear(t)).map((t) => <span key={t} style={{ left: `${x(t)}%` }}>{to - from < 2 && t < 1 ? `${Math.round(t * 1000)} ms` : `${t} s`}</span>)}</div>
          {handle('start', start, 'Start')}
          {handle('end', end, 'End')}
          {dot('fade_in', start + cut.fade_in, 'Fade in')}
          {dot('fade_out', end - cut.fade_out, 'Fade out')}
          {head != null && <i className="playhead" style={{ left: `${x(reverse ? end - (head - start) : head)}%` }} />}
          {view && <button type="button" className="zoomed" onPointerDown={(e) => e.stopPropagation()} onClick={() => setView(null)}>Show all</button>}
        </>
      )}
    </div>
  );
}
