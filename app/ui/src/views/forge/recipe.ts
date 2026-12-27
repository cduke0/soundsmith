// Recipes: what a forged sound is made of, and how to move around from one.

import type { ForgeModel, Kind, Recipe, SoundId } from '../../lib/api';

const FORGE = 'forge:';
/** A seed is a gun and a shot of it: each run of eight seeds is one gun, fired eight times. */
export const TAKES = 8;

const round = (v: number) => Math.round(v * 100) / 100;

/** The same recipe always gives the same text, so a sound that was made before is found again. */
export function forgeId({ model, seed, values }: Recipe): SoundId {
  const sorted = Object.keys(values).sort().map((k) => [k, round(values[k])]);
  return FORGE + JSON.stringify({ model, seed, values: Object.fromEntries(sorted) });
}

export function recipeOf(id: SoundId): Recipe | null {
  if (!id.startsWith(FORGE)) return null;
  try {
    const { model, seed, values = {} } = JSON.parse(id.slice(FORGE.length)) as Partial<Recipe>;
    return typeof model === 'string' && typeof seed === 'number' ? { model, seed, values } : null;
  } catch {
    return null;
  }
}

/** Every value of the model written out, so a sound stays the same if a default ever changes. */
export const fill = (m: ForgeModel, r: Recipe): Recipe => ({
  model: m.key, seed: r.seed, values: Object.fromEntries(m.params.map((p) => [p.key, round(r.values[p.key] ?? p.default)])),
});
export const plain = (m: ForgeModel): Recipe => fill(m, { model: m.key, seed: TAKES, values: {} });

// ---- Takes ----

export const takeOf = (r: Recipe) => r.seed % TAKES;
export const withTake = (r: Recipe, take: number): Recipe => ({ ...r, seed: r.seed - takeOf(r) + (take % TAKES) });
/** This take and the ones after it. */
export const takesFrom = (r: Recipe, count: number) => Array.from({ length: count }, (_, i) => withTake(r, takeOf(r) + i));

export type Count = '1' | '4' | '8';
export const COUNTS: [Count, string][] = [['1', 'This one'], ['4', '4 takes'], ['8', '8 takes']];
/** Footsteps give themselves away when every one is the same. */
export const usualCount = (kind: Kind): Count => (kind === 'footsteps' ? '4' : '1');

export const newSeed = (random = Math.random) => Math.floor(random() * 2 ** 29) * TAKES;

// ---- Neighbours ----

export const PADS = 8;
export const PAD_COLUMNS = 2;
export type Far = 'little' | 'more' | 'lot';
const REACH: Record<Far, number> = { little: 0.13, more: 0.27, lot: 0.5 };

export interface Move {
  label: string;
  up: boolean;
}
export interface Neighbour {
  recipe: Recipe;
  /** The two things that changed most. */
  moves: Move[];
}
/** `Crack up, tail down`. */
export const movesText = (moves: Move[]) => moves.map((m, i) => `${i ? m.label.toLowerCase() : m.label} ${m.up ? 'up' : 'down'}`).join(', ') || 'Almost the same';

/** Numbers from 0 to 1 that only depend on the seed (mulberry32). */
export function dice(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), a | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
  };
}

/**
 * Sounds close to this one. The same `roll` makes the same moves, so while a
 * knob turns every pad stays the same step away from the sound.
 */
export function neighbours(m: ForgeModel, from: Recipe, roll: number, far: Far): Neighbour[] {
  const random = dice(roll);
  const order = m.params.map((p) => ({ p, at: random() })).sort((a, b) => a.at - b.at).map((x) => x.p.key);
  // A value that leads again goes the other way, so both can be heard.
  const way = new Map(order.map((key) => [key, random() < 0.5 ? -1 : 1]));
  return Array.from({ length: PADS }, (_, i) => {
    // Two values lead on each pad, never the same two. The rest drift a little.
    const n = order.length;
    const leads = [order[i % n], order[(i + 1 + Math.floor(i / n)) % n]];
    const values = Object.fromEntries(m.params.map(({ key }) => {
      const lead = leads.includes(key);
      const sign = lead ? way.get(key)! : random() < 0.5 ? -1 : 1;
      if (lead) way.set(key, -sign);
      const by = sign * REACH[far] * (lead ? 0.7 + 0.6 * random() : 0.35 * random());
      const v = from.values[key];
      // At the end of its range a value can only go back.
      return [key, round(Math.min(1, Math.max(0, v + by > 1 || v + by < 0 ? v - by : v + by)))];
    }));
    // The furthest ones are another gun altogether, not only another setting.
    const recipe = { model: m.key, seed: far === 'lot' ? newSeed(random) : from.seed, values };
    return { recipe, moves: biggest(m, from, recipe) };
  });
}

function biggest(m: ForgeModel, from: Recipe, to: Recipe): Move[] {
  const by = (key: string) => to.values[key] - from.values[key];
  const moved = m.params.filter((p) => Math.abs(by(p.key)) >= 0.02).sort((a, b) => Math.abs(by(b.key)) - Math.abs(by(a.key)));
  return moved.slice(0, 2).map((p) => ({ label: p.label, up: by(p.key) > 0 }));
}
