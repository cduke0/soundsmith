// Runs the range: when the gun fires, what moves, and which lights are on.

import { CUES } from './cues.js';
import { HEAD, HEIGHT, WHOLE } from './gl.js';
import { DOWN, SHOW, TUNNEL, UP } from './range.glsl.js';
import { chance, clamp, decay, glide, lerp, out, over, push, spring } from './motion.js';
import { AT } from './ui.js';

const FOCAL = 780;
const WALL = 2.42;
const EYE = 1.62;
const MIDDLE = 1.5;
const PITCH = 0.2;
const BARS = 220;
const STATIONS = 14;
const APART = 2.6;
/** How fast the sound runs along the walls. Slower than in life, so that it can be seen. */
const SPEED = 36;
const COLOURS = [[1, 0.107, 0.04], [1, 0.527, 0.069], [0.238, 0.716, 0.887]];
const PLATE = [-0.42, 0, 9.4];
const MUZZLE = [0, 0.0055, 0.52];

const turn = (x, y, z) => {
  const [a, b, c, d, e, f] = [Math.cos(x), Math.sin(x), Math.cos(y), Math.sin(y), Math.cos(z), Math.sin(z)];
  // Columns of z after y after x.
  const X = [[1, 0, 0], [0, a, b], [0, -b, a]];
  const Y = [[c, 0, -d], [0, 1, 0], [d, 0, c]];
  const Z = [[e, f, 0], [-f, e, 0], [0, 0, 1]];
  const mul = (p, q) => q.map((col) => [0, 1, 2].map((r) => p[0][r] * col[0] + p[1][r] * col[1] + p[2][r] * col[2]));
  return mul(mul(Y, X), Z);
};
const apply = (m, v) => [0, 1, 2].map((r) => m[0][r] * v[0] + m[1][r] * v[1] + m[2][r] * v[2]);
const add = (a, b) => a.map((v, i) => v + b[i]);

