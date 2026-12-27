// The app, drawn. Sizes and colours follow app/ui/src/styles; words are the app's own.

import { NAME } from './cues.js';
import { clamp, lerp } from './motion.js';

export const C = {
  chassis: '#1b1c1e', deck: '#232427', raised: '#2e2f33', hover: '#36373c', pressed: '#3f4046', line: '#34353a', line2: '#4a4b51', rim: '#75767d',
  ink: '#f2f0ea', ink2: '#b3b2ad', ink3: '#9a9994', screen: '#101113', screenLine: '#26272b', keyInk: '#17181a', good: '#7fd49a',
};
export const BANDS = ['#ff5c38', '#ffc04a', '#86dcf2'];
const DIM = ['#54382f', '#54472f', '#37484d'];

/** Where things are in the app, in its own pixels. */
export const APP = { w: 1240, h: 540 };
export const AT = {
  title: { x: 0, y: 0, w: 1240, h: 44 },
  rack: { x: 8, y: 44, w: 220, h: 440 },
  head: { x: 236, y: 44, w: 676, h: 60 },
  trim: { x: 244, y: 106, w: 660, h: 184 },
  result: { x: 244, y: 298, w: 660, h: 26 },
  knobs: { x: 244, y: 332, w: 660, h: 152 },
  library: { x: 920, y: 44, w: 312, h: 440 },
  bottom: { x: 0, y: 484, w: 1240, h: 56 },
  range: { x: 236, y: 48, w: 996, h: 432 },
};

// ---- Small tools ----

export function text(g, words, x, y, { size = 14, weight = 500, colour = C.ink, wide = false, align = 'left', spacing = 0 } = {}) {
  g.font = `${weight} ${size}px Archivo`;
  g.fontStretch = wide === 'very' ? 'expanded' : wide ? 'semi-expanded' : 'normal';
  g.letterSpacing = `${spacing * size}px`;
  g.textAlign = align;
  g.fillStyle = colour;
  g.fillText(words, x, y);
  return g.measureText(words).width;
}
/** Cuts off what does not fit, as the app does. */
function short(g, words, room, style) {
  text(g, '', -999, -999, style);
  if (g.measureText(words).width <= room) return words;
  let n = words.length;
  while (n > 1 && g.measureText(`${words.slice(0, n).trimEnd()}…`).width > room) n--;
  return `${words.slice(0, n).trimEnd()}…`;
}
/** Digits that all take the same room, so a running number does not shake. */
function number(g, words, x, y, style) {
  text(g, '0', -999, -999, style);
  const cell = g.measureText('0').width;
  const widths = [...words].map((c) => (/\d/.test(c) ? cell : g.measureText(c).width));
  let at = x - (style.align === 'center' ? widths.reduce((a, b) => a + b, 0) / 2 : style.align === 'right' ? widths.reduce((a, b) => a + b, 0) : 0);
  [...words].forEach((c, i) => {
    text(g, c, at + widths[i] / 2, y, { ...style, align: 'center' });
    at += widths[i];
  });
}
function box(g, x, y, w, h, r, fill, line) {
  g.beginPath();
  g.roundRect(x, y, w, h, r);
  if (fill) {
    g.fillStyle = fill;
    g.fill();
  }
  if (line) {
    g.beginPath();
    g.roundRect(x + 0.5, y + 0.5, w - 1, h - 1, r - 0.5);
    g.strokeStyle = line;
    g.lineWidth = 1;
    g.stroke();
  }
}
/** A panel or a button: a flat shape with a thin light upper edge. */
function part(g, x, y, w, h, r, fill) {
  box(g, x, y, w, h, r, fill);
  g.save();
  g.clip();
  g.fillStyle = 'rgb(255 255 255 / 0.05)';
  g.fillRect(x, y, w, 1);
  g.restore();
}
// Icons from Lucide, which the app uses too.
const ICONS = {
  search: 'M21 21l-4.34-4.34M19 11a8 8 0 1 1-16 0a8 8 0 0 1 16 0', play: 'M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z',
  undo: 'M9 14 4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 0 11H11', redo: 'm15 14 5-5-5-5M20 9H9.5a5.5 5.5 0 0 0 0 11H13',
  settings: 'M14 17H5M19 7h-9M20 17a3 3 0 1 1-6 0a3 3 0 0 1 6 0M10 7a3 3 0 1 1-6 0a3 3 0 0 1 6 0',
  heart: 'M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 0 .818 0A5.49 5.49 0 0 1 22 9.5c0 2.29-1.5 4-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15c-1.5-1.5-3-3.2-3-5.5',
  plus: 'M5 12h14M12 5v14', down: 'm6 9 6 6 6-6', check: 'M20 6 9 17l-5-5', minus: 'M5 12h14', square: 'M5 5h14v14H5z', close: 'M18 6 6 18M6 6l12 12',
  layers: 'M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83zM2 12a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12M2 17a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17',
};
function icon(g, name, x, y, size, colour, { fill = false, weight = 2 } = {}) {
  const p = new Path2D(ICONS[name]);
  g.save();
  g.translate(x, y);
  g.scale(size / 24, size / 24);
  Object.assign(g, { strokeStyle: colour, fillStyle: colour, lineWidth: weight, lineCap: 'round', lineJoin: 'round' });
  if (fill) g.fill(p);
  g.stroke(p);
  g.restore();
}

