// A waveform coloured by what is in it: orange low, yellow middle, blue high.

import { memo, useEffect, useRef } from 'react';
import type { Outline } from '../lib/api';

const COLOURS = ['#ff5c38', '#ffc04a', '#86dcf2'];
const DIM = ['#54382f', '#54472f', '#37484d'];

export interface WaveLook {
  /** Which part is lit, 0 to 1. The rest is dimmed. */
  from?: number;
  to?: number;
  /** Draws bars with gaps, for small waveforms. */
  bars?: boolean;
  /** Draws everything dimmed, for sounds that are not the player's own choice. */
  ghost?: boolean;
  gain?: number;
}

/** How far each band looks around itself, in seconds: about one wave of it. */
const REACH = [0.007, 0.0016, 0];
const smooth = new WeakMap<Outline, Float32Array>();

/**
 * Close up, a low tone swings through zero between columns, which looks like
 * flicker. This draws around the swings instead of along them.
 */
function envelope(outline: Outline): Float32Array {
  const known = smooth.get(outline);
  if (known) return known;
  const { bands, seconds } = outline;
  const have = bands.length / 3;
  const out = new Float32Array(bands.length);
  for (let b = 0; b < 3; b++) {
    const reach = Math.min(Math.round((REACH[b] / Math.max(seconds, 1e-6)) * have), 60);
    const top = new Float32Array(have);
    for (let i = 0; i < have; i++) {
      for (let j = Math.max(0, i - reach); j <= Math.min(have - 1, i + reach); j++) top[i] = Math.max(top[i], bands[j * 3 + b]);
    }
    for (let i = 0; i < have; i++) {
      let sum = 0;
      let n = 0;
      for (let j = Math.max(0, i - reach); j <= Math.min(have - 1, i + reach); j++, n++) sum += top[j];
      out[i * 3 + b] = sum / n;
    }
  }
  smooth.set(outline, out);
  return out;
}

function paint(canvas: HTMLCanvasElement, size: ResizeObserverSize, outline: Outline | null, look: WaveLook) {
  const scale = window.devicePixelRatio || 1;
  const width = Math.round(size.inlineSize * scale);
  const height = Math.round(size.blockSize * scale);
  if (!width || !height) return;
  if (canvas.width !== width) canvas.width = width;
  if (canvas.height !== height) canvas.height = height;
  // Drawn by the processor. A list has dozens of these, and each would wait for its turn on the graphics card.
  const g = canvas.getContext('2d', { willReadFrequently: true })!;
  g.clearRect(0, 0, width, height);
  if (!outline) return;
  const bands = envelope(outline);
  const have = bands.length / 3;
  if (!have) return;
  const { from = 0, to = 1, bars = false, ghost = false, gain = 1 } = look;
  const step = bars ? Math.max(3 * scale, width / have) : scale;
  const thick = bars ? Math.max(step - 1.25 * scale, scale) : step;
  const columns = Math.floor(width / step);
  const middle = height / 2;
  // Tallest first, so each colour stays visible in front of the last.
  for (let x = 0; x < columns; x++) {
    const first = Math.floor((x / columns) * have);
    const last = Math.max(first + 1, Math.floor(((x + 1) / columns) * have));
    const top = [0, 0, 0];
    for (let i = first; i < last && i < have; i++) for (let b = 0; b < 3; b++) top[b] = Math.max(top[b], bands[i * 3 + b]);
    const at = (x + 0.5) / columns;
    const lit = !ghost && at >= from && at <= to;
    const order = [0, 1, 2].sort((a, b) => top[b] - top[a]);
    let drawn = 0;
    for (const b of order) {
      // A gentle curve lifts quiet tails so they can be seen.
      const tall = Math.max(Math.pow(Math.min(top[b] * gain, 1), 0.72) * height * 0.94, b === order[0] ? scale : 0);
      if (tall < scale && drawn) continue;
      g.fillStyle = (lit ? COLOURS : DIM)[b];
      g.fillRect(x * step, middle - tall / 2, thick, tall);
      drawn++;
    }
  }
}

export const Wave = memo(function Wave({ outline, className, ...look }: { outline: Outline | null; className?: string } & WaveLook) {
  const ref = useRef<HTMLCanvasElement>(null);
  const { from, to, bars, ghost, gain } = look;
  useEffect(() => {
    const canvas = ref.current!;
    // It also tells the size at the start. Asking the canvas for it would lay out the page once for every waveform.
    const resized = new ResizeObserver(([e]) => paint(canvas, e.borderBoxSize[0], outline, { from, to, bars, ghost, gain }));
    resized.observe(canvas);
    return () => resized.disconnect();
  }, [outline, from, to, bars, ghost, gain]);
  return <canvas ref={ref} className={`wave ${className ?? ''}`} aria-hidden="true" />;
});
