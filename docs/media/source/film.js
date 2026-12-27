// The film: what is where at every moment. `seek(t)` draws the picture for `t` seconds, always the same one.

import { CUES, FOUND, GUNS, LENGTH, NAME, OLD, PICK as SOUND, POPULAR, SEARCH, STEP } from './cues.js';
import { camera, flat, HEIGHT, machine, place, WIDTH } from './gl.js';
import { carry, clamp, dash, decay, during, glide, inOut, leave, lerp, out, over, path, push, settle, spring, track } from './motion.js';
import { corridor } from './range.js';
import * as ui from './ui.js';

const waves = await (await fetch('waves.json')).json();
const face = new FontFace('Archivo', 'url(archivo.woff2)', { weight: '100 900', stretch: '62% 125%' });
document.fonts.add(await face.load());

const m = machine(document.querySelector('canvas'));
const { AT } = ui;
const s = (n) => n * STEP;
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
const DARK = rgb(ui.C.screen);
const CHASSIS = rgb(ui.C.chassis);
/** The share of a frame during which the shutter is open. */
const SHUTTER = 0.62;

/** The app shows the workbench before this, and the range after it. */
const INSIDE = s(57.4);
/** From here on only the end card is left. */
const EMPTY = s(94.5);
const CARBINE = 5;
const PICKED = FOUND.indexOf(SOUND);

const length = (v) => (v < 1 ? `${Math.round(v * 1000)} ms` : `${v.toFixed(2)} s`);
const line = (name) => {
  if (name.startsWith('# ')) return { heading: name.slice(2) };
  const { bars, seconds, takes } = waves.small[name];
  return { name, bars, length: takes > 1 ? `${takes} takes` : length(seconds) };
};
const guns = GUNS.map(([name, sound]) => ({ name, bars: waves.small[sound].bars }));
const [popular, found] = [POPULAR, FOUND].map((names) => names.map(line));

// ---- The big waveform ----

const COUNT = waves.big.old.length / 3;
/** The middle of the waveform, and how tall it can get. */
const WAVE = { y: AT.trim.y + 12 + 76, half: 74 };
const PITCH = AT.trim.w / COUNT;
const bass = (t) => glide(clamp((t - CUES.bass.from) / (CUES.bass.to - CUES.bass.from)));
const punch = (t) => glide(clamp((t - CUES.punch.from) / (CUES.punch.to - CUES.punch.from)));
const LAST = waves.seconds.trim / waves.seconds.new;
const end = (t) => lerp(1, LAST, glide(clamp((t - CUES.trim.from) / (CUES.trim.to - CUES.trim.from))));

/** Between a row of real sounds, each with a little more of something. */
function among(list, share, i) {
  const at = share * (list.length - 1);
  const k = Math.min(Math.floor(at), list.length - 2);
  return lerp(list[k][i], list[k + 1][i], at - k);
}
const { big } = waves;
const withBass = [big.new, ...big.bass];
const withPunch = [big.bass.at(-1), ...big.punch];
function height(i, b, t) {
  const at = i * 3 + b;
  const x = i / COUNT;
  if (t < CUES.drop - 0.05) return ui.tall(big.old[at]) * spring(t - CUES.shot - x * 0.11, 4.8, 0.44);
  if (t < CUES.bass.from) {
    const front = CUES.drop + x * 0.15;
    return Math.max(ui.tall(big.old[at]) * (1 - over(t, front - 0.05, 0.07, leave)), ui.tall(big.new[at]) * spring(t - front, 4.4, 0.62));
  }
  const v = t < CUES.punch.from ? among(withBass, bass(t), at) : among(withPunch, punch(t), at);
  if (t < CUES.trim.from) return ui.tall(v);
  const cut = over(t, CUES.trim.to, 0.22);
  const outside = clamp((x - end(t)) * 14);
  return lerp(ui.tall(v), ui.tall(big.trim[at]), cut) * (1 - 0.62 * outside);
}
/** Every shot shakes the waveform once more. */
const PLAYS = [[CUES.shot, waves.seconds.old, 1, 'old'], [CUES.drop, waves.seconds.new, 1, 'new'], [CUES.bass.play, waves.seconds.new, 1, 'new'], [CUES.punch.play, waves.seconds.new, 1, 'new'], [CUES.trim.play, waves.seconds.trim, LAST, 'trim']];
function pump(i, t) {
  let v = 1;
  for (const [at, seconds, share] of PLAYS) {
    if (at > CUES.drop) v += 0.2 * push(t - at - (i / COUNT) * 0.1, 5, 13);
    const k = (t - at) / seconds;
    if (k > 0 && k < 1) v += 0.16 * (1 - k) * Math.exp(-(((i / COUNT - k * share) / 0.035) ** 2));
  }
  return v;
}
/** With that shake, but never over the ruler. */
function raised(i, b, t) {
  const v = height(i, b, t) * pump(i, t);
  return v < 0.9 ? v : 0.9 + 0.13 * (1 - Math.exp((0.9 - v) / 0.13));
}
/** Where the playhead is, as a share of the waveform, or nothing. */
function playhead(t) {
  for (const [at, seconds, share] of PLAYS) {
    const where = ((t - at) / seconds) * share;
    if (t >= at && t < at + seconds && where < end(t) && !(t > CUES.drop - 0.06 && at < CUES.drop)) return where;
  }
  return null;
}
/** How loud the low, middle and high parts are right now, for the meter and the mark. */
export function levels(t) {
  const top = [0, 0, 0];
  const add = (at, name, gain = 1) => {
    const list = waves.levels[name];
    for (let back = 0; back < 0.24; back += 0.012) {
      const i = Math.floor((t - back - at) / waves.levels.step) * 3;
      if (i < 0 || i >= list.length) continue;
      for (let b = 0; b < 3; b++) top[b] = Math.max(top[b], ui.tall(list[i + b]) * gain - back * 2.6);
    }
  };
  for (const [at, , , name] of PLAYS) add(at, name);
  for (const at of CUES.burst) add(at, 'trim');
  return top;
}