/** What the app does with a height before it draws it: quiet tails are lifted so they can be seen. */
export const tall = (v) => Math.pow(clamp(v / 255), 0.72);

function wave(g, bars, x, y, w, h, { grown = 1, lit = 1, thick = 0.62, ghost = false } = {}) {
  const n = bars.length / 3;
  const step = w / n;
  for (let i = 0; i < n; i++) {
    const tops = [0, 1, 2].map((b) => tall(bars[i * 3 + b]) * h * (typeof grown === 'function' ? grown(i / n) : grown));
    const order = [0, 1, 2].sort((a, b) => tops[b] - tops[a]);
    order.forEach((b, k) => {
      const high = Math.max(tops[b], k ? 0 : 1);
      if (high < 0.6) return;
      g.fillStyle = (ghost || i / n > lit ? DIM : BANDS)[b];
      g.fillRect(x + i * step, y - high / 2, step * thick, high);
    });
  }
}

export function mark(g, x, y, size, levels = [1, 1, 1, 1, 1]) {
  const s = size / 32;
  [[4, 10.5, 0], [9.6, 10.5, 0], [15.2, 9.4, 1], [20.8, 6.6, 1], [26.4, 2.6, 2]].forEach(([at, half, b], i) => {
    g.strokeStyle = BANDS[b];
    g.lineWidth = 3.4 * s;
    g.lineCap = 'round';
    g.beginPath();
    g.moveTo(x + at * s, y + (16 - half * levels[i]) * s);
    g.lineTo(x + at * s, y + (16 + half * levels[i]) * s);
    g.stroke();
  });
}

const button = (g, words, x, y, w, h, { size = 14, fill = C.raised, colour = C.ink, weight = 540, glyph } = {}) => {
  part(g, x, y, w, h, 7, fill);
  if (glyph) {
    text(g, words, -999, -999, { size, weight });
    const all = g.measureText(words).width + size + 5;
    icon(g, glyph, x + (w - all) / 2, y + (h - size) / 2, size, colour, { fill: glyph === 'play' || glyph === 'stop' });
    text(g, words, x + (w - all) / 2 + size + 5, y + h / 2 + size * 0.35, { size, weight, colour });
  } else text(g, words, x + w / 2, y + h / 2 + size * 0.35, { size, weight, colour, align: 'center' });
};

// ---- The parts of the window ----

const TABS = [['Workbench', 0, 96], ['Range', 100, 64], ['Clips', 168, 58], ['Forge', 230, 62], ['Packs', 296, 62]];
/** `view` goes from 0, the workbench, to 1, the range. */
export function title(g, { view, levels }) {
  mark(g, 14, 12, 20, levels);
  const from = Math.round(42 + text(g, NAME, 42, 27, { size: 15.5, weight: 680, wide: true }) + 14);
  part(g, from + lerp(TABS[0][1], TABS[1][1], view), 7, lerp(TABS[0][2], TABS[1][2], view), 30, 7, C.deck);
  TABS.forEach(([name, x, w], i) => text(g, name, from + x + w / 2, 27, { size: 14, weight: 560, align: 'center', colour: i === Math.round(view) ? C.ink : C.ink2 }));
  icon(g, 'undo', 1022, 14, 16, C.ink2);
  icon(g, 'redo', 1052, 14, 16, C.line2);
  icon(g, 'settings', 1082, 14, 16, C.ink2);
  icon(g, 'minus', 1130, 15, 15, C.ink2, { weight: 1.7 });
  icon(g, 'square', 1168, 16, 13, C.ink2, { weight: 1.9 });
  icon(g, 'close', 1206, 14, 16, C.ink2, { weight: 1.7 });
}

