// Writes the animated WebP. ffmpeg can do that too, but this only stores the part of each picture that has
// changed. What moves is stored a little rougher, and once more in full as soon as it stands still.
//
// Nothing in here is see-through. That would save room, but browsers lose a bit of brightness every time they lay
// one picture over another, and after a second or two the dark parts of the film turn into black squares.

import { spawn } from 'node:child_process';
import { availableParallelism } from 'node:os';

/** Pictures are compared in squares of this size, the same ones that WebP stores. */
const BLOCK = 16;

const encode = (pixels, w, h, quality) => new Promise((done, fail) => {
  const p = spawn('ffmpeg', ['-loglevel', 'error', '-f', 'rawvideo', '-pix_fmt', 'bgr0', '-s', `${w}x${h}`, '-i', '-', '-c:v', 'libwebp', '-quality', String(quality), '-compression_level', '6', '-preset', 'drawing', '-f', 'image2pipe', '-'], { stdio: ['pipe', 'pipe', 'inherit'] });
  const parts = [];
  p.stdout.on('data', (d) => parts.push(d));
  p.on('close', (code) => (code ? fail(new Error('ffmpeg could not write a WebP picture')) : done(insides(Buffer.concat(parts)))));
  p.stdin.end(pixels);
});

/** A picture inside of an animation goes without the head it has as a file. */
function insides(file) {
  const keep = [];
  for (let at = 12; at + 8 <= file.length;) {
    const next = at + 8 + file.readUInt32LE(at + 4) + (file.readUInt32LE(at + 4) & 1);
    if (['ALPH', 'VP8 ', 'VP8L'].includes(file.toString('latin1', at, at + 4))) keep.push(file.subarray(at, next));
    at = next;
  }
  return Buffer.concat(keep);
}

/** `pictures` gives one BGRA picture after the other. The qualities are from 0 to 100. Returns the file. */
export async function animate(pictures, [width, height], fps, { moving, resting }) {
  const shown = new Uint8Array(width * height * 4);
  const [across, down] = [Math.ceil(width / BLOCK), Math.ceil(height / BLOCK)];
  /** The squares that so far are only there roughly, and for how many pictures each has stood still. */
  const rough = new Uint8Array(across * down);
  const still = new Uint8Array(across * down);
  const frames = [];
  const busy = new Set();
  const time = (i) => Math.round((i * 1000) / fps);
  let n = 0;
  for await (const now of pictures) {
    const changed = new Uint8Array(across * down);
    let moved = 0;
    let rested = 0;
    for (let by = 0; by < down; by++) for (let bx = 0; bx < across; bx++) {
      const i = by * across + bx;
      changed[i] = +(!n || differs(now, shown, width, bx * BLOCK, by * BLOCK, Math.min(width, (bx + 1) * BLOCK), Math.min(height, (by + 1) * BLOCK)));
      still[i] = changed[i] ? 0 : Math.min(9, still[i] + 1);
      if (changed[i]) moved++;
      else if (still[i] > 1) rested += rough[i];
    }
    const full = n === 0 || moved < changed.length * 0.05 || rested > changed.length * 0.1;
    let [left, top, right, bottom] = [across, down, -1, -1];
    for (let by = 0; by < down; by++) for (let bx = 0; bx < across; bx++) {
      const i = by * across + bx;
      if (full && rough[i]) changed[i] = 1;
      if (!changed[i]) continue;
      [left, top, right, bottom] = [Math.min(left, bx), Math.min(top, by), Math.max(right, bx), Math.max(bottom, by)];
    }
    if (right < 0) frames.at(-1).until = time(n + 1);
    else {
      const [x, y] = [left * BLOCK, top * BLOCK];
      const [w, h] = [Math.min(width, (right + 1) * BLOCK) - x, Math.min(height, (bottom + 1) * BLOCK) - y];
      const pixels = Buffer.alloc(w * h * 4);
      for (let row = 0; row < h; row++) {
        const from = ((y + row) * width + x) * 4;
        const line = now.subarray(from, from + w * 4);
        pixels.set(line, row * w * 4);
        shown.set(line, from);
      }
      for (let by = top; by <= bottom; by++) rough.fill(+!full, by * across + left, by * across + right + 1);
      const frame = { x, y, w, h, from: time(n), until: time(n + 1) };
      frames.push(frame);
      const job = encode(pixels, w, h, full ? resting : moving).then((data) => {
        frame.data = data;
        busy.delete(job);
      });
      busy.add(job);
      if (busy.size >= availableParallelism()) await Promise.race(busy);
    }
    n++;
  }
  await Promise.all(busy);

  const chunk = (name, ...parts) => {
    const data = Buffer.concat(parts);
    const head = Buffer.alloc(8);
    head.write(name, 'latin1');
    head.writeUInt32LE(data.length, 4);
    return Buffer.concat([head, data, Buffer.alloc(data.length & 1)]);
  };
  const three = (...values) => Buffer.concat(values.map((v) => Buffer.from([v & 255, (v >> 8) & 255, v >> 16])));
  const body = Buffer.concat([
    Buffer.from('WEBP', 'latin1'),
    // It moves.
    chunk('VP8X', Buffer.from([0x02, 0, 0, 0]), three(width - 1, height - 1)),
    // The colour behind it, and 0 for looping forever.
    chunk('ANIM', Buffer.from([0x13, 0x11, 0x10, 255, 0, 0])),
    // 2 replaces what was there.
    ...frames.map((f) => chunk('ANMF', three(f.x / 2, f.y / 2, f.w - 1, f.h - 1, f.until - f.from), Buffer.from([2]), f.data)),
  ]);
  const head = Buffer.alloc(8);
  head.write('RIFF', 'latin1');
  head.writeUInt32LE(body.length, 4);
  return { file: Buffer.concat([head, body]), frames };
}

function differs(a, b, width, x0, y0, x1, y1) {
  for (let y = y0; y < y1; y++) for (let at = (y * width + x0) * 4, end = (y * width + x1) * 4; at < end; at++) {
    // Less than this is only noise.
    if (Math.abs(a[at] - b[at]) > 2) return true;
  }
  return false;
}