// ---- The camera ----

/** How long a sound is on its way from the library to the gun. */
const CARRY = CUES.drop - 0.03 - CUES.grab - 0.06;
const FULL = { x: AT.range.x + AT.range.w / 2, y: AT.range.y + AT.range.h / 2, zoom: HEIGHT / AT.range.h };
const HERO = { x: AT.trim.x + AT.trim.w / 2, y: WAVE.y, zoom: WIDTH / AT.trim.w };
const DIVE = { x: AT.trim.x + AT.trim.w * 0.5, zoom: 5.2 };
const plunge = [s(54.1), INSIDE - s(54.1) + 0.05];
const cam = {
  x: track(HERO.x, [s(8), 1.35, 624], [s(15.6), 0.95, 926], [CUES.grab + 0.04, CARRY + 0.12, 424, carry], [s(33.6), 0.8, 574], [...plunge, DIVE.x, settle]),
  y: track(HERO.y, [s(8), 1.35, 256], [s(15.6), 0.95, 200], [CUES.grab + 0.04, CARRY + 0.12, 178, carry], [s(33.6), 0.8, 275], [...plunge, WAVE.y, inOut]),
  zoom: track(Math.log(HERO.zoom), [s(2), 1.2, Math.log(HERO.zoom * 1.035), settle], [s(8), 1.35, Math.log(0.945)], [s(15.6), 0.95, Math.log(1.72)], [s(25), 0.55, Math.log(1.36), inOut], [s(28.2), 0.6, Math.log(1.5)], [s(33.6), 0.8, Math.log(1.52)], [...plunge, Math.log(DIVE.zoom), dash]),
  rx: track(0, [s(7.6), 0.8, 13, inOut], [s(12), 0.95, 0], [s(15.6), 0.9, 3], [s(25.4), 0.8, 5], [s(33.4), 0.8, 7], [s(53.4), 0.36, 0, inOut]),
  ry: track(0, [s(7.6), 0.8, -17, inOut], [s(12), 1, 0], [s(15.6), 0.9, 11], [s(25.4), 0.95, -9, inOut], [s(33.4), 0.8, 0]),
  rz: track(0, [s(7.6), 0.8, 2.6, inOut], [s(12), 0.9, 0], [s(25.4), 0.5, -1.2, inOut], [s(29), 0.6, 0]),
};
/** The same for the range. It starts right in front of its screen. */
const cam2 = {
  x: track(FULL.x, [s(75.4), 0.75, 640], [s(78.7), 0.85, 962], [s(91), 0.62, FULL.x, inOut]),
  y: track(FULL.y, [s(75.4), 0.75, 262], [s(78.7), 0.85, 430], [s(91), 0.62, FULL.y, inOut]),
  zoom: track(Math.log(FULL.zoom), [s(75.4), 0.75, Math.log(1.06)], [s(78.7), 0.85, Math.log(2.2)], [s(91), 0.62, Math.log(2), inOut]),
  rx: track(0, [s(75.4), 0.7, 7], [s(78.7), 0.85, 10], [s(91), 0.5, 0, inOut]),
  ry: track(0, [s(75.4), 0.7, -8], [s(78.7), 0.85, 9], [s(91), 0.5, 0, inOut]),
  rz: track(0, [s(75.4), 0.5, 1, inOut], [s(78.7), 0.8, 0]),
};
/** Another view of the app, for the picture that GitHub shows with a link. */
let still = null;
function eye(t) {
  if (still) return still;
  const c = t < INSIDE ? cam : cam2;
  let zoom = Math.exp(c.zoom(t));
  let [x, y] = [c.x(t), c.y(t)];
  let rz = c.rz(t);
  // Shots are felt.
  for (const [at, most] of [[CUES.shot, 1], [CUES.drop, 0.55], [CUES.bass.play, 0.3], [CUES.punch.play, 0.34], [CUES.trim.play, 0.3]]) {
    if (t < at) continue;
    const k = t - at;
    // The small ones are over soon, so that what they shake can be read.
    const force = most > 0.5 ? most : most * (1 - over(k, 0.12, 0.18, inOut));
    if (force <= 0) continue;
    zoom *= 1 + 0.05 * force * decay(k, 0.09) * Math.min(k / 0.022, 1);
    x += (force * 7 * push(k, 11, 15)) / zoom;
    y += (force * 9 * push(k, 9, 14)) / zoom;
    rz += force * 0.35 * push(k, 8, 13);
  }
  return { x, y, zoom, rx: c.rx(t), ry: c.ry(t), rz };
}
/** How wide the lens is open. */
const aperture = track(5, [s(7.6), 0.5, 26], [s(13), 0.7, 5], [s(25), 0.3, 12], [s(31), 0.4, 5], [s(54.2), 0.4, 20], [INSIDE, 0, 6], [s(75.4), 0.5, 14], [s(81.8), 0.6, 6]);