const RACK = [];
{
  let y = 52;
  for (const [name, from, to] of [['SMGs', 0, 3], ['Rifles', 3, 8], ['Shotguns', 8, 10]]) {
    RACK.push({ head: name, y });
    y += 28;
    for (let i = from; i < to; i++, y += 29) RACK.push({ gun: i, y });
    y += 4;
  }
}
/** The middle of a gun's row, from the top of the list. */
export const rowOf = (gun) => RACK.find((r) => r.gun === gun).y + 14.5;

export function rack(g, { guns, chosen, aim, thump, bars }) {
  part(g, 0, 0, 220, 440, 10, C.deck);
  box(g, 10, 10, 200, 32, 7, C.chassis, C.rim);
  icon(g, 'search', 19, 18.5, 15, C.ink3);
  text(g, 'Find a gun or sound', 42, 31, { size: 13.5, colour: C.ink3 });
  for (const row of RACK) {
    if (row.head) {
      icon(g, 'down', 10, row.y + 8, 13, C.ink3);
      text(g, row.head, 28, row.y + 19.5, { size: 14, weight: 580 });
      continue;
    }
    const on = row.gun === chosen;
    const y = row.y;
    if (on) {
      g.save();
      g.translate(110, y + 14.5);
      g.scale(1 + 0.03 * thump, 1 + 0.05 * thump);
      g.translate(-110, -y - 14.5);
      box(g, 6, y, 208, 29, 5, C.pressed, C.rim);
      if (aim > 0) {
        g.globalAlpha = aim;
        g.strokeStyle = C.ink;
        g.lineWidth = 2;
        g.beginPath();
        g.roundRect(7, y + 1, 206, 27, 5);
        g.stroke();
        g.globalAlpha = 1;
      }
    }
    text(g, guns[row.gun].name, 28, y + 19.5, { size: 14, weight: on ? 560 : 500, colour: on ? C.ink : C.ink2 });
    box(g, 156, y + 5.5, 52, 18, 3, C.screen);
    wave(g, on ? bars : guns[row.gun].bars, 160, y + 14.5, 45, 15);
    if (on) g.restore();
  }
}

export function head(g, { playing }) {
  text(g, 'Carbine Rifle', 8, 41, { size: 29, weight: 640, wide: true, spacing: -0.012 });
  button(g, playing ? 'Stop' : 'Play', 408, 13, 88, 38, { size: 15, fill: playing ? C.pressed : C.raised, glyph: playing ? 'square' : 'play' });
  button(g, 'In game', 504, 17, 78, 30);
  button(g, 'Original', 590, 17, 78, 30);
}

/** What lies over the big waveform: ruler, trim handles, playhead. Times are shares of the width. */
export function trim(g, { seconds, end, head: at, shown }) {
  const { w, h } = AT.trim;
  g.globalAlpha = shown;
  g.fillStyle = C.screenLine;
  g.fillRect(0, h - 19, w, 1);
  for (let ms = 100; ms < seconds * 1000 - 20; ms += 100) {
    const x = (ms / 1000 / seconds) * w;
    g.fillStyle = C.screenLine;
    g.fillRect(x, h - 19, 1, 19);
    if (Math.abs(x - end * w) > 46) text(g, `${ms} ms`, x + 5, h - 5.5, { size: 11, colour: C.ink3 });
  }
  g.fillStyle = C.ink;
  const right = end * w;
  g.fillRect(0, 0, 2, h);
  g.fillRect(right - 2, 0, 2, h);
  g.beginPath();
  g.roundRect(0, h - 20, 10, 20, [0, 4, 4, 0]);
  g.roundRect(right - 10, h - 20, 10, 20, [4, 0, 0, 4]);
  g.fill();
  g.globalAlpha = 1;
  if (at != null) {
    g.fillStyle = '#fff';
    g.fillRect(at * w - 0.75, 0, 1.5, h - 19);
  }
}