export function corridor(m, { levels, tall }) {
  const { gl } = m;
  const height = HEIGHT;
  const width = Math.round((HEIGHT * AT.range.w) / AT.range.h / 2) * 2;
  const make = (text) => m.program(WHOLE, HEAD + text);
  let p;
  let sum, final, chain, bars;
  const heights = new Float32Array(BARS * 4);
  const lights = [];

  /** Everything that a shot does to the gun, the eye and the target. */
  function state(t) {
    const shots = CUES.burst.filter((b) => b <= t);
    const s = { lamps: [], recoil: 0, rise: 0, side: 0, roll: 0, shake: [0, 0] };
    for (let i = 0; i < 9; i++) {
      const at = CUES.lamps[i > 5 ? 0 : i > 2 ? 1 : 2] + (i % 3) * 0.012;
      // A tube blinks before it stays on.
      const k = t - at;
      const on = k < 0 ? 0 : k < 0.03 ? 0.9 : k < 0.06 ? 0.15 : k < 0.085 ? 0.8 : k < 0.1 ? 0.4 : 1;
      s.lamps.push(on * lerp(1.5, 1, over(t, at + 0.1, 0.4)));
    }
    shots.forEach((at, i) => {
      const k = t - at;
      const some = chance(i + 3) - 0.5;
      s.recoil += 0.021 * Math.exp(-k * 15) * Math.min(k / 0.012, 1);
      s.rise += 0.023 * push(k + 0.004, 2.6, 13) + 0.0032 * over(k, 0, 0.1) * (1 - over(k, 0.2, 0.5));
      s.side += 0.012 * some * push(k, 3.2, 12);
      s.roll += 0.05 * some * push(k, 4, 13);
      s.shake[0] += 0.0055 * push(k, 6, 15);
      s.shake[1] += 0.0045 * some * push(k, 7, 14);
    });
    const last = shots.at(-1);
    s.flash = last == null ? 0 : Math.exp(-(t - last) / 0.017) * (t - last < 0.075 ? 1 : 0);
    s.shot = shots.length;
    s.last = last;
    return s;
  }

  function send(t, lens, shift, seed) {
    const { at: u } = p.tunnel;
    const s = state(t);
    const life = t - CUES.draw;
    const breath = [Math.sin(life * 1.7) * 0.0022, Math.sin(life * 2.3 + 1) * 0.0016];
    // The player steps forward a little while firing.
    const eye = [breath[1], EYE + breath[0] - 0.004 * over(t, CUES.draw, 0.6), 0.55 * glide(clamp((t - CUES.draw - 0.1) / 3.4))];
    const look = turn(0.002 - s.shake[0] * 1.2 - s.rise * 0.16, s.shake[1], s.shake[1] * 1.4);

    const up = spring(t - CUES.draw, 1.75, 0.66);
    const pull = Math.max(0, Math.min(over(t, CUES.charge - 0.06, 0.07), 1 - over(t, CUES.charge + 0.045, 0.05))) * 0.052;
    const jolt = push(t - CUES.charge - 0.07, 5, 14);
    const lower = over(t, CUES.burst.at(-1) + 0.32, 0.9, glide);
    const hold = turn(-0.02 - s.rise + 0.62 * (1 - up) + 0.03 * lower - 0.012 * jolt, -0.052 + s.side - 0.4 * (1 - up) + 0.02 * lower, 0.085 + s.roll + 0.35 * (1 - up) + 0.02 * jolt);
    const rest = [0.158 + s.side * 0.2 + breath[1] * 0.8, -0.138 - 0.36 * (1 - up) + s.rise * 0.18 - 0.014 * lower + breath[0] * 0.7 - 0.003 * jolt, 0.415 - s.recoil - 0.1 * (1 - up)];
    const gunTurn = turn(0, 0, 0).map((c, i) => apply(look, hold[i]));
    const gunAt = add(eye, apply(look, rest));
    const muzzle = add(gunAt, apply(gunTurn, MUZZLE));

    gl.uniform2f(u.shift, shift[0], shift[1]);
    gl.uniform2f(u.lens, lens[0], lens[1]);
    gl.uniform1f(u.seed, seed);
    gl.uniform1f(u.time, t);
    gl.uniform3fv(u.eye, eye);
    gl.uniformMatrix3fv(u.look, false, look.flat());
    // The one over the target is brighter than the others.
    gl.uniform1fv(u.lamps, s.lamps.map((v, i) => v * (i === 3 ? 1.25 : 0.72)));
    gl.uniform3fv(u.gunAt, up <= 0 ? [0, -9, 0] : gunAt);
    gl.uniformMatrix3fv(u.gunTurn, false, gunTurn.flat());
    gl.uniform1f(u.charge, pull);
    gl.uniform4fv(u.flash, [...muzzle, s.flash * (0.92 + 0.4 * chance(s.shot * 1.7))]);
    gl.uniform2f(u.star, chance(s.shot * 5.3) * 6.28, 0.85 + 0.5 * chance(s.shot * 2.9));

    // The target answers every hit, and the last one throws it over.
    let [lean, twist] = [0, 0];
    CUES.burst.forEach((at, i) => {
      const k = t - at - 0.02;
      if (k <= 0 || i === CUES.burst.length - 1) return;
      lean += 0.11 * push(k, 4.2, 7);
      twist += 0.16 * (chance(i * 7.7) - 0.5) * push(k, 3.4, 5.5);
    });
    const thrown = t - CUES.burst.at(-1) - 0.02;
    if (thrown > 0) lean += 1.5 * spring(thrown, 1.25, 0.36);
    gl.uniform4f(u.plateTurn, Math.sin(lean), Math.cos(lean), Math.sin(twist), Math.cos(twist));

    const hit = s.last == null ? -1 : t - s.last - 0.02;
    gl.uniform4f(u.sparks, PLATE[0] + 0.24 * (chance(s.shot * 3.1) - 0.5), 1.12 + 0.36 * (chance(s.shot * 4.7) - 0.5), PLATE[2] - 0.02, hit);
    const after = t - CUES.burst.at(-1);
    gl.uniform1f(u.smoke, s.last == null ? 0 : after < 0 ? 0.25 : 0.25 + 0.9 * over(after, 0.05, 0.3) * decay(after - 0.3, 0.9));
    const run = s.last == null ? 1 : (t - s.last) / 0.022;
    gl.uniform4f(u.streak, clamp(run - 0.45), clamp(run), run < 1.3 && s.last != null ? 1.4 : 0, 0);

    const cases = [];
    const turns = [];
    for (let i = 0; i < 6; i++) {
      const shot = CUES.burst.filter((b) => b <= t).at(-1 - i);
      const k = shot == null ? -1 : t - shot - 0.012;
      if (k < 0 || k > 0.9) {
        cases.push(0, 0, 0, 0);
        turns.push(1, 0, 0);
        continue;
      }
      const r = (n) => chance(shot * 13.7 + n) - 0.5;
      const from = add(gunAt, apply(gunTurn, [0.02, 0.012, 0.03]));
      cases.push(from[0] + (1.75 + 0.7 * r(1)) * k, from[1] + (1.5 + 0.5 * r(2)) * k - 4.9 * k * k, from[2] + (0.35 + 0.5 * r(3)) * k, 1);
      const spin = k * (26 + 12 * r(4)) + r(5) * 3;
      turns.push(Math.cos(spin) * 0.7, Math.sin(spin), Math.cos(spin) * 0.7);
    }
    gl.uniform4fv(u.cases, cases);
    gl.uniform3fv(u.caseTurn, turns.map((v, i) => v / Math.hypot(...turns.slice(i - (i % 3), i - (i % 3) + 3))));

  }

  /** The sound on the walls, and the light it gives. */
  function soundOnWalls(t, solid) {
    heights.fill(0);
    if (solid) for (let k = 0; k + 1 < lights.length; k++) {
      const [z, ...h] = lights[k];
      for (let i = Math.max(0, Math.ceil(z / PITCH - 0.5)); i < BARS && (i + 0.5) * PITCH < lights[k + 1][0]; i++) heights.set(h.map((v) => v * 1.12), i * 4);
    }
    // Each shot sends its own waveform down the walls.
    const { trim, step } = levels;
    for (const [shot, at] of CUES.burst.entries()) {
      if (t < at) break;
      for (let i = 0; i < BARS; i++) {
        const z = (i + 0.5) * PITCH;
        const late = t - at - (z - 0.4) / SPEED;
        const k = Math.floor(late / step) * 3;
        if (late < 0 || k + 2 >= trim.length) continue;
        // No two shots are the same, and each is a little louder than the last.
        const loud = Math.exp(-late * 6.5) * Math.min(1, 0.72 + z * 0.05) * (1 - 0.35 * clamp(z / 44)) * (0.86 + 0.014 * shot) * (0.84 + 0.3 * chance(i * 1.9 + shot * 17.3));
        for (let b = 0; b < 3; b++) heights[i * 4 + b] = Math.max(heights[i * 4 + b], tall(trim[k + b]) * loud * 1.16);
      }
    }
    gl.bindTexture(gl.TEXTURE_2D, bars);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, BARS, 1, gl.RGBA, gl.FLOAT, heights);

    const lumps = new Float32Array(STATIONS * 3);
    const shine = (z, h, gain) => {
      const k = Math.floor(z / APART);
      if (k < 0 || k >= STATIONS) return;
      // Only what can be seen of a colour gives light: the part that sticks out from behind the others.
      const order = [0, 1, 2].sort((a, b) => h[a] - h[b]);
      let below = 0;
      for (const b of order) {
        for (let c = 0; c < 3; c++) lumps[k * 3 + c] += COLOURS[b][c] * (h[b] - below) * gain;
        below = h[b];
      }
    };
    for (let i = 0; i < BARS; i++) shine((i + 0.5) * PITCH, heights.subarray(i * 4, i * 4 + 3), 0.105);
    if (!solid) for (const [z, ...h] of lights) shine(z, h, 0.13);
    return lumps;
  }

  return {
    FOCAL, WALL, EYE, MIDDLE,
    /** The eye of the range, for things that are drawn over it. */
    view: (shift = [0, 0]) => new Float32Array([(2 * FOCAL) / 1280, 0, 0, 0, 0, (2 * FOCAL) / HEIGHT, 0, 0, shift[0], shift[1], 0, 1, 0, 0, 0, 0]),
    /** The picture for `t`, as it looks while the shutter is open for `open` seconds. `glow` is other sound on the walls, which is drawn here too once it is `solid`. */
    expose(t, open, count, glow = [], solid = false) {
      if (!p) {
        p = { tunnel: make(TUNNEL), down: make(DOWN), up: make(UP), show: make(SHOW) };
        sum = m.target(width, height, gl.RGBA32F);
        final = m.target(width, height, gl.RGBA16F);
        chain = [1, 2, 3, 4, 5, 6].map((n) => m.target(width >> n, height >> n, gl.RGBA16F));
        bars = m.target(BARS, 1, gl.RGBA32F, gl.NEAREST).tex;
      }
      lights.length = 0;
      lights.push(...glow);
      const lumps = soundOnWalls(t, solid);
      m.into(sum);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE);
      gl.useProgram(p.tunnel.p);
      const { at: u } = p.tunnel;
      gl.uniform2f(u.size, width, height);
      for (const [k, v] of [['focal', FOCAL], ['wall', WALL], ['middle', MIDDLE], ['pitch', PITCH], ['apart', APART]]) gl.uniform1f(u[k], v);
      gl.uniform3fv(u.plateAt, PLATE);
      gl.uniform3fv(u.stations, lumps);
      m.bind(1, bars, u.bars);
      for (let i = 0; i < count; i++) {
        const r = 0.0013 * Math.sqrt((i * 0.7548776662 + 0.5) % 1);
        const a = ((i * 0.569840291 + 0.5) % 1) * 2 * Math.PI;
        const shift = [((i * 0.6180339887) % 1) - 0.5, ((i * 0.3819660113 * 1.7 + 0.3) % 1) - 0.5].map((v) => v * 1.25);
        send(t + ((i + 0.5) / count - 0.5) * open, [r * Math.cos(a), r * Math.sin(a)], shift, (i + 1) / count + (Math.round(t * 60) % 7) * 0.13);
        m.cover();
      }
      gl.disable(gl.BLEND);
      const pass = (program, from, to, gain) => {
        m.into(to);
        gl.useProgram(program.p);
        m.bind(0, from.tex, program.at.tex);
        gl.uniform1f(program.at.gain, gain);
        m.cover();
      };
      chain.forEach((to, i) => pass(p.down, i ? chain[i - 1] : sum, to, i ? 1 : 1 / count));
      gl.enable(gl.BLEND);
      for (let i = chain.length - 1; i > 0; i--) pass(p.up, chain[i], chain[i - 1], 0.85);
      gl.disable(gl.BLEND);
      m.into(final);
      gl.useProgram(p.show.p);
      m.bind(0, sum.tex, p.show.at.tex);
      m.bind(1, chain[0].tex, p.show.at.bloom);
      gl.uniform1f(p.show.at.count, count);
      m.cover();
      return final.tex;
    },
  };
}
