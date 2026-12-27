// Reads the app's own sounds and writes down their low, middle and high parts, for the picture.
//   node waves.mjs <the app's command line program> <work folder>

import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { BETWEEN, FOUND, GUNS, NAME, POPULAR, TAKES } from './cues.js';

/** Where the app splits a sound, in Hz. See crates/sound-engine/src/split.rs. */
const EDGES = [250, 2500];

export function app(exe, work) {
  // The app keeps to this folder, and leaves the packs of whoever runs this alone.
  const env = { ...process.env, [`${NAME.toUpperCase()}_DATA`]: join(work, 'data') };
  mkdirSync(join(work, 'takes'), { recursive: true });
  const run = (...args) => execFileSync(exe, args, { env, encoding: 'utf8', maxBuffer: 1 << 24 });
  let n = 0;
  return {
    list: () => run('sounds'),
    /** A sound as the app would play it: an id, or `{ file, edit }`. */
    render(source) {
      const out = join(work, 'takes', `${n++}.wav`);
      run('render', typeof source === 'string' ? source : JSON.stringify(source), out);
      return wav(out);
    },
  };
}

function wav(path) {
  const b = readFileSync(path);
  let rate = 0;
  let channels = 1;
  for (let at = 12; at + 8 <= b.length; at += 8 + b.readUInt32LE(at + 4)) {
    const name = b.toString('latin1', at, at + 4);
    if (name === 'fmt ') [channels, rate] = [b.readUInt16LE(at + 10), b.readUInt32LE(at + 12)];
    if (name !== 'data') continue;
    const n = Math.floor(b.readUInt32LE(at + 4) / 2 / channels);
    const samples = new Float32Array(n);
    for (let i = 0; i < n; i++) samples[i] = b.readInt16LE(at + 8 + i * 2 * channels) / 32768;
    return { rate, samples };
  }
  throw new Error(`${path} has no sound in it`);
}

/** One second-order filter, run twice, as the app does it. */
export function filter(samples, rate, hz, high) {
  const w = (2 * Math.PI * hz) / rate;
  const alpha = Math.sin(w) / Math.SQRT2;
  const cos = Math.cos(w);
  const a0 = 1 + alpha;
  const b1 = (high ? -(1 + cos) : 1 - cos) / a0;
  const b0 = (high ? -b1 : b1) / 2;
  const [a1, a2] = [(-2 * cos) / a0, (1 - alpha) / a0];
  let out = samples;
  for (let pass = 0; pass < 2; pass++) {
    const from = out;
    out = new Float32Array(from.length);
    for (let i = 0, z1 = 0, z2 = 0; i < from.length; i++) {
      const x = from[i];
      const y = b0 * x + z1;
      z1 = b1 * x - a1 * y + z2;
      z2 = b0 * x - a2 * y;
      out[i] = y;
    }
  }
  return out;
}

const split = ({ rate, samples }) => [
  filter(samples, rate, EDGES[0], false),
  filter(filter(samples, rate, EDGES[0], true), rate, EDGES[1], false),
  filter(samples, rate, EDGES[1], true),
];

/** Three heights for each of `count` bars, 0 to 255. `seconds` is how much of the sound they cover. */
function bars(sound, count, seconds = sound.samples.length / sound.rate) {
  const parts = split(sound);
  const size = (seconds * sound.rate) / count;
  const peak = (from, i) => {
    let top = 0;
    for (let k = Math.floor(i * size); k < Math.min((i + 1) * size, from.length); k++) top = Math.max(top, Math.abs(from[k]));
    return top;
  };
  const out = [];
  for (let i = 0; i < count; i++) {
    const tops = parts.map((p) => peak(p, i));
    const whole = Math.min(peak(sound.samples, i), 1) / Math.max(...tops, 1e-9);
    out.push(...tops.map((t) => Math.round(t * whole * 255)));
  }
  return out;
}

export const BIG = 150;
const SMALL = 22;

if (import.meta.filename === process.argv[1]) {
  const [exe, work] = process.argv.slice(2);
  const sp = app(exe, work);
  // A line is the id, and for a set how many sounds are in it.
  const popular = new Map(sp.list().split('\n').map((l) => l.match(/^popular:guns\/(.+?)\s+(?:Live Fire|Headliner|Quick Draw|Clean Slate|Bone Dry|Heavyweight)(?: \((\d+) sounds.*)?$/)).filter(Boolean).map(([, name, takes]) => [name, +(takes ?? 1)]));
  const length = (s) => s.samples.length / s.rate;

  const old = sp.render(TAKES.old);
  const fresh = sp.render(TAKES.new);
  // Trimming cuts a part off the same picture, so all of these cover the same time.
  const whole = length(fresh);
  const big = (source) => bars(sp.render(source), BIG, whole);
  const small = (id, takes = 1) => {
    const s = sp.render(takes > 1 ? `${id}/1` : id);
    return { bars: bars(s, SMALL, length(s) * 0.8), seconds: +length(s).toFixed(3), takes };
  };
  const last = sp.render(TAKES.trim);
  const data = {
    big: {
      old: bars(old, BIG), new: big(TAKES.new), trim: big(TAKES.trim),
      bass: [...BETWEEN.bass, TAKES.bass].map(big), punch: [...BETWEEN.punch, TAKES.punch].map(big),
    },
    seconds: { old: length(old), new: whole, trim: length(last) },
    /** Every 4 ms, for lights and meters. */
    levels: { step: 0.004, old: bars(old, Math.ceil(length(old) / 0.004)), new: bars(fresh, Math.ceil(whole / 0.004)), trim: bars(last, Math.ceil(length(last) / 0.004)) },
    small: Object.fromEntries([
      ...[...POPULAR, ...FOUND].filter((n) => !n.startsWith('#')).map((n) => [n, small(`popular:guns/${n}`, popular.get(n))]),
      ...GUNS.map(([, n]) => [n, small(`builtin:guns/${n}`)]),
    ]),
    /** What the search field says before anything is typed. */
    popular: popular.size,
  };
  const text = JSON.stringify(data);
  writeFileSync(new URL('waves.json', import.meta.url), `${text}\n`);
  console.log(`waves.json, ${Math.round(text.length / 1024)} KB`);
}