export function result(g, { name, next, turn, bars, seconds, head: at, end }) {
  g.save();
  g.beginPath();
  g.rect(0, 2, 90, 22);
  g.clip();
  const cut = (words) => short(g, words, 84, { size: 13.5 });
  if (turn < 1) text(g, cut(name), 0, 18 - 20 * turn, { size: 13.5, colour: C.ink2 });
  if (turn > 0) text(g, cut(next), 0, 38 - 20 * turn, { size: 13.5, colour: C.ink2 });
  g.restore();
  box(g, 92, 1, 390, 24, 5, C.screen);
  wave(g, bars, 98, 13, 378, 20, { lit: end });
  if (at != null) {
    g.fillStyle = '#fff';
    g.fillRect(98 + 378 * at, 1, 1.5, 24);
  }
  number(g, seconds, 541, 18, { size: 13.5, colour: C.ink2, align: 'right' });
  button(g, 'Add layer', 556, 0, 104, 26, { size: 13, glyph: 'layers' });
}

const SWEEP = 270;
const angle = (share) => ((-SWEEP / 2 + share * SWEEP - 90) * Math.PI) / 180;
/** The knobs, with the place of each in its panel. `value` runs from 0 to 1, `rest` is where it starts. */
export const KNOBS = [
  ['Level', [['Volume', 48, 0.57], ['Punch', 118, 0.5], ['Drive', 188, 0]]],
  ['Tone', [['Low cut', 276, 0], ['Bass', 346, 0.5], ['Middle', 416, 0.5], ['Treble', 486, 0.5]]],
  ['Shape', [['Pitch', 574, 0.5], ['Room', 634 - 4, 0]]],
];
const RESTING = { Volume: '0 dB', Punch: '0%', Drive: '0%', 'Low cut': 'Off', Bass: '0 dB', Middle: '0 dB', Treble: '0 dB', Pitch: '0', Room: '0%' };
export const DIAL = 72;

export function knobs(g, { values, held }) {
  part(g, 0, 0, 660, 152, 10, C.deck);
  for (const [legend, list] of KNOBS) {
    text(g, legend, list[0][1] - 24, 27, { size: 13, weight: 560, colour: C.ink3 });
    for (const [name, x, rest] of list) {
      const set = values[name];
      const at = set?.at ?? rest;
      const moved = Math.abs(at - rest) > 0.004;
      const near = held === name;
      g.lineCap = 'round';
      const arc = (from, to, colour) => {
        g.strokeStyle = colour;
        g.lineWidth = 3.4;
        g.beginPath();
        g.arc(x, DIAL, 22.5, angle(Math.min(from, to)), angle(Math.max(from, to)));
        g.stroke();
      };
      arc(0, 1, C.line2);
      if (moved) arc(rest, at, C.ink);
      g.beginPath();
      g.arc(x, DIAL, near ? 16.2 : 16.8, 0, 7);
      Object.assign(g, { fillStyle: near ? C.hover : C.raised, strokeStyle: near ? C.ink3 : C.rim, lineWidth: 1.2 });
      g.fill();
      g.stroke();
      const a = angle(at);
      Object.assign(g, { strokeStyle: moved ? C.ink : C.ink2, lineWidth: 2.9 });
      g.beginPath();
      g.moveTo(x + 8 * Math.cos(a), DIAL + 8 * Math.sin(a));
      g.lineTo(x + 15 * Math.cos(a), DIAL + 15 * Math.sin(a));
      g.stroke();
      text(g, name, x, 115, { size: 13.5, weight: 540, colour: moved ? C.ink : C.ink2, align: 'center' });
      number(g, set?.shown ?? RESTING[name], x, 134, { size: 13.5, weight: moved ? 580 : 500, colour: moved ? C.ink : C.ink3, align: 'center' });
    }
  }
}

