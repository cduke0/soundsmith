// What the forge is working on. It lives outside the page, so a sound is still
// there after a look at another one.

import { create } from 'zustand';
import type { ForgeModel, Recipe, SoundId } from '../../lib/api';
import { call } from '../../lib/call';
import { load, play, playingId, stop } from '../../lib/player';
import { app, attempt, go } from '../../lib/store';
import { fill, forgeId, movesText, neighbours, newSeed, plain, recipeOf, takeOf, withTake, type Far } from './recipe';

export interface Made {
  id: number;
  recipe: Recipe;
  /** How it came about, for the list: `Surprise`, `Crack 62%`. */
  text: string;
  /** The knob that made it, if one did. */
  knob?: string;
  /** Where it, or the sound it came from, sits in the pack. */
  on?: string;
}

interface Forge {
  models: ForgeModel[] | null;
  /** Newest first. */
  made: Made[];
  /** The id of the one on the screen. */
  at: number;
  far: Far;
  /** Which set of neighbours is on the pads, and which of them was heard last. */
  roll: number;
  pad: number | null;
}

const MOST = 40;
/** Long enough for a hand to be done turning. */
const SETTLED = 220;

export const useForge = create<Forge>(() => ({ models: null, made: [], at: 0, far: 'little', roll: newSeed(), pad: null }));
const forge = useForge.getState;
const set = useForge.setState;

export const nowOf = (s: Forge) => s.made.find((m) => m.id === s.at);
export const modelOf = (s: Forge, key = nowOf(s)?.recipe.model) => s.models?.find((m) => m.key === key);

// ---- Starting ----

export async function loadModels() {
  if (forge().models?.length) return;
  const models = await attempt(() => call('forge_models'));
  if (!models?.length) return set({ models: [] });
  set({ models });
  if (!nowOf(forge())) make(plain(models[0]), 'Start');
}

// ---- Hearing ----

export const HEAR = 'forge';
export const padHear = (i: number) => `forge:pad:${i}`;
const render = (id: SoundId) => () => call('render', { source: id });
/** The workbench keeps sounds under the same key, so nothing is made twice. */
const key = (id: SoundId) => JSON.stringify(id);

let soon: ReturnType<typeof setTimeout> | undefined;
export function hear() {
  clearTimeout(soon);
  const now = nowOf(forge());
  if (!now) return;
  const id = forgeId(now.recipe);
  return attempt(() => play(HEAR, render(id), key(id)));
}
function hearSoon(wait: number) {
  clearTimeout(soon);
  if (app().settings.auto_play) soon = setTimeout(hear, wait);
}
export function toggle() {
  playingId() === HEAR ? stop() : void hear();
}
export function quiet() {
  clearTimeout(soon);
  stop();
}

// ---- Making ----

function make(recipe: Recipe, text: string, { knob, on }: { knob?: string; on?: string } = {}) {
  const { made } = forge();
  const now = nowOf(forge());
  const id = forgeId(recipe);
  if (now && forgeId(now.recipe) === id) return;
  // Turning one knob back and forth is one step.
  if (knob && now?.knob === knob && now === made[0]) return set({ made: [{ ...now, recipe, text }, ...made.slice(1)], pad: null });
  const again = !knob && made.find((m) => forgeId(m.recipe) === id);
  if (again) return set({ at: again.id, pad: null });
  const from = now?.recipe.model === recipe.model ? now.on : undefined;
  const next = { id: Math.max(0, ...made.map((m) => m.id)) + 1, recipe, text, knob, on: on ?? from };
  set({ made: [next, ...made].slice(0, MOST), at: next.id, pad: null });
}

/** Remembers where the sound went, so its next version goes to the same place. */
export const usedOn = (target: string) => set((s) => ({ made: s.made.map((m) => (m.id === s.at ? { ...m, on: target } : m)) }));

export function back(id: number) {
  set({ at: id, pad: null });
  hearSoon(0);
}

/** Undo and redo: the sound made before this one, or after it. */
export function travel(by: -1 | 1) {
  const { made, at } = forge();
  const next = made[made.findIndex((m) => m.id === at) - by];
  if (next) back(next.id);
}

/** Goes on with the last sound of that model, or starts its first. */
export function pickModel(m: ForgeModel) {
  const last = forge().made.find((x) => x.recipe.model === m.key);
  if (last) set({ at: last.id, pad: null });
  else make(plain(m), 'Start');
  hearSoon(0);
}

export function turn(key: string, value: number) {
  const now = nowOf(forge());
  const param = modelOf(forge())?.params.find((p) => p.key === key);
  if (!now || !param) return;
  make({ ...now.recipe, values: { ...now.recipe.values, [key]: value } }, `${param.label} ${Math.round(value * 100)}%`, { knob: key });
  hearSoon(SETTLED);
}

export async function surprise() {
  const m = modelOf(forge());
  if (!m) return;
  const seed = newSeed();
  const recipe = await attempt(() => call('forge_random', { model: m.key, seed }));
  if (!recipe) return;
  make(withTake(fill(m, recipe), 0), 'Surprise');
  hearSoon(0);
}

export function newTake() {
  const now = nowOf(forge());
  if (!now) return;
  const recipe = withTake(now.recipe, takeOf(now.recipe) + 1);
  make(recipe, `Take ${takeOf(recipe) + 1}`);
  hearSoon(0);
}

export function reset() {
  const [now, m] = [nowOf(forge()), modelOf(forge())];
  if (!now || !m) return;
  make({ ...plain(m), seed: now.recipe.seed }, 'Reset');
  hearSoon(0);
}

// ---- Neighbours ----

const around = () => {
  const [now, m] = [nowOf(forge()), modelOf(forge())];
  return now && m ? neighbours(m, now.recipe, forge().roll, forge().far) : [];
};

export function hearPad(i: number) {
  const near = around()[i];
  if (!near) return;
  clearTimeout(soon);
  set({ pad: i });
  const id = forgeId(near.recipe);
  return attempt(() => play(padHear(i), render(id), key(id)));
}
/** Makes a neighbour the sound, and puts its own neighbours on the pads. */
export function keepPad(i = forge().pad) {
  const near = i != null && around()[i];
  if (!near) return;
  make(near.recipe, movesText(near.moves));
  set({ roll: newSeed() });
}
export const reroll = () => set({ roll: newSeed(), pad: null });
export const setFar = (far: Far) => set({ far, pad: null });

/** Gets sounds ready, so a pad answers at once. */
export async function warm(ids: SoundId[], wanted: () => boolean) {
  for (const id of ids) {
    if (!wanted()) return;
    await load(key(id), render(id)).catch(() => {});
  }
}

// ---- From other pages ----

/** Opens a forged sound here to change it further. False when it is not one, or its model is gone. */
export async function openInForge(id: SoundId, target?: string): Promise<boolean> {
  const recipe = recipeOf(id);
  if (!recipe) return false;
  await loadModels();
  const m = modelOf(forge(), recipe.model);
  if (!m) return false;
  make(fill(m, recipe), 'From your pack', { on: target });
  if (target) usedOn(target);
  go('forge');
  hearSoon(0);
  return true;
}
