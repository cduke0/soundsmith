// Turns the page into the film: demo.mp4, demo.webp, poster.png and social.png. See README.md.

import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { LENGTH, NAME } from './cues.js';
import { save, soundtrack } from './sound.mjs';
import { animate } from './webp.mjs';

const here = import.meta.dirname;
const { values: args } = parseArgs({
  options: {
    chrome: { type: 'string', default: 'C:/Program Files/Google/Chrome/Application/chrome.exe' },
    app: { type: 'string', default: join(here, `../../../target/release/${NAME.toLowerCase()}.exe`) },
    work: { type: 'string', default: join(tmpdir(), `${NAME.toLowerCase()}-film`) },
    /** Only these moments, in seconds, as PNG files: `--at 1.5,3`. */
    at: { type: 'string' },
    /** Only an overview: `--sheet 0,15,0.25`, from, to and step. */
    sheet: { type: 'string' },
    /** Pictures that are laid over each other for one frame. */
    fine: { type: 'string', default: '32' },
    /** Where the finished files go. */
    out: { type: 'string', default: join(here, '..') },
    /** Uses the last pictures again and only writes demo.mp4 and demo.webp. */
    encode: { type: 'boolean', default: false },
    /** Only shows the page, so that it can be watched in a browser. It has no sound there. */
    play: { type: 'boolean', default: false },
  },
});
const { work, out } = args;
const fine = +args.fine;
const SIZE = [1280, 640];
/** The moment that stands for the whole film. */
const POSTER = 8.94;
/** The WebP is a little smaller, because a README has to load it before anything moves. */
const SMALL = [1088, 544];
const QUALITY = { moving: 16, resting: 76 };
mkdirSync(work, { recursive: true });

// ---- The page, and where its pictures go ----

const TYPES = { html: 'text/html', js: 'text/javascript', json: 'application/json', woff2: 'font/woff2' };
const FONT = join(here, '../../../app/ui/node_modules/@fontsource-variable/archivo/files/archivo-latin-wdth-normal.woff2');
let take = () => {};
const server = createServer(async (request, answer) => {
  const name = new URL(request.url, 'http://x').pathname.slice(1);
  if (request.method === 'POST') {
    const parts = [];
    for await (const p of request) parts.push(p);
    await take(Buffer.concat(parts), name);
    return answer.end();
  }
  try {
    answer.setHeader('content-type', TYPES[name.split('.').pop()] ?? 'application/octet-stream');
    answer.end(readFileSync(name === 'archivo.woff2' ? FONT : join(here, name)));
  } catch {
    answer.writeHead(404).end();
  }
});

async function browser() {
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  const profile = join(work, 'chrome');
  const chrome = spawn(args.chrome, [
    '--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--disable-sync', '--disable-component-update', '--disable-background-networking',
    '--ignore-gpu-blocklist', `--use-angle=${process.env.ANGLE ?? 'gl'}`, '--force-device-scale-factor=1', '--force-color-profile=srgb', `--window-size=${SIZE}`, 'about:blank',
  ], { stdio: ['ignore', 'ignore', 'pipe'] });
  process.on('exit', () => chrome.kill());
  let said = '';
  const url = await new Promise((done, fail) => {
    chrome.stderr.on('data', (d) => {
      said += d;
      const found = said.match(/ws:\/\/\S+/);
      if (found) done(found[0]);
    });
    chrome.on('exit', () => fail(new Error(`Chrome did not start.\n${said}`)));
  });
  const { host } = new URL(url);
  const pages = await (await fetch(`http://${host}/json`)).json();
  const socket = new WebSocket(pages.find((p) => p.type === 'page').webSocketDebuggerUrl);
  await once(socket, 'open');
  const waiting = new Map();
  let n = 0;
  socket.onmessage = ({ data }) => {
    const { id, result, error, method, params } = JSON.parse(data);
    if (method === 'Runtime.exceptionThrown') console.error(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
    if (!id) return;
    const { done, fail } = waiting.get(id);
    waiting.delete(id);
    if (error) fail(new Error(error.message));
    else done(result);
  };
  const send = (method, params = {}) => new Promise((done, fail) => {
    waiting.set(++n, { done, fail });
    socket.send(JSON.stringify({ id: n, method, params }));
  });
  const run = async (expression) => {
    const { result, exceptionDetails: e } = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (e) throw new Error(e.exception?.description ?? e.text);
    return result.value;
  };
  await send('Runtime.enable');
  await send('Page.enable');
  await send('Page.navigate', { url: `http://127.0.0.1:${server.address().port}/film.html?still` });
  for (;;) {
    const state = await run('window.failed ?? (window.ready ? "ready" : "")').catch(() => '');
    if (state === 'ready') break;
    if (state) throw new Error(state);
    await new Promise((r) => setTimeout(r, 100));
  }
  return {
    run,
    async close() {
      const gone = once(chrome, 'exit');
      await send('Browser.close').catch(() => {});
      socket.close();
      await gone;
      server.close();
      server.closeAllConnections();
      rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    },
  };
}

// ---- ffmpeg ----

function ffmpeg(list, input = 'ignore') {
  const p = spawn('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-y', ...list], { stdio: [input, 'inherit', 'inherit'], env: { ...process.env, TMP: work, TEMP: work } });
  p.done = new Promise((done, fail) => p.on('exit', (code) => (code ? fail(new Error(`ffmpeg stopped with ${code}: ${list.join(' ')}`)) : done())));
  return p;
}
const RAW = ['-f', 'rawvideo', '-pix_fmt', 'rgba', '-s', SIZE.join('x')];
/** Draws the moments one after the other and hands them to ffmpeg. */
async function film(page, moments, output) {
  const p = ffmpeg([...RAW, '-r', '60', '-i', '-', ...output], 'pipe');
  let n = 0;
  const start = Date.now();
  take = async (bytes) => {
    if (!p.stdin.write(bytes)) await once(p.stdin, 'drain');
    if (++n % 120 === 0) console.log(`${n} of ${moments.length}, ${((Date.now() - start) / n).toFixed(0)} ms each`);
  };
  try {
    await page.run(`(async () => { for (const t of ${JSON.stringify(moments)}) { t === 'card' ? card() : seek(t, ${fine}); await fetch('/frame', { method: 'POST', body: read() }); } })()`);
  } catch (e) {
    p.kill();
    p.done.catch(() => {});
    console.error(e.message);
    throw e;
  }
  p.stdin.end();
  await p.done;
}

