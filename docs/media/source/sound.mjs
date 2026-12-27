// The sound of the film: only sounds that are in the app, put exactly where the picture has its hits.
//   node sound.mjs <the app's command line program> <work folder>

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { CUES, LENGTH, STEP, TAKES } from './cues.js';
import { app, filter } from './waves.mjs';

const RATE = 48000;
const s = (step) => step * STEP;
const db = (v) => 10 ** (v / 20);

export function soundtrack(exe, work) {
  const sp = app(exe, work);
  const total = Math.round(LENGTH * RATE);
  const mix = [new Float32Array(total), new Float32Array(total)];
  const known = new Map();
  const get = (source) => {
    const key = JSON.stringify(source);
    if (!known.has(key)) {
      const { rate, samples } = sp.render(source);
      if (rate !== RATE) throw new Error(`${key} has ${rate} Hz, and not ${RATE}`);
      known.set(key, samples);
    }
    return known.get(key);
  };
  /** Where a sound really begins. A click can have a little nothing in front of it. */
  const onset = (x) => {
    const top = x.reduce((m, v) => Math.max(m, Math.abs(v)), 0);
    return x.findIndex((v) => Math.abs(v) > top * 0.25);
  };
  /**
   * `gain` in dB, `side` from -1 to 1. With `end` the sound is over at `at` instead of starting there.
   * What is longer than the film runs on at its start, so the loop has no seam.
   */
  const play = (at, source, gain = 0, side = 0, { end = false, whole = false } = {}) => {
    const x = source instanceof Float32Array ? source : get(source);
    const from = Math.round(at * RATE) - (end ? x.length : whole ? 0 : onset(x));
    const loud = [db(gain) * Math.cos(((side + 1) * Math.PI) / 4) * Math.SQRT2, db(gain) * Math.sin(((side + 1) * Math.PI) / 4) * Math.SQRT2];
    for (let i = 0; i < x.length; i++) {
      const k = (((from + i) % total) + total) % total;
      mix[0][k] += x[i] * loud[0];
      mix[1][k] += x[i] * loud[1];
    }
  };
  const cut = (file, edit) => ({ file: `builtin:${file}`, edit });
  const click = (file, edit = {}) => cut(`reloads/${file}`, edit);

  // The first shot, and the app that comes together around it.
  play(CUES.shot, cut('guns/Desert Bark', { bass_db: 4, room: 0.12 }), -3);
  play(CUES.land.title, click('Dry Click In'), -17, 0);
  play(CUES.land.rack, click('Polymer Slap'), -16, -0.6);
  play(CUES.land.library, click('Dry Click In', { pitch: -3 }), -15, 0.6);
  play(CUES.land.knobs, click('Clean Seat'), -15, 0);
  play(CUES.land.bottom, click('Steel Lock', { bass_db: 3 }), -12, 0);

  // Pick a sound.
  play(CUES.search, click('Pocket Click In'), -13, 0.35);
  CUES.letters.forEach((at, i) => play(at, click('Dry Click In', { pitch: 7 + ((i * 5) % 4), low_cut: 900 }), -21, 0.35));
  for (let i = 0; i < 6; i++) play(CUES.rows + 0.03 + i * 0.042, cut('headshots/Tooth Pick', { pitch: i, low_cut: 900 }), -25 + i * 0.5, 0.4);
  play(CUES.grab, click('Dry Click Out'), -12, 0.4);
  play(CUES.drop - 0.03, click('Silk Pull', { pitch: -3, low_cut: 300 }), -17, 0, { end: true });
  play(CUES.drop, TAKES.new, -5);
  play(CUES.drop, click('Clean Seat', { bass_db: 6 }), -9, -0.4);

  // Shape it. Each step of a knob ticks, and each change is heard, as in the app.
  const tick = (at, n, side) => play(at, cut('headshots/Tooth Pick', { pitch: -4 + n * 0.8, low_cut: 500 }), -21, side);
  for (let i = 1; i <= 8; i++) tick(CUES.bass.from + (CUES.bass.to - CUES.bass.from) * (0.12 + 0.62 * (i / 8) ** 1.25), i, -0.05);
  play(CUES.bass.play, TAKES.bass, -6.5);
  for (let i = 1; i <= 6; i++) tick(CUES.punch.from + (CUES.punch.to - CUES.punch.from) * (0.14 + 0.6 * (i / 6) ** 1.25), i + 2, -0.3);
  play(CUES.punch.play, TAKES.punch, -6);
  play(CUES.trim.from, click('Dry Click Out', { pitch: 3 }), -17, 0.4);
  play(CUES.trim.to, click('Dry Click In'), -13, 0.1);
  play(CUES.trim.play, { file: TAKES.trim.file, edit: { ...TAKES.trim.edit, room: 0.2 } }, -5);

  // Into the range: a tail that runs backwards, then the lamps.
  play(CUES.lamps[0] - 0.02, cut('guns/Frozen Lake', { reverse: true, end: 0.62, low_cut: 160, pitch: -2 }), -13, 0, { end: true });
  CUES.lamps.forEach((at, i) => play(at, click('Iron Handle', { end: 0.16, pitch: -7 + i * 2, room: 0.55, high_cut: 2200 + i * 2200, bass_db: 6 }), -10 + i * 2.5, 0));
  play(CUES.draw + 0.06, click('Silk Seat', { pitch: -2 }), -16, 0.3);
  play(CUES.charge, click('Rifle Charge', { bass_db: 3 }), -8, 0.25);
  CUES.burst.forEach((at, i) => {
    const last = i === CUES.burst.length - 1;
    const pitch = [0, 0.4, -0.3, 0.2, -0.5, 0.3, 0, -0.2, 0.5, -0.4, 0.2, -0.6][i];
    play(at, { file: TAKES.trim.file, edit: { ...TAKES.trim.edit, bass_db: last ? 6 : 2, pitch, ...(last ? { room: 0.6, end: 0.69, fade_out: 0.3 } : { end: 0.13, fade_out: 0.11 }) } }, (last ? -5 : -6.5) - (i % 2) * 0.6, 0.06);
    play(at + 0.02, cut('headshots/Hammer Nail', { pitch: -3 + (i % 3), high_cut: 7000, room: 0.4 }), last ? -40 : -25, -0.15);
    if (i % 2) play(at + 0.42, cut('headshots/Tooth Pick', { pitch: 5 + (i % 5), room: 0.3 }), -25, 0.6);
  });
  play(CUES.burst.at(-1) + 0.02, cut('headshots/Manhole', { pitch: 3, room: 0.6 }), -14, -0.12);

  // Back out, and install.
  play(CUES.back + 0.42, click('Silk Pull', { pitch: -6, low_cut: 200, room: 0.2 }), -17, 0, { end: true });
  play(CUES.install, click('Clean Seat', { bass_db: 5 }), -8, 0.35);
  CUES.steps.forEach((at, i) => play(at, click('Dry Click In', { pitch: i * 2 }), -14, 0.3));
  play(CUES.done, click('Steel Lock', { bass_db: 6 }), -11, 0.1);
  play(CUES.done + 0.02, cut('headshots/High Score', { pitch: -5, room: 0.25, fade_out: 0.3 }), -19, 0);

  // The logo: five bars, five notes.
  play(CUES.logo, cut('guns/Monsoon', { reverse: true, end: 0.4, high_cut: 1500 }), -16, 0, { end: true });
  [-12, -5, 0, 4, 7].forEach((pitch, i) => {
    play(CUES.settle[i], cut('headshots/Tuning Fork', { pitch, room: 0.35, high_cut: 6000 }), -15 + (i === 0 ? 1 : 0), -0.3 + i * 0.15);
    play(CUES.settle[i], click('Dry Click In', { pitch: i }), -20, -0.3 + i * 0.15);
  });
  play(CUES.logo, cut('guns/Kickback', { high_cut: 320, bass_db: 6, room: 0.3 }), -9);
  play(CUES.close + 0.34, click('Silk Seat', { reverse: true, pitch: -3 }), -19, 0, { end: true });

  // Underneath, a slow beat out of the lowest part of a shot, and a hum that was once a tail.
  const beat = cut('guns/Kickback', { high_cut: 140, end: 0.4, fade_out: 0.2, bass_db: 4 });
  for (const step of [16, 20, 24, 28, 34, 38, 46, 50, 79, 83, 87]) play(s(step), beat, -17.5);
  for (const step of [18, 22, 26, 36, 40, 44, 81, 85]) play(s(step), cut('headshots/Eggshell', { low_cut: 3000 }), -30, step % 4 ? 0.3 : -0.3);
  const tail = get(cut('guns/Long Walk', { pitch: -12, start: 0.3, high_cut: 260 }));
  const hum = new Float32Array(total);
  const long = 1.6 * RATE;
  for (let n = 0; n * long * 0.25 < total; n++) {
    const from = Math.round(n * long * 0.25);
    const into = Math.round(((n * 0.37) % 1) * Math.max(0, tail.length - long));
    // Pieces of it over each other, evened out, so that nothing sticks out.
    let top = 0;
    for (let i = 0; i < long; i++) top = Math.max(top, Math.abs(tail[into + i] ?? 0));
    for (let i = 0; i < long; i++) hum[(from + i) % total] += (((tail[into + i] ?? 0) / Math.max(top, 1e-6)) * Math.sin((Math.PI * i) / long) ** 2) / 2;
  }
  play(0, filter(hum, RATE, 200, false), -27, 0, { whole: true });

  return finish(mix);
}