/** Light from the upper left: a sheet that leans away from it is darker. */
function light(rx, ry) {
  const [a, b] = [(rx * Math.PI) / 180, (ry * Math.PI) / 180];
  return clamp(1 + (0.3 * Math.sin(b) * -0.55 + 0.3 * Math.sin(a) * 0.8) * 1.1, 0.55, 1.25);
}

// ---- The hand ----

const on = (part, x, y) => [AT[part].x + x, AT[part].y + y];
const FIELD = on('library', ui.SEARCH.x, ui.SEARCH.y);
const PICK = on('library', 168, ui.tops(found)[PICKED] + 26);
const TARGET = on('rack', 126, ui.rowOf(CARBINE) + 3);
const knob = (name) => ui.KNOBS.flatMap(([, list]) => list).find((k) => k[0] === name)[1];
const BASS = on('knobs', knob('Bass') + 4, ui.DIAL + 5);
const PUNCH = on('knobs', knob('Punch') + 4, ui.DIAL + 5);
const GRIP = (t) => [AT.trim.x + AT.trim.w * end(t) - 4, AT.trim.y + 128];
const BUTTON = on('bottom', ui.INSTALL.x + 74, ui.INSTALL.y + 24);
const hand = path(
  [s(13.2), 1215, 520], [CUES.search - 0.07, ...FIELD, 0.16, 0.6], [CUES.search + 0.14, ...FIELD], [CUES.grab - 0.06, ...PICK, -0.14, 0.52], [CUES.grab + 0.05, ...PICK],
  [CUES.drop - 0.03, ...TARGET, 0.1, CARRY, carry], [s(33), ...TARGET], [CUES.bass.from - 0.06, ...BASS, -0.1, 0.52],
  [CUES.bass.from, (t) => [BASS[0] + 3 * bass(t), BASS[1] - 44 * bass(t)]], [s(41.6), (t) => [BASS[0] + 3 * bass(t), BASS[1] - 44 * bass(t)]],
  [CUES.punch.from - 0.06, ...PUNCH, 0.12, 0.42], [CUES.punch.from, (t) => [PUNCH[0] + 2 * punch(t), PUNCH[1] - 34 * punch(t)]], [s(48), (t) => [PUNCH[0] + 2 * punch(t), PUNCH[1] - 34 * punch(t)]],
  [CUES.trim.from - 0.05, GRIP, 0, -0.12, 0.4], [CUES.trim.from, GRIP], [s(54.2), GRIP],
  [s(56), 700, 330],
);
const hand2 = path([s(77.6), 900, 330], [CUES.install - 0.06, ...BUTTON, 0.14, 0.66], [CUES.install + 0.22, ...BUTTON], [s(87.2), BUTTON[0] - 26, BUTTON[1] + 44, 0.1, 0.5]);
const PRESSES = [[CUES.search, CUES.search + 0.09], [CUES.grab, CUES.drop], [CUES.bass.from, CUES.bass.to + 0.06], [CUES.punch.from, CUES.punch.to + 0.06], [CUES.trim.from, CUES.trim.to + 0.06], [CUES.install, CUES.install + 0.1]];
const pressed = (t) => PRESSES.reduce((v, [a, b]) => Math.max(v, during(t, a - 0.02, b, 0.07, 0.14)), 0);

// ---- Sheets ----

const sheet = {
  title: m.sheet(AT.title.w, AT.title.h, 2.5), rack: m.sheet(AT.rack.w, AT.rack.h), head: m.sheet(AT.head.w, AT.head.h), trim: m.sheet(AT.trim.w, AT.trim.h),
  result: m.sheet(AT.result.w, AT.result.h), knobs: m.sheet(AT.knobs.w, AT.knobs.h), library: m.sheet(AT.library.w, AT.library.h, 3.4), bottom: m.sheet(AT.bottom.w, AT.bottom.h, 4),
  carried: m.sheet(302, 50, 4), cursor: m.sheet(26, 30, 5), sign: m.sheet(360, 46, 3), ammo: m.sheet(280, 48, 4), line: m.sheet(560, 40, 3), free: m.sheet(420, 48, 3),
};
sheet.cursor.paint('', ui.cursor);
sheet.carried.paint('', (g) => ui.carried(g, found[PICKED]));
// The name of the app may have any length. A long one gets a little smaller, and the rest makes room for it.
const word = { size: 96 };
const written = (g, size) => ui.text(g, NAME, 2, 88, { size, weight: 690, wide: 'very', spacing: -0.03 });
sheet.sign.paint('name', (g) => (word.w = written(g, 96)));
word.size *= Math.min(1, 640 / word.w);
word.w = Math.ceil(word.w * (word.size / 96));
word.sheet = word.w + 12;
sheet.name = m.sheet(word.sheet, 120, 3);
sheet.name.paint('', (g) => written(g, word.size));
sheet.line.paint('', (g) => ui.text(g, 'Sound packs for FiveM and GTA V', 280, 28, { size: 26, weight: 480, colour: ui.C.ink2, align: 'center' }));
sheet.free.paint('', (g) => {
  g.fillStyle = '#1f2023';
  g.beginPath();
  g.roundRect(1, 1, 418, 46, 23);
  g.fill();
  Object.assign(g, { strokeStyle: 'rgb(255 255 255 / 0.13)', lineWidth: 1 });
  g.stroke();
  ui.text(g, 'Free and open source. No account.', 210, 30.5, { size: 19.5, weight: 540, align: 'center' });
});
sheet.said = m.sheet(420, 120);
sheet.said.paint('', (g) => ['Make sound packs for', 'FiveM and GTA V.', 'Free and open source.'].forEach((words, i) => ui.text(g, words, 2, 30 + i * 37, { size: 28, weight: 500, colour: i > 1 ? ui.C.ink3 : ui.C.ink2 })));
const GAP = 34;

