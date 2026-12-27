// The whole clip on a thin screen, and the part around the cut on a big one.

import { Crosshair, Pause, Play, ZoomIn, ZoomOut } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import type { Outline } from '../../lib/api';
import { clock, seconds } from '../../lib/format';
import { outlineOf, useOutline } from '../../lib/outlines';
import { Btn } from '../../ui/controls';
import { usePlayhead } from '../../ui/hooks';
import { Wave } from '../../ui/Wave';
import { seek, togglePlay, useMedia } from './media';
import { choose, cutAt, HEAR, hearCut, LEAST, look, markPart, partOutline, setCut, showCut, useClip, useShown, useTicked, zoom, type View } from './state';

const clamp = (v: number, a: number, b: number) => Math.min(Math.max(v, a), b);

/** Where the clip is, or where the playing cut is in it. */
function useHead(): number | null {
  const cut = useClip((s) => s.cut);
  const share = usePlayhead(HEAR);
  const time = useMedia((s) => (s.can ? s.time : null));
  return share != null ? cut.start + share * (cut.end - cut.start) : time;
}
function Head({ from, to }: View) {
  const at = useHead();
  if (at == null || at < from || at > to) return null;
  return <i className="playhead" style={{ left: `${((at - from) / (to - from)) * 100}%` }} />;
}

export function Transport() {
  const total = useClip((s) => s.clip!.seconds);
  const view = useClip((s) => s.view);
  const cut = useClip((s) => s.cut);
  const { time, playing, can } = useMedia();
  const away = cut.end < view.from || cut.start > view.to;
  return (
    <div className="row clip-transport">
      <Btn look="tiny" keys="P" disabled={!can} tip={can ? 'Plays the clip from here' : 'This kind of video cannot be played here. Cutting still works.'} onClick={togglePlay}>
        {playing ? <Pause size={12} fill="currentColor" /> : <Play size={12} fill="currentColor" />}{playing ? 'Pause' : 'Play clip'}
      </Btn>
      <span className="small dim">{can ? `${clock(time)} of ${clock(total)}` : clock(total)}</span>
      <span className="grow" />
      {away && <Btn look="tiny" onClick={showCut}><Crosshair size={13} />Back to the cut</Btn>}
      <span className="small faint clip-hint">Drag across the wave to mark a part</span>
      <Btn look="tiny plain icon" tip="Zoom out" onClick={() => zoom(2)}><ZoomOut size={15} /></Btn>
      <Btn look="tiny plain icon" tip="Zoom in" onClick={() => zoom(0.5)}><ZoomIn size={15} /></Btn>
    </div>
  );
}

// ---- The whole clip ----

/** Clicking this close to a marker means that moment. */
const REACH = 6;