/** Turns the loudest moments down smoothly, then brings everything to -3.4 dB, so that no peak between two samples gets over -1. */
function finish(mix) {
  const total = mix[0].length;
  const ahead = Math.round(0.003 * RATE);
  const limit = 0.72;
  const need = new Float32Array(total);
  for (let i = 0; i < total; i++) need[i] = Math.min(1, limit / Math.max(Math.abs(mix[0][i]), Math.abs(mix[1][i]), 1e-9));
  let gain = 1;
  const soft = new Float32Array(total);
  // Twice around, so the end knows how the start begins.
  for (let i = 0; i < total * 2; i++) {
    let least = 1;
    for (let k = 0; k <= ahead; k += 4) least = Math.min(least, need[(i + k) % total]);
    gain = least < gain ? gain + (least - gain) * 0.06 : gain + (least - gain) * 0.0004;
    soft[i % total] = gain;
  }
  for (const side of mix) for (let i = 0; i < total; i++) side[i] = Math.tanh((side[i] * soft[i]) / 0.9) * 0.9;
  const top = Math.max(...mix.map((side) => side.reduce((m, v) => Math.max(m, Math.abs(v)), 0)));
  for (const side of mix) for (let i = 0; i < total; i++) side[i] *= db(-3.4) / top;
  return mix;
}

export function save(path, mix) {
  const n = mix[0].length;
  const b = Buffer.alloc(44 + n * 4);
  b.write('RIFF', 0, 'latin1');
  b.writeUInt32LE(36 + n * 4, 4);
  b.write('WAVEfmt ', 8, 'latin1');
  for (const [at, v, wide] of [[16, 16, 4], [20, 1], [22, 2], [24, RATE, 4], [28, RATE * 4, 4], [32, 4], [34, 16]]) wide ? b.writeUInt32LE(v, at) : b.writeUInt16LE(v, at);
  b.write('data', 36, 'latin1');
  b.writeUInt32LE(n * 4, 40);
  for (let i = 0; i < n; i++) for (const c of [0, 1]) b.writeInt16LE(Math.round(mix[c][i] * 32767), 44 + i * 4 + c * 2);
  writeFileSync(path, b);
}

if (import.meta.filename === process.argv[1]) {
  const [exe, work] = process.argv.slice(2);
  save(join(work, 'sound.wav'), soundtrack(exe, work));
}
