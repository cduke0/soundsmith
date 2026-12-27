// How loud the low, middle and high parts of a sound are, over time.

/** Seconds per step. */
export const STEP = 0.004;

const known = new WeakMap<AudioBuffer, Float32Array>();

/** A gentle filter that keeps what is below `hz`, run twice for a steeper edge. */
function below(from: Float32Array, hz: number, rate: number): Float32Array {
  const k = 1 - Math.exp((-2 * Math.PI * hz) / rate);
  const out = new Float32Array(from.length);
  let a = 0;
  let b = 0;
  for (let i = 0; i < from.length; i++) {
    a += k * (from[i] - a);
    b += k * (a - b);
    out[i] = b;
  }
  return out;
}

/** Three peaks per step: low, middle, high. */
export function bandsOf(buffer: AudioBuffer): Float32Array {
  const have = known.get(buffer);
  if (have) return have;
  const rate = buffer.sampleRate;
  const mono = new Float32Array(buffer.length);
  for (let c = 0; c < buffer.numberOfChannels; c++) {
    const data = buffer.getChannelData(c);
    for (let i = 0; i < data.length; i++) if (Math.abs(data[i]) > Math.abs(mono[i])) mono[i] = data[i];
  }
  const low = below(mono, 250, rate);
  const most = below(mono, 2500, rate);
  const size = STEP * rate;
  const steps = Math.ceil(mono.length / size);
  const out = new Float32Array(steps * 3);
  for (let i = 0; i < mono.length; i++) {
    const s = Math.floor(i / size) * 3;
    out[s] = Math.max(out[s], Math.abs(low[i]));
    out[s + 1] = Math.max(out[s + 1], Math.abs(most[i] - low[i]));
    out[s + 2] = Math.max(out[s + 2], Math.abs(mono[i] - most[i]));
  }
  known.set(buffer, out);
  return out;
}