export function Overview() {
  const clip = useClip((s) => s.clip!);
  const view = useClip((s) => s.view);
  const at = useClip((s) => s.at);
  const list = useShown();
  const ticked = useTicked();
  const area = useRef<HTMLDivElement>(null);
  const down = useRef(false);
  const { outline, error } = useOutline(clip.file, () => outlineOf(clip.file, 1200));
  const total = clip.seconds;
  const marks = (which: number[]) => which.map((i) => `M${((clip.moments[i].start / total) * 1000).toFixed(2)} 0V1`).join('');
  const all = useMemo(() => marks(list), [list]); // eslint-disable-line react-hooks/exhaustive-deps
  const chosen = useMemo(() => marks(ticked), [ticked]); // eslint-disable-line react-hooks/exhaustive-deps

  function visit(e: React.PointerEvent) {
    const r = area.current!.getBoundingClientRect();
    const t = clamp((e.clientX - r.left) / r.width, 0, 1) * total;
    const reach = (REACH / r.width) * total;
    let hit: number | null = null;
    for (const i of list) {
      const far = Math.abs(clip.moments[i].start - t);
      if (far <= reach && (hit == null || far < Math.abs(clip.moments[hit].start - t))) hit = i;
    }
    if (hit == null) cutAt(t);
    else if (hit !== useClip.getState().at) choose(hit);
  }
  return (
    <div
      ref={area} className="screen clip-whole" role="group" aria-label="The whole clip. Click to go there."
      onPointerDown={(e) => {
        if (e.button) return;
        down.current = true;
        e.currentTarget.setPointerCapture(e.pointerId);
        visit(e);
      }}
      onPointerMove={(e) => down.current && visit(e)}
      onLostPointerCapture={() => {
        down.current = false;
        void hearCut();
      }}
    >
      {error && <p className="screen-note">{error}</p>}
      <div className="clip-shown" style={{ left: `${(view.from / total) * 100}%`, width: `${((view.to - view.from) / total) * 100}%` }} />
      <div className="clip-whole-wave"><Wave outline={outline} /></div>
      <svg viewBox="0 0 1000 1" preserveAspectRatio="none" aria-hidden="true"><path d={all} style={{ strokeWidth: clamp(300 / list.length, 0.4, 1.5) }} /><path className="on" d={chosen} /></svg>
      {at != null && <i className="clip-here" style={{ left: `${(clip.moments[at].start / total) * 100}%` }} />}
      <Head from={0} to={total} />
    </div>
  );
}

// ---- Around the cut ----

const SLICES = 1200;
/** How much more than what is on screen is asked for, so moving has something to show. */
const MARGIN = 0.25;

