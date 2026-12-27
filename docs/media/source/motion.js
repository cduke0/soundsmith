// Curves for everything that moves. Nothing here knows the time by itself: each is a function of `t`.

export const clamp = (v, a = 0, b = 1) => Math.min(Math.max(v, a), b);
export const lerp = (a, b, k) => a + (b - a) * k;

function bezier(x1, y1, x2, y2) {
  const at = (a, b, s) => ((1 - 3 * b + 3 * a) * s + 3 * b - 6 * a) * s * s + 3 * a * s;
  return (x) => {
    if (x <= 0) return 0;
    if (x >= 1) return 1;
    let [low, high] = [0, 1];
    for (let i = 0; i < 24; i++) {
      const s = (low + high) / 2;
      if (at(x1, x2, s) < x) low = s;
      else high = s;
    }
    return at(y1, y2, (low + high) / 2);
  };
}

/** The first two are the app's own curves. */
export const out = bezier(0.23, 1, 0.32, 1);
export const inOut = bezier(0.77, 0, 0.175, 1);
/** For the camera: leaves quickly, takes its time to arrive. */
export const glide = bezier(0.6, 0, 0.08, 1);
export const settle = bezier(0.3, 0.1, 0.1, 1);
/** Through something: slow, then very fast, then slow. */
export const dash = bezier(0.62, 0, 0.3, 1);
/** Falls away and does not come back. */
export const leave = bezier(0.7, 0, 0.9, 0.5);
/** A hand: a quick start, most of the time spent arriving. */
const hand = bezier(0.42, 0, 0.12, 1);
/** The same hand with something in it. */
export const carry = bezier(0.5, 0, 0.3, 1);

export const over = (t, from, seconds, curve = out) => curve((t - from) / seconds);
export const mix = (t, from, seconds, a, b, curve = out) => lerp(a, b, over(t, from, seconds, curve));
/** Up at `from`, down at `to`. */
export const during = (t, from, to, up = 0.12, down = 0.16) => over(t, from, up) * (1 - over(t, to, down));

/** 0 to 1 with weight: goes past the end and comes back. `beats` per second, `calm` from 0 (rings on) to 1 (stops dead). */
export function spring(t, beats = 3, calm = 0.5) {
  if (t <= 0) return 0;
  const w = beats * 2 * Math.PI;
  const d = w * Math.sqrt(1 - calm * calm);
  return 1 - Math.exp(-calm * w * t) * (Math.cos(d * t) + ((calm * w) / d) * Math.sin(d * t));
}
/** A push that dies out. */
export const push = (t, beats = 6, fade = 9) => (t <= 0 ? 0 : Math.exp(-fade * t) * Math.sin(beats * 2 * Math.PI * t));
export const decay = (t, seconds) => (t < 0 ? 0 : Math.exp(-t / seconds));

/** A value that is sent somewhere new again and again. Moves that overlap blend into one. */
export function track(first, ...moves) {
  return (t) => {
    let v = first;
    let last = first;
    for (const [from, seconds, to, curve = glide] of moves) {
      if (t > from) v += (to - last) * curve((t - from) / seconds);
      last = to;
    }
    return v;
  };
}

/** The way of a hand. Each stop is `[arrives at, x, y, bend]`; `bend` arcs the way there. A place can be a function, to stay on something that moves. */
export function path(...stops) {
  const place = (s, t) => (typeof s[1] === 'function' ? s[1](t) : [s[1], s[2]]);
  return (t) => {
    let i = stops.findIndex((s) => t < s[0]);
    if (i === 0) i = 1;
    if (i < 0) return place(stops.at(-1), t);
    const [from, to] = [stops[i - 1], stops[i]];
    const [x1, y1] = place(from, t);
    const [x2, y2] = place(to, t);
    const [, , , bend = 0.12, seconds = 0.5, curve = hand] = to;
    const begin = Math.max(from[0], to[0] - seconds);
    const k = (t - begin) / (to[0] - begin);
    if (k <= 0) return [x1, y1];
    // A little too far, then back.
    const e = curve(k * 1.04) + 0.022 * Math.sin(Math.PI * clamp((k - 0.55) / 0.45)) ** 2;
    const arc = Math.sin(Math.PI * clamp(e)) * bend;
    return [lerp(x1, x2, e) + (y1 - y2) * arc, lerp(y1, y2, e) + (x2 - x1) * arc];
  };
}

/** The same number for the same seed, 0 to 1. */
export function chance(seed) {
  const s = Math.sin(seed * 127.1 + 311.7) * 43758.5453;
  return s - Math.floor(s);
}