// ---- What to make ----

const range = (from, to, step) => Array.from({ length: Math.round((to - from) / step) }, (_, i) => +(from + i * step).toFixed(5));
const master = join(work, 'master.mkv');

if (args.play) {
  server.listen(5180, '127.0.0.1', () => console.log('http://127.0.0.1:5180/film.html'));
  await once(server, 'close');
}

if (args.at || args.sheet) {
  const page = await browser();
  try {
    if (args.at) await film(page, args.at.split(',').map((t) => (t === 'card' ? t : +t)), [join(work, 'at-%02d.png')]);
    else {
      const [from, to, step, across = 5] = args.sheet.split(',').map(Number);
      const moments = range(from, to, step);
      await film(page, moments, ['-vf', `scale=640:-1,tile=${across}x${Math.ceil(moments.length / across)}:padding=6:color=0x505050`, '-frames:v', '1', '-update', '1', join(work, 'sheet.png')]);
    }
  } finally {
    await page.close();
  }
  process.exit();
}

mkdirSync(out, { recursive: true });
const BT709 = ['-color_primaries', 'bt709', '-color_trc', 'bt709', '-colorspace', 'bt709', '-color_range', 'tv'];
/** The encoder of Windows. The one in ffmpeg makes the attack of a shot up to 6 dB louder than it was. */
const SOUND = ['-c:a', 'aac_mf', '-b:a', '160k'];
const TO_VIDEO = 'scale=out_color_matrix=bt709:out_range=tv:flags=lanczos+accurate_rnd+full_chroma_int,format=yuv420p';

if (!args.encode) {
  save(join(work, 'sound.wav'), soundtrack(args.app, work));
  const page = await browser();
  try {
    await film(page, range(0, LENGTH, 1 / 60), ['-c:v', 'libx264rgb', '-qp', '0', '-preset', 'ultrafast', master]);
    await film(page, ['card'], ['-frames:v', '1', '-update', '1', join(out, 'social.png')]);
    await film(page, [POSTER], ['-frames:v', '1', '-update', '1', join(out, 'poster.png')]);
  } finally {
    await page.close();
  }
}
await ffmpeg(['-i', master, '-i', join(work, 'sound.wav'), '-vf', TO_VIDEO, '-c:v', 'libx264', '-preset', 'veryslow', '-crf', '20', '-aq-mode', '3', ...BT709, ...SOUND, '-t', String(LENGTH), '-movflags', '+faststart', join(out, 'demo.mp4')]).done;

async function* pictures() {
  const p = spawn('ffmpeg', ['-loglevel', 'error', '-i', master, '-vf', `fps=30,scale=${SMALL.join(':')}:flags=lanczos`, '-f', 'rawvideo', '-pix_fmt', 'bgra', '-'], { stdio: ['ignore', 'pipe', 'inherit'] });
  const size = SMALL[0] * SMALL[1] * 4;
  let have = [];
  let bytes = 0;
  for await (const d of p.stdout) {
    have.push(d);
    bytes += d.length;
    if (bytes < size) continue;
    let all = Buffer.concat(have);
    for (; all.length >= size; all = all.subarray(size)) yield all.subarray(0, size);
    have = [Buffer.from(all)];
    bytes = all.length;
  }
}
const { file, frames } = await animate(pictures(), SMALL, 30, QUALITY);
writeFileSync(join(out, 'demo.webp'), file);
const seconds = Array(Math.ceil(LENGTH)).fill(0);
for (const f of frames) seconds[Math.floor(f.from / 1000)] += f.data.length;
console.log(`demo.webp, KB in each second: ${seconds.map((v) => Math.round(v / 1024)).join(' ')}`);
for (const name of ['demo.mp4', 'demo.webp', ...(args.encode ? [] : ['social.png', 'poster.png'])]) console.log(name, `${(statSync(join(out, name)).size / 1e6).toFixed(2)} MB`);