const SIGNS = [[s(14.6), 'Pick a sound'], [s(35), 'Shape it'], [s(56), 'Hear it'], [s(77.6), 'Play it in FiveM']];
const signs = SIGNS.map(([at, words]) => {
  let w = 0;
  sheet.sign.paint(words, (g) => (w = ui.text(g, words, 0, 0, { size: 21, weight: 600, wide: true })));
  return { at, words, w: w + 54 + 24 };
});

/** Draws what is written on every part of the app. */
function paint(t) {
  const now = levels(t).map((v) => Math.round(clamp(v) * 20) / 20);
  const inside = t >= INSIDE;
  sheet.title.paint(`${inside}`, (g) => ui.title(g, { view: inside ? 1 : 0, levels: [1, 1, 1, 1, 1] }));

  const swapped = t > CUES.drop + 0.05;
  const thump = push(t - CUES.drop, 3.4, 7);
  const aim = during(t, CUES.drop - 0.2, CUES.drop + 0.12, 0.1, 0.25);
  const mine = inside || t > CUES.trim.to + 0.1 ? shrink(big.trim) : swapped ? found[PICKED].bars : guns[CARBINE].bars;
  sheet.rack.paint(`${swapped}${inside}${t > CUES.trim.to + 0.1}${thump.toFixed(3)}${aim.toFixed(2)}`, (g) => ui.rack(g, { guns, chosen: CARBINE, aim, thump, bars: mine }));

  if (!inside) {
    const at = t > s(16) ? playhead(t) : null;
    sheet.head.paint(`${at != null}`, (g) => ui.head(g, { playing: at != null }));
    const e = end(t);
    const seen = over(t, s(9), 0.5) * (1 - over(t, CUES.dive - 0.08, 0.16));
    const old = t < CUES.drop;
    // The new sound is shorter, so the ruler stretches.
    const span = lerp(waves.seconds.old, waves.seconds.new, over(t, CUES.drop, 0.3, glide));
    sheet.trim.paint(`${e.toFixed(4)}${seen.toFixed(3)}${at?.toFixed(4)}${span}`, (g) => ui.trim(g, { seconds: span, end: e, head: t < s(55) ? at : null, shown: seen }));
    const turn = over(t, CUES.drop, 0.3);
    const strip = Array.from({ length: 84 * 3 }, (_, k) => 255 * height(Math.floor((Math.floor(k / 3) / 84) * COUNT), k % 3, t) ** (1 / 0.72));
    const seconds = span * e;
    sheet.result.paint(`${turn.toFixed(3)}${at?.toFixed(3)}${strip.reduce((a, b) => a + b, 0).toFixed(0)}${e}`, (g) => ui.result(g, { name: OLD, next: SOUND, turn, bars: strip, seconds: length(seconds), head: at, end: 1 }));
    const [b, p] = [bass(t), punch(t)];
    const held = t > CUES.bass.from - 0.02 && t < CUES.bass.to + 0.1 ? 'Bass' : t > CUES.punch.from - 0.02 && t < CUES.punch.to + 0.1 ? 'Punch' : null;
    const db = Math.round(b * 24) / 2;
    sheet.knobs.paint(`${b.toFixed(4)}${p.toFixed(4)}${held}`, (g) => ui.knobs(g, {
      held, values: { Bass: { at: 0.5 + b / 3, shown: `${db > 0 ? '+' : ''}${db} dB` }, Punch: { at: 0.5 + 0.3 * p, shown: `${Math.round(p * 12) * 5}%` } },
    }));
    const typed = SEARCH.slice(0, CUES.letters.filter((at) => t >= at).length);
    const focus = Math.round(over(t, CUES.search, 0.12) * (1 - over(t, CUES.grab, 0.2)) * 20) / 20;
    const caret = focus > 0.5 && (t < CUES.letters.at(-1) + 0.3 || Math.floor(t / 0.4) % 2 === 0);
    const gone = over(t, CUES.letters[0], 0.24);
    const came = (i) => over(t, CUES.rows + i * 0.04, 0.4);
    const pointed = { row: PICKED, k: Math.round(during(t, CUES.grab - 0.16, CUES.grab + 0.06) * 40) / 40 };
    const taken = { row: PICKED, k: Math.round(during(t, CUES.grab + 0.02, CUES.drop + 0.1, 0.12, 0.3) * 40) / 40 };
    sheet.library.paint([typed, focus, caret, gone, came(0), came(found.length - 1), pointed.k, taken.k].join(), (g) => ui.library(g, { before: popular, after: found, gone, came, typed, focus, caret, count: waves.popular, pointed, taken }));
  } else {
    const left = 30 - CUES.burst.filter((b) => t >= b).length;
    const fired = CUES.burst.findLast((b) => t >= b);
    const kick = fired == null ? 1 : over(t, fired, 0.12);
    sheet.ammo.paint(`${left}${kick.toFixed(2)}`, (g) => ui.ammo(g, { left, size: 30, kick }));
  }

  const [good, busy, finished] = [over(t, CUES.done, 0.34, settle), during(t, CUES.install + 0.04, CUES.done + 0.02, 0.16, 0.01), over(t, CUES.done + 0.02, 0.3)];
  const installing = CUES.steps.reduce((v, at, i) => v + 0.25 * over(t, at - 0.03, 0.1 + (i % 2) * 0.02, out), 0);
  const press = Math.max(0, during(t, CUES.install - 0.02, CUES.install + 0.1, 0.07, 0.2));
  sheet.bottom.paint(`${now}${good.toFixed(3)}${busy.toFixed(3)}${finished.toFixed(3)}${installing.toFixed(3)}${press.toFixed(3)}`, (g) => ui.bottom(g, { levels: now, good, installing, press, busy, finished }));

  const i = signs.findLastIndex((g) => t >= g.at);
  if (i >= 0) {
    const [from, to] = [signs[Math.max(i - 1, 0)], signs[i]];
    const turn = i ? over(t, to.at, 0.34, settle) : 1;
    const w = lerp(from.w, to.w, i ? spring(t - to.at, 2.4, 0.72) : 1);
    sheet.sign.paint(`${i}${turn.toFixed(3)}${w.toFixed(2)}`, (g) => ui.sign(g, { w, h: 46, words: from.words, next: to.words, turn }));
    sheet.sign.now = w;
  }
}
/** The big waveform with fewer bars, for a list. */
function shrink(bars, count = 22) {
  const out_ = [];
  const n = (bars.length / 3) * LAST;
  for (let i = 0; i < count; i++) for (let b = 0; b < 3; b++) out_.push(Math.max(...Array.from({ length: Math.ceil(n / count) }, (_, k) => bars[(Math.floor((i / count) * n) + k) * 3 + b])));
  return out_;
}