/** The outline of a stretch, with the times it covers. The last one stays until the next arrives. */
function useStretch(file: string, { from, to }: View, total: number) {
  const [got, set] = useState<(View & { outline: Outline }) | null>(null);
  const first = useRef(true);
  useEffect(() => {
    let current = true;
    const more = (to - from) * MARGIN;
    const a = Math.max(0, from - more);
    const b = Math.min(total, to + more);
    const timer = setTimeout(() => {
      partOutline(file, SLICES, a, b).then((outline) => current && set({ from: a, to: b, outline }), () => {});
    }, first.current ? 0 : 50);
    first.current = false;
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [file, from, to, total]);
  return got;
}

const STEPS = [0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1, 2, 5, 10, 30, 60, 300];

/** Times for the ruler, about one every 90 pixels. */
function ticks({ from, to }: View, width: number): [number, string][] {
  const about = ((to - from) / Math.max(width, 1)) * 90;
  const step = STEPS.find((s) => s >= about) ?? 600;
  const digits = step >= 1 ? 0 : step >= 0.1 ? 1 : step >= 0.01 ? 2 : 3;
  const out: [number, string][] = [];
  for (let n = Math.ceil(from / step); n * step < to; n++) {
    const t = n * step;
    // Rounded first, or 59.99 would read as 0:60.
    const s = +t.toFixed(digits);
    out.push([t, `${Math.floor(s / 60)}:${(s % 60).toFixed(digits).padStart(digits ? digits + 3 : 2, '0')}`]);
  }
  return out;
}

type Grip = 'start' | 'end' | 'fade_in' | 'fade_out';

export function CutScreen() {
  const { file, seconds: total } = useClip((s) => s.clip!);
  const cut = useClip((s) => s.cut);
  const view = useClip((s) => s.view);
  const { from, to } = view;
  const span = to - from;
  const area = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const near = useStretch(file, view, total);
  const drag = useRef<{ which: Grip | null; at: number; x: number; moved: boolean } | null>(null);

  useEffect(() => {
    const el = area.current!;
    const resized = new ResizeObserver(() => setWidth(el.clientWidth));
    resized.observe(el);
    // React listens passively, which cannot stop the page from scrolling.
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const { from, to } = useClip.getState().view;
      const span = to - from;
      if (e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) {
        const by = ((e.deltaX || e.deltaY) / 800) * span;
        return look(from + by, to + by);
      }
      const r = el.getBoundingClientRect();
      zoom(Math.exp(e.deltaY / 500), from + ((e.clientX - r.left) / r.width) * span);
    };
    el.addEventListener('wheel', wheel, { passive: false });
    return () => {
      resized.disconnect();
      el.removeEventListener('wheel', wheel);
    };
  }, []);

  const x = (t: number) => ((t - from) / span) * 100;
  const timeAt = (e: React.PointerEvent) => {
    const r = area.current!.getBoundingClientRect();
    return clamp(from + ((e.clientX - r.left) / r.width) * span, Math.max(from, 0), Math.min(to, total));
  };
  function move(which: Grip, t: number) {
    if (which === 'start') setCut({ start: clamp(t, 0, cut.end - LEAST) });
    else if (which === 'end') setCut({ end: clamp(t, cut.start + LEAST, total) });
    else if (which === 'fade_in') setCut({ fade_in: t - cut.start });
    else setCut({ fade_out: cut.end - t });
  }
  const handle = (which: Grip, t: number, name: string) => {
    const fade = which.startsWith('fade');
    return (
      <div
        className={fade ? 'fade-dot' : `grip ${which}`} style={{ left: `${x(t)}%` }} hidden={t < from - 1e-4 || t > to + 1e-4} data-grip={which} data-tip={fade ? name : undefined}
        role="slider" tabIndex={0} aria-label={name} aria-valuemin={0} aria-valuemax={total} aria-valuenow={t} aria-valuetext={fade ? seconds(cut[which]) : clock(t)}
        onKeyDown={(e) => {
          const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
          if (!by) return;
          e.preventDefault();
          e.stopPropagation();
          move(which, t + by * (e.shiftKey ? 0.05 : 0.005));
        }}
      />
    );
  };
  // The outline can cover another stretch than the one on screen for a moment.
  const share = (t: number) => (near ? (t - near.from) / (near.to - near.from) : 0);

  return (
    <div
      ref={area} className="screen trim clip-trim" role="group" aria-label="Around the cut"
      onPointerDown={(e) => {
        if (e.button) return;
        drag.current = { which: ((e.target as HTMLElement).dataset.grip as Grip) ?? null, at: timeAt(e), x: e.clientX, moved: false };
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => {
        const d = drag.current;
        if (!d) return;
        const t = timeAt(e);
        // A small slip is not a drag.
        if (!d.moved && Math.abs(e.clientX - d.x) < (d.which ? 1 : 5)) return;
        d.moved = true;
        if (d.which) return move(d.which, t);
        const [a, b] = [Math.min(d.at, t), Math.max(d.at, t)];
        if (b - a >= LEAST) markPart(a, b);
      }}
      onLostPointerCapture={() => {
        const d = drag.current;
        drag.current = null;
        if (d && !d.which && !d.moved) seek(d.at);
      }}
      onDoubleClick={showCut}
    >
      {near && (
        <div className="clip-stretch" style={{ left: `${x(near.from)}%`, width: `${((near.to - near.from) / span) * 100}%` }}>
          <Wave outline={near.outline} from={share(cut.start)} to={share(cut.end)} />
        </div>
      )}
      <svg className="fades" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
        {cut.fade_in > 0 && <path d={`M${x(cut.start)} 100L${x(cut.start + cut.fade_in)} 0`} />}
        {cut.fade_out > 0 && <path d={`M${x(cut.end - cut.fade_out)} 0L${x(cut.end)} 100`} />}
      </svg>
      <div className="ruler" aria-hidden="true">{ticks(view, width).map(([t, text]) => <span key={text} style={{ left: `${x(t)}%` }}>{text}</span>)}</div>
      {handle('start', cut.start, 'Start')}
      {handle('end', cut.end, 'End')}
      {handle('fade_in', cut.start + cut.fade_in, 'Fade in')}
      {handle('fade_out', cut.end - cut.fade_out, 'Fade out')}
      <Head from={from} to={to} />
    </div>
  );
}
