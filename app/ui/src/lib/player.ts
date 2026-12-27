// Plays WAVs from the backend. One sound at a time for auditioning, many at
// once for the range. Everything goes through one volume and one analyser,
// which the meters and scopes read.

import { cache } from './caches';

type Sound = { buffer: AudioBuffer; used: number };

let ctx: AudioContext | null = null;
let out: GainNode;
/** Where many sounds at once come together. */
let crowd: DynamicsCompressorNode;
let volume = 0.8;
export let analyser: AnalyserNode;

function context(): AudioContext {
  if (!ctx) {
    ctx = new AudioContext({ latencyHint: 'interactive' });
    out = ctx.createGain();
    out.gain.value = volume;
    analyser = ctx.createAnalyser();
    analyser.fftSize = 2048;
    analyser.smoothingTimeConstant = 0;
    out.connect(analyser).connect(ctx.destination);
    // A dozen shots over each other are more than full scale. This turns down only what is over it.
    crowd = ctx.createDynamicsCompressor();
    Object.entries({ threshold: -2, knee: 0, ratio: 20, attack: 0.001, release: 0.09 }).forEach(([k, v]) => (crowd[k as 'ratio'].value = v));
    const back = ctx.createGain();
    // It makes everything louder by itself, which is taken back here.
    back.gain.value = 10 ** (-(2 * 0.95 * 0.6) / 20);
    crowd.connect(back).connect(out);
  }
  if (ctx.state === 'suspended') void ctx.resume();
  return ctx;
}

/** Opens the sound device ahead of time. The page stands still for up to half a second meanwhile, so this is for when nobody sees it. */
export function wake() {
  try {
    void context().suspend();
  } catch {
    // Without a device, the first sound says what is wrong.
  }
}

export function setVolume(v: number) {
  volume = v;
  if (ctx) out.gain.setTargetAtTime(v, ctx.currentTime, 0.01);
}

// ---- Loading ----

const loaded = cache<Sound>();
const loading = cache<Promise<AudioBuffer>>();
const MOST = 160;

/** Decodes once per key. Give the same key only for the very same sound. */
export function load(key: string, get: () => Promise<ArrayBuffer>): Promise<AudioBuffer> {
  const have = loaded.get(key);
  if (have) {
    have.used = performance.now();
    return Promise.resolve(have.buffer);
  }
  let wait = loading.get(key);
  if (!wait) {
    wait = get()
      .then((wav) => context().decodeAudioData(wav))
      .then((buffer) => {
        // It may have changed while it was loading. Then it is not worth keeping.
        if (loading.get(key) !== wait) return buffer;
        loaded.set(key, { buffer, used: performance.now() });
        if (loaded.size > MOST) {
          const [oldest] = [...loaded].sort((a, b) => a[1].used - b[1].used)[0];
          loaded.delete(oldest);
        }
        return buffer;
      })
      .finally(() => loading.get(key) === wait && loading.delete(key));
    loading.set(key, wait);
  }
  return wait;
}

// ---- One at a time ----

export interface Playing {
  /** What was asked to play, so its own button can show it. */
  id: string;
  started: number;
  seconds: number;
}
let now: (Playing & { node: AudioBufferSourceNode }) | null = null;
let turn = 0;
const watchers = new Set<() => void>();
export const watch = (f: () => void) => {
  watchers.add(f);
  return () => void watchers.delete(f);
};
const tell = () => watchers.forEach((f) => f());
export const playing = (): Playing | null => now;
export const playingId = () => now?.id ?? null;
/** Changes when something else is played, or all is stopped. */
export const turnNow = () => turn;
/** How far the current sound is, 0 to 1. */
export const progress = () => (now && ctx ? Math.min((ctx.currentTime - now.started) / now.seconds, 1) : 0);

export async function play(id: string, get: () => Promise<ArrayBuffer>, key = id): Promise<void> {
  const mine = ++turn;
  const buffer = await load(key, get);
  // A later click wins, even if this one took longer to load.
  if (mine !== turn) return;
  stop();
  turn = mine;
  const c = context();
  const node = c.createBufferSource();
  node.buffer = buffer;
  node.connect(out);
  node.onended = () => {
    if (now?.node === node) {
      now = null;
      tell();
    }
  };
  node.start();
  now = { id, node, started: c.currentTime, seconds: buffer.duration };
  tell();
}

export function stop() {
  turn++;
  const last = now;
  now = null;
  if (last) {
    last.node.onended = null;
    try {
      last.node.stop();
    } catch {
      // It had already ended.
    }
    tell();
  }
}

// ---- Many at once ----

/** Starts a loaded sound at a time on the audio clock. Gives a way to stop it. */
export function fire(buffer: AudioBuffer, at = 0, gain = 1): () => void {
  const c = context();
  const node = c.createBufferSource();
  node.buffer = buffer;
  const level = c.createGain();
  level.gain.value = gain;
  node.connect(level).connect(crowd);
  node.start(Math.max(at, c.currentTime));
  // The meter sleeps in silence, so it is told when there is something to show.
  setTimeout(tell, Math.max(0, at - c.currentTime) * 1000);
  return () => {
    // A quick fade, because cutting a wave short clicks.
    level.gain.setTargetAtTime(0, c.currentTime, 0.008);
    node.stop(c.currentTime + 0.05);
  };
}
export const audioTime = () => context().currentTime;