// ---- Into the range ----

/** How far the lens of the range is from the picture, in pixels. */
const range = corridor(m, { levels: waves.levels, tall: ui.tall });
const PLANE = 4;
/** The waveform mirrors itself and folds back until both halves line the walls. Then it runs off. */
function folded(t, list, lights) {
  const view = eye(t);
  const middle = (view.x - AT.trim.x) / PITCH;
  const scale = (view.zoom * PLANE) / range.FOCAL;
  const twin = spring(t - CUES.trim.play - 0.13, 2.8, 0.62);
  for (let i = 0; i < COUNT; i++) {
    const flat_ = (AT.trim.x + (i + 0.5) * PITCH - view.x) * scale;
    const h = [0, 1, 2].map((b) => Math.max(raised(i, b, t), b === 2 ? 0.01 : 0));
    // What lies right of the middle makes room for the other half.
    if (i > middle) {
      const k = 1 - over(t, CUES.trim.play + 0.08, 0.12);
      if (k > 0) list.push(flat_, (view.y - WAVE.y) * scale, PLANE, ...h.map((v) => v * WAVE.half * scale * k), 1, 0, i / COUNT > LAST ? 0 : 1, k);
      continue;
    }
    const deep = i / middle;
    const from = s(55.8) + deep * 0.1;
    const k = inOut((t - from) / 0.5);
    const gone = Math.max(0, t - from - 0.3);
    const z = lerp(PLANE, 1.2 + deep * 17, k) + 36 * gone ** 1.7;
    const y = lerp((view.y - WAVE.y) * scale, range.MIDDLE - range.EYE, k);
    const turn = (clamp(k * 1.25) * Math.PI) / 2;
    const seen = Math.exp(-z * 0.03) * (1 - over(t, HANDED, 0.045, (v) => clamp(v)));
    for (const side of [-1, 1]) {
      const grown = side < 0 ? 1 : twin;
      const tall = h.map((v) => v * lerp(WAVE.half * scale, 1.12, k) * grown);
      list.push(lerp(flat_ * -side, side * range.WALL, k), y, z, ...tall, Math.cos(turn), Math.sin(turn), 1, seen * clamp(grown * 5));
    }
    if (k > 0.3) lights.push([z, ...h.map((v) => v * k)]);
  }
  return lerp(PITCH * 0.62 * scale, 0.115, over(t, s(55.8), 0.5, inOut));
}
const FOLD = [CUES.trim.play + 0.01, s(63)];
/** From here on the range draws the waveform itself, so that the rifle and the floor know about it. */
const HANDED = s(59.5);

// ---- One picture ----