const FROM = [['Popular', 10, 88], ['Built-in', 98, 78], ['Mine', 176, 58], ['Game', 234, 58]];
export const SEARCH = { x: 232, y: 69 };
export const ROW = 50;
export const HEADING = 30;
export const LIST = 92;
/** One sound of the library. */
function sound(g, s, y, { grown = 1, back } = {}) {
  if (back) box(g, 6, y, 300, ROW - 2, 7, back);
  box(g, 12, y + 7, 68, 34, 5, C.screen);
  wave(g, s.bars, 17, y + 24, 60, 29, { grown });
  text(g, short(g, s.name, 208, { size: 14.5, weight: 560 }), 92, y + 21, { size: 14.5, weight: 560 });
  text(g, s.length, 92, y + 38, { size: 12.5, colour: C.ink3 });
}
/** How far down each line of the list starts. */
export function tops(lines) {
  let y = LIST;
  return lines.map((line) => {
    const at = y;
    y += line.heading ? HEADING : ROW;
    return at;
  });
}
/** `before` is the list until something is typed, and `after` what fits the search. `gone` and `came(i)` say how far that is. */
export function library(g, { before, after, gone, came, typed, focus, caret, count, pointed, taken }) {
  part(g, 0, 0, 312, 440, 10, C.deck);
  box(g, 10, 10, 292, 34, 7, C.chassis);
  part(g, FROM[0][1] + 2, 12, FROM[0][2] - 4, 30, 5, C.raised);
  FROM.forEach(([name, x, w], i) => text(g, name, x + w / 2, 32, { size: 14, weight: 540, align: 'center', colour: i ? C.ink2 : C.ink }));
  box(g, 10, 52, 292, 32, 7, C.chassis, C.rim);
  if (focus > 0) {
    g.globalAlpha = focus;
    box(g, 9, 51, 294, 34, 8, null, C.ink);
    g.globalAlpha = 1;
  }
  icon(g, 'search', 19, 60.5, 15, focus > 0.5 ? C.ink2 : C.ink3);
  const w = text(g, typed || `Search ${count} sounds`, 42, 73, { size: 13.5, colour: typed ? C.ink : C.ink3 });
  if (caret) {
    g.fillStyle = C.ink;
    g.fillRect(42 + (typed ? w + 1 : -1), 60, 1.4, 16);
  }
  g.save();
  g.beginPath();
  g.rect(0, LIST - 4, 312, 440 - LIST - 4);
  g.clip();
  const heading = (line, y) => text(g, line.heading, 14, y + 19, { size: 12.5, colour: C.ink3 });
  if (gone < 1) {
    const at = tops(before);
    before.forEach((line, i) => {
      g.globalAlpha = 1 - gone;
      line.heading ? heading(line, at[i]) : sound(g, line, at[i]);
    });
  }
  const at = tops(after);
  after.forEach((line, i) => {
    const k = came(i);
    if (k <= 0) return;
    g.globalAlpha = clamp(k * 1.6) * (taken?.row === i ? 1 - 0.72 * taken.k : 1);
    const y = at[i] + (1 - k) * 26;
    // The bars of a row rise from left to right as it arrives.
    line.heading ? heading(line, y) : sound(g, line, y, { grown: (x) => clamp(k * 2.2 - x * 1.1), back: pointed?.row === i ? `rgb(54 55 60 / ${pointed.k})` : null });
  });
  g.restore();
}
/** The row while it is carried. */
export function carried(g, s) {
  part(g, 0, 0, 302, 50, 9, C.hover);
  g.translate(-6, 1);
  sound(g, s, 0);
}

