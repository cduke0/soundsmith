// What the range is playing, as it scrolls by. Drawn from the sounds
// themselves and not from the speakers, so it is exact at any frame rate.

import { useEffect, useRef, type RefObject } from 'react';
import { audioTime } from '../../lib/player';
import { STEP } from './bands';
import type { Heard, Shooter } from './gunfire';

const SECONDS = 6;
const COLUMN = 3;
const COLOURS = ['#ff5c38', '#ffc04a', '#86dcf2'];

/** The loudest low, middle and high between two moments. */
function peaks(heard: Heard[], from: number, to: number, out: number[]) {
  out[0] = out[1] = out[2] = 0;
  for (const h of heard) {
    if (h.at >= to || h.until <= from) continue;
    const first = Math.max(0, Math.floor((from - h.at) / STEP));
    const last = Math.min(h.bands.length / 3, Math.ceil((Math.min(to, h.until) - h.at) / STEP));
    for (let i = first; i < last; i++) for (let b = 0; b < 3; b++) out[b] = Math.max(out[b], h.bands[i * 3 + b] * h.gain);
  }
}

/** `gun` changes with the shooter, which is a new one for every gun and place. `over`: a strip that lies on top of the scene. */
export function Scope({ shooter, gun, over }: { shooter: RefObject<Shooter | null>; gun: string; over: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current!;
    const g = canvas.getContext('2d')!;
    const scale = devicePixelRatio || 1;
    let frame = 0;
    const top = [0, 0, 0];

    const wake = () => {
      if (!frame) frame = requestAnimationFrame(draw);
    };
    const draw = () => {
      frame = 0;
      const width = Math.round(canvas.clientWidth * scale);
      const height = Math.round(canvas.clientHeight * scale);
      if (canvas.width !== width) canvas.width = width;
      if (canvas.height !== height) canvas.height = height;
      const s = shooter.current;
      if (!s || !width) return wake();
      s.onSound = wake;
      const now = audioTime();
      // What has scrolled out is of no more use.
      s.heard = s.heard.filter((h) => now - h.until < SECONDS);
      s.marks = s.marks.filter((m) => now - m.at < SECONDS + 2);

      g.clearRect(0, 0, width, height);
      const middle = over ? height : height / 2;
      const x = (t: number) => width - ((now - t) / SECONDS) * width;
      if (!over) {
        g.fillStyle = '#1d1e22';
        for (let t = Math.ceil(now - SECONDS); t <= now; t++) g.fillRect(Math.round(x(t)), 0, scale, height);
        g.fillStyle = '#26272b';
        g.fillRect(0, Math.round(middle), width, scale);
      }

      // Columns belong to moments, not to places on screen, so they scroll without flickering.
      const step = COLUMN * scale;
      const each = (step / width) * SECONDS;
      const newest = Math.floor(now / each);
      for (let c = newest - Math.ceil(width / step) - 1; c <= newest; c++) {
        peaks(s.heard, c * each, Math.min((c + 1) * each, now), top);
        const left = Math.round(x(c * each));
        const order = [0, 1, 2].sort((a, b) => top[b] - top[a]);
        for (const b of order) {
          const tall = Math.min(top[b], 1) ** 0.85 * height * (over ? 0.72 : 0.88);
          if (tall < scale) continue;
          g.fillStyle = COLOURS[b];
          g.fillRect(left, over ? height - tall : middle - tall / 2, step - scale, tall);
        }
      }

      g.font = `600 ${12 * scale}px "Archivo Variable", sans-serif`;
      g.textBaseline = 'top';
      for (const m of s.marks) {
        if (m.at > now) continue;
        g.fillStyle = m.big ? '#f2f0ea' : over ? 'rgba(242, 240, 234, 0.4)' : '#6b6b68';
        g.fillRect(Math.round(x(m.at)), 0, scale, (m.big ? 26 : 8) * scale);
        if (m.text) g.fillText(m.text, x(m.at) + 6 * scale, (over ? 2 : 14) * scale);
      }
      // An empty screen does not have to move.
      if (s.heard.length || s.marks.length) wake();
    };
    wake();
    const look = new ResizeObserver(wake);
    look.observe(canvas);
    return () => {
      look.disconnect();
      cancelAnimationFrame(frame);
    };
  }, [shooter, gun, over]);
  return <canvas ref={ref} className="scope" aria-hidden="true" />;
}