const MARK = [[4, 10.5, 0], [9.6, 10.5, 0], [15.2, 9.4, 1], [20.8, 6.6, 1], [26.4, 2.6, 2]];
const LAND = { title: { y: -150, z: 240, rx: -30 }, rack: { x: -330, z: 260, ry: -46 }, library: { x: 380, z: 260, ry: 46 }, head: { y: -40, z: 130 }, result: { y: 40, z: 90 }, knobs: { y: 230, z: 280, rx: 40 }, bottom: { y: 180, z: 200, rx: 34 } };
const WHEN = { ...CUES.land, head: CUES.land.title + 0.04, result: CUES.land.library };

function compose(t, view, shift, texture) {
  const inside = t >= INSIDE;
  const look = eye(t);
  const lit = light(look.rx, look.ry);
  if (t < EMPTY) {
    const leaving = over(t, CUES.outro - 0.06, 0.4, inOut);
    const put = (name, extra = {}, shown = 1) => {
      const from = LAND[name];
      const k = over(t, WHEN[name] - 0.44, 0.6, settle);
      if (k <= 0) return;
      const far = 1 - k;
      const press = -5 * push(t - WHEN[name] + 0.02, 3.2, 12);
      const [rx, ry] = [(from.rx ?? 0) * far, (from.ry ?? 0) * far];
      const at = { ...AT[name], x: AT[name].x + (from.x ?? 0) * far, y: AT[name].y + (from.y ?? 0) * far, z: (from.z ?? 0) * far + press, rx, ry, ...extra };
      if (far > 0.004) m.plate(place(view, { ...at, x: at.x + 6 * far, y: at.y + 26 * far + 4, z: 0, rx: 0, ry: 0 }), at.w, at.h, [0, 0, 0, 0.42 * clamp(far * 5) * clamp(k * 3)], { round: 10, soft: 14 + 60 * far });
      m.picture(sheet[name].tex, place(view, at), at.w, at.h, { alpha: clamp(k * 4) * (1 - leaving) * shown, light: lit * light(rx, ry) });
    };
    // The dark screen. At first it is all there is.
    const small = over(t, s(8), 1.05, inOut);
    if (!inside) {
      const { x, y, w, h } = AT.trim;
      const [ow, oh] = [lerp(900, w, small), lerp(520, h, small)];
      m.plate(place(view, { x: x + w / 2 - ow / 2, y: lerp(WAVE.y - oh / 2, y, small), w: ow, h: oh }), ow, oh, [...DARK.map((v) => v * lerp(1, lit, small)), 1], { round: 8 });
    } else {
      const { x, y, w, h } = AT.range;
      const grown = 60 * leaving;
      const at = { x: x - grown, y: y - grown, w: w + grown * 2, h: h + grown * 2 };
      m.plate(place(view, at), at.w, at.h, [...DARK, 1], { round: 8 });
      m.picture(texture, place(view, AT.range), w, h, { alpha: over(t, INSIDE - 0.02, 0.2, settle) * (1 - over(t, CUES.outro - 0.1, 0.3, inOut)), round: 8, part: [0, 1, 1, -1] });
    }

    if (!(t > FOLD[0] && t < FOLD[1])) {
      if (!inside) {
        const list = [];
        const stretch = lerp(1.5, 1, small);
        for (let i = 0; i < COUNT; i++) {
          const h = [0, 1, 2].map((b) => raised(i, b, t) * WAVE.half * stretch);
          h[2] = Math.max(h[2], 0.72);
          const quiet = t < CUES.shot + (i / COUNT) * 0.11 ? 0.42 : 1;
          list.push(AT.trim.x + (i + 0.5) * PITCH, WAVE.y, 1, ...h, 1, 0, i / COUNT > end(t) ? 0 : 1, quiet);
        }
        m.bars(view, list, PITCH * 0.62);
      }
    }
    if (!inside) {
      m.picture(sheet.trim.tex, place(view, { ...AT.trim, z: 2 }), AT.trim.w, AT.trim.h);
      if (still || t < s(37)) put('head', {}, still ? 1 : 1 - over(t, s(34.2), 0.3, inOut));
      put('result');
      put('knobs');
      put('library');
    } else {
      const seen = over(t, CUES.draw + 0.15, 0.3) * (1 - over(t, CUES.outro - 0.2, 0.2));
      m.picture(sheet.ammo.tex, place(view, { x: AT.range.x + lerp(98, 22, over(t, s(75.4), 0.7, glide)), y: AT.range.y + AT.range.h - 66, w: 252, h: 43.2, z: 3 }), 252, 43.2, { alpha: seen });
    }
    if (!still) {
      put('rack');
      put('title');
      put('bottom');
    }

    if (!inside && t > CUES.grab && t < CUES.drop + 0.2) {
      const lift = spring(t - CUES.grab, 3.2, 0.6);
      const down = over(t, CUES.drop - 0.02, 0.15, settle);
      const [hx, hy] = hand(Math.min(t, CUES.drop) - 0.035);
      const [px] = hand(t - 0.1);
      const speed = clamp((hx - px) / 60, -1, 1);
      const w = 302;
      const at = { x: lerp(PICK[0] - 158, hx - 96, lift), y: lerp(PICK[1] - 27, hy - 34, lift), w, h: 50, z: 46 * lift * (1 - down), rz: -4.5 * speed * (1 - down), scale: lerp(1 + 0.05 * lift, 0.5, down) };
      at.x = lerp(at.x, AT.rack.x + 110 - w / 2, down);
      at.y = lerp(at.y, AT.rack.y + ui.rowOf(CARBINE) - 25, down);
      m.plate(place(view, { ...at, x: at.x + 5, y: at.y + 16 * lift, z: 1 }), w, 50, [0, 0, 0, 0.5 * lift * (1 - down)], { round: 9, soft: 24 });
      m.picture(sheet.carried.tex, place(view, at), w, 50, { alpha: 1 - down, light: lit * 1.03 });
    }

    const move = inside ? hand2 : hand;
    const shown = still ? 0 : inside ? over(t, s(78.2), 0.2) * (1 - over(t, s(87), 0.25)) : over(t, s(14.4), 0.2) * (1 - over(t, s(54), 0.16));
    if (shown > 0) {
      const [x, y] = move(t);
      const scale = (1.5 / look.zoom) * (1 - 0.13 * pressed(t));
      const size = [26, 30];
      const at = { x: x - 4, y: y - 2.5, w: size[0], h: size[1], z: 5 + 42 * during(t, CUES.grab, CUES.drop) };
      // It shrinks towards its tip.
      at.x = x - size[0] / 2 + (size[0] / 2 - 4) * scale;
      at.y = y - size[1] / 2 + (size[1] / 2 - 2.5) * scale;
      m.picture(sheet.cursor.tex, place(view, { ...at, x: at.x + 1.5 * scale, y: at.y + 3 * scale, scale, z: 4 }), ...size, { alpha: 0.35 * shown, light: 0 });
      m.picture(sheet.cursor.tex, place(view, { ...at, scale }), ...size, { alpha: shown });
    }
  }

  if (t > FOLD[0] && t < HANDED + 0.05) {
    const list = [];
    const wide = folded(t, list, []);
    m.bars(range.view(shift), list, wide);
  }
  if (still) beside(flat(shift));
  else front(t, flat(shift));
}