export const INSTALL = { x: 1096, y: 8, w: 132, h: 40 };
export function bottom(g, { levels, good, installing, press, busy, finished }) {
  text(g, 'City Limits', 16, 33, { size: 15, weight: 640 });
  icon(g, 'down', 98, 21, 14, C.ink2);
  text(g, '8 changes', 134, 33, { size: 14, colour: C.ink2 });
  text(g, 'Fits in the game', 226, 26, { size: 12.5, colour: C.ink2 });
  box(g, 226, 33, 112, 4, 2, C.deck);
  box(g, 226, 33, 71, 4, 2, C.ink);
  box(g, 366, 14, 96, 29, 5, C.screen);
  levels.forEach((v, b) => {
    for (let i = 0; i < 20; i++) {
      g.fillStyle = i < Math.round(v * 20) ? BANDS[b] : C.screenLine;
      g.fillRect(371.5 + i * 4.3, 19.5 + b * 6.5, 2.9, 5);
    }
  });

  // The line about the game rolls over to the new one.
  const said = ["The game has GTA's own sounds", 'This pack is in the game'];
  const right = INSTALL.x - 16 - 138 - 16;
  g.save();
  g.beginPath();
  g.rect(right - 260, 14, 260, 28);
  g.clip();
  said.forEach((words, i) => {
    const y = 33 + (i - good) * 24;
    text(g, words, -999, -999, { size: 14, weight: i ? 560 : 500 });
    const w = g.measureText(words).width;
    g.globalAlpha = clamp(1 - Math.abs(i - good) * 1.4);
    text(g, words, right - w, y, { size: 14, weight: i ? 560 : 500, colour: i ? C.ink : C.ink2 });
    g.beginPath();
    g.arc(right - w - 14 - i * 6, y - 5, i ? 4.6 : 4, 0, 7);
    g.fillStyle = i ? C.good : C.ink3;
    g.fill();
  });
  g.restore();
  g.globalAlpha = 1;
  button(g, 'Restore original', INSTALL.x - 16 - 138, 13, 138, 30, { colour: finished > 0.5 ? C.ink : C.ink3, fill: finished > 0.5 ? C.raised : C.deck });

  const { x, y, w, h } = INSTALL;
  g.save();
  g.translate(x + w / 2, y + h / 2);
  g.scale(1 - 0.045 * press, 1 - 0.045 * press);
  g.translate(-x - w / 2, -y - h / 2);
  box(g, x, y, w, h, 7, C.ink);
  if (busy > 0) {
    // While it works, the light part is how far it is.
    g.save();
    g.beginPath();
    g.roundRect(x, y, w, h, 7);
    g.clip();
    g.globalAlpha = busy;
    g.fillStyle = C.pressed;
    g.fillRect(x, y, w, h);
    g.globalAlpha = 1;
    g.fillStyle = C.ink;
    g.fillRect(x, y, w * installing, h);
    g.restore();
  }
  const label = (words, colour) => text(g, words, x + w / 2, y + h / 2 + 5.5, { size: 15.5, weight: 620, colour, align: 'center' });
  const words = [['Install', 1 - clamp(busy * 2)], [`${Math.round(installing * 100)}%`, clamp(busy * 2 - 1)], ['Install again', clamp(finished * 2 - 1)]];
  for (const [w1, shown] of words) {
    if (shown <= 0 || (w1 !== 'Install again' && finished > 0)) continue;
    g.globalAlpha = shown;
    if (w1.endsWith('%')) {
      // Dark on the light part, light on the dark part.
      for (const [from, to, colour] of [[0, installing, C.keyInk], [installing, 1, C.ink]]) {
        g.save();
        g.beginPath();
        g.rect(x + w * from, y, w * (to - from), h);
        g.clip();
        number(g, w1, x + w / 2, y + h / 2 + 5.5, { size: 15.5, weight: 620, colour, align: 'center' });
        g.restore();
      }
    } else label(w1, C.keyInk);
  }
  g.restore();
  g.globalAlpha = 1;
}

/** What the player sees over the range. */
export function ammo(g, { left, size, kick }) {
  number(g, String(left), 0, 40, { size: 50, weight: 680, wide: 'very', spacing: -0.03 });
  for (let i = 0; i < size; i++) {
    const spent = i >= left;
    g.globalAlpha = spent ? 0.2 : 1;
    box(g, 88 + i * 6, (spent ? 21 + 3 * (i === left ? 1 - kick : 1) : 21), 3.4, 19, [2, 2, 0, 0], C.ink);
  }
  g.globalAlpha = 1;
}

/** The small sign at the top. The mark in it is drawn by the film, since it leaves in the end. */
export function sign(g, { w, h, words, next, turn }) {
  box(g, 0.5, 0.5, w - 1, h - 1, h / 2, '#27282b');
  box(g, 0.5, 0.5, w - 1, h - 1, h / 2, null, 'rgb(255 255 255 / 0.1)');
  g.save();
  g.beginPath();
  g.rect(0, 6, w - 12, h - 12);
  g.clip();
  const y = h / 2 + 7.4;
  const style = { size: 21, weight: 600, wide: true };
  if (turn < 1) {
    g.globalAlpha = clamp(1 - turn * 1.6);
    text(g, words, 54, y - turn * 26, style);
  }
  if (turn > 0) {
    g.globalAlpha = clamp(turn * 1.6 - 0.6);
    text(g, next, 54, y + (1 - turn) * 26, style);
  }
  g.restore();
}

export function cursor(g) {
  const p = new Path2D('M4 2.5v20.2l5.3-5 3.4 7.9 3.7-1.6-3.4-7.7h7.2z');
  Object.assign(g, { lineJoin: 'round', strokeStyle: '#0c0d0e', lineWidth: 3.2, fillStyle: '#ffffff' });
  g.stroke(p);
  g.fill(p);
}