/** The words next to that other view. */
function beside(view) {
  const list = MARK.map(([at, half, b]) => {
    const heights = [0, 0, 0];
    heights[b] = (half + 1.7) * 3.1;
    return [109 + (at - 15.2) * 3.1, 206, 0, ...heights, 1, 0, 1, 1];
  }).flat();
  m.bars(view, list, 3.4 * 3.1);
  // As wide as there is room next to the app, with its lower edge on the same line.
  const k = Math.min(0.82, 474 / word.w);
  const [w, h] = [word.sheet * k, 120 * k];
  m.picture(sheet.name.tex, place(view, { x: 65 - 2 * k, y: 334 - 88 * k, w, h }), w, h);
  m.picture(sheet.said.tex, place(view, { x: 64, y: 366, w: 420, h: 120 }), 420, 120);
}

const CENTRE = { x: WIDTH / 2, y: 262 };
/** What lies on the picture itself: the sign, then the end card. */
function front(t, view) {
  const first = signs[0].at;
  if (t < first) return;
  const w = sheet.sign.now;
  const come = spring(t - first, 2.2, 0.7);
  const go = over(t, CUES.outro, 0.26, inOut);
  const top = lerp(-60, 18, come);
  const x = WIDTH / 2 - w / 2;
  m.plate(place(view, { x, y: top + 8, w, h: 46 }), w, 46, [0, 0, 0, 0.34 * (1 - go)], { round: 23, soft: 20 });
  m.picture(sheet.sign.tex, place(view, { x, y: top, w: 360, h: 46, scale: 1 }), 360, 46, { alpha: 1 - go });

  // The mark leaves the sign, grows, and becomes the logo. In the end it is the silence that the film starts with.
  const fly = over(t, CUES.outro + 0.02, CUES.logo - CUES.outro - 0.02, glide);
  const close = over(t, CUES.close, 0.34, inOut);
  const aside = over(t, CUES.logo + 0.02, 0.62, glide) * (1 - over(t, CUES.close - 0.12, 0.36, inOut));
  const size = lerp(24, 128, fly) * (1 + 0.05 * push(t - CUES.logo, 3, 8));
  const whole = 116 + GAP + word.w;
  const mx = lerp(lerp(x + 31, WIDTH / 2, fly), WIDTH / 2 - whole / 2 + 58, aside);
  const my = lerp(top + 23, CENTRE.y, fly) + Math.sin(Math.PI * fly) * 26;
  const now = levels(t);
  const loud = now.some((v) => v > 0.04);
  const list = [];
  MARK.forEach(([at, half, b], i) => {
    let level = loud ? 0.42 + 0.68 * clamp(now[b] * (1 - 0.13 * (i % 2))) : 1;
    // Each hit of the end card throws the bars up. They fall into place one after the other.
    if (t > CUES.outro) {
      const rest = CUES.settle[i];
      const wild = 0.5 + 0.55 * Math.abs(Math.sin(i * 2.1 + t * (9 + i * 1.7)));
      const free = clamp((t - CUES.outro) / 0.2) * (1 - over(t, rest - 0.04, 0.05));
      level = lerp(1, wild, free) + (t > rest - 0.02 ? 0.42 * push(t - rest + 0.02, 3.4, 8) : 0) + 0.3 * push(t - s(102) - i * 0.045, 2.2, 7);
    }
    const k = size / 32;
    const stay = 1 - close;
    // The ends are round and stand out by half the width.
    const h = Math.max((half * level * stay + 1.7) * k, 0);
    const px = mx + (at - 15.2) * k;
    const heights = [0, 0, 0];
    heights[b] = lerp(h, 1.4, close);
    list.push(lerp(px, WIDTH / 2 + (i - 2) * PITCH * HERO.zoom, close), lerp(my, HEIGHT / 2, close), 0, ...heights, 1, 0, 1, 1 - over(t, CUES.close + 0.32, 0.18));
  });
  const wide = lerp((size / 32) * 3.4, PITCH * HERO.zoom * 0.62, close);
  m.bars(view, list, wide);

  if (t > CUES.close + 0.1) {
    const line = [];
    for (let i = 0; i < COUNT; i++) {
      const px = (i + 0.5) * PITCH * HERO.zoom;
      const k = over(t, CUES.close + 0.17 + (Math.abs(px - WIDTH / 2) / WIDTH) * 0.42, 0.12);
      line.push(px, HEIGHT / 2, 0, 0, 0, 0.72 * HERO.zoom, 1, 0, 1, 0.42 * k);
    }
    m.bars(view, line, PITCH * HERO.zoom * 0.62);
  }

  if (aside > 0) {
    // The name comes out from behind the mark, and goes back there.
    const x1 = WIDTH / 2 - whole / 2 + 116 + GAP - 260 * (1 - aside);
    const hidden = Math.max(0, mx + 66 - x1);
    const all = word.sheet;
    const y = CENTRE.y + 24 - 88 + 34 * (word.size / 96 - 1);
    if (hidden < all) m.picture(sheet.name.tex, place(view, { x: x1 + hidden, y, w: all - hidden, h: 120 }), all - hidden, 120, { alpha: clamp(aside * 3 - 0.3), part: [hidden / all, 0, 1 - hidden / all, 1] });
    const rise = (from) => [spring(t - from, 1.7, 0.86), 1 - over(t, CUES.close - 0.2, 0.2)];
    const [a, a2] = rise(CUES.settle[2]);
    m.picture(sheet.line.tex, place(view, { x: WIDTH / 2 - 280, y: 346 + 18 * (1 - a), w: 560, h: 40 }), 560, 40, { alpha: clamp(a * 1.2) * a2 });
    const [b, b2] = rise(CUES.settle[4]);
    m.picture(sheet.free.tex, place(view, { x: WIDTH / 2 - 210, y: 412 + 18 * (1 - b), w: 420, h: 48, scale: lerp(0.96, 1, b) }), 420, 48, { alpha: clamp(b * 1.2) * b2 });
  }
}

const FINE = 24;
/** Evenly spread, so few pictures already look like many. */
const spread = (i, n) => [((i + 0.5) / n), (i * 0.7548776662 + 0.5) % 1, (i * 0.5698402910 + 0.5) % 1];

document.title = `${NAME}, the film`;
window.LENGTH = LENGTH;
window.seek = (t, count = FINE) => {
  t = ((t % LENGTH) + LENGTH) % LENGTH;
  paint(t);
  const needed = t > INSIDE - 0.02 && t < EMPTY;
  const glow = [];
  if (t > FOLD[0] && t < FOLD[1]) folded(t, [], glow);
  const texture = needed ? range.expose(t, SHUTTER / 60, count, glow, t > HANDED) : null;
  const clear = (i) => (t > EMPTY - 0.2 || t < s(8) ? DARK : t > CUES.outro ? DARK.map((v, c) => lerp(CHASSIS[c], v, over(t, CUES.outro, 0.35, inOut))) : CHASSIS);
  m.expose(count, clear, (i) => {
    const [when, u, v] = spread(i, count);
    const [r, a] = [Math.sqrt(u) * aperture(t), v * 2 * Math.PI];
    // Never before the start, so that the first picture follows the last one.
    const moment = Math.max(0, t + ((when - 0.5) * SHUTTER) / 60);
    // The lens and the place inside the pixel must not go together.
    const shift = [(((i * 0.6180339887) % 1) - 0.5) / WIDTH, (((i * 0.3819660113 * 1.7) % 1) - 0.5) / HEIGHT];
    compose(moment, camera({ ...eye(moment), focus: 0 }, [r * Math.cos(a), r * Math.sin(a)], shift), shift, texture);
  }, Math.round(t * 60) % 64);
};
window.card = (count = 48) => {
  const t = s(41.6);
  paint(t);
  still = { x: 284, y: 262, zoom: 1.4, rx: 11, ry: -29, rz: 3.2 };
  m.expose(count, () => CHASSIS, (i) => {
    const [, u, v] = spread(i, count);
    const [r, a] = [Math.sqrt(u) * 7, v * 2 * Math.PI];
    const shift = [(((i * 0.6180339887) % 1) - 0.5) / WIDTH, (((i * 0.3819660113 * 1.7) % 1) - 0.5) / HEIGHT];
    compose(t, camera({ ...still, focus: 0 }, [r * Math.cos(a), r * Math.sin(a)], shift), shift, null);
  }, 0);
  still = null;
};
window.read = () => m.read();
window.ready = true;
