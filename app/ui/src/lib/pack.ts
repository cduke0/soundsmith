// The pack being edited, and how it becomes a pack file.

import type { Change, Game, Spec } from './api';
import { toSource, toVoice, type Voice } from './edit';
import { isGun, knownSlot } from './targets';

export type Entry =
  | { type: 'sounds'; voices: Voice[]; clean: boolean }
  | { type: 'mute' }
  | { type: 'gain'; db: number };

export interface Pack {
  name: string;
  /** One entry per gun id or slot. Later entries win where sounds are shared. */
  set: Record<string, Entry>;
  /** Changes the screens have no place for. They are kept as they are. */
  extra: Change[];
}

export const emptyPack = (name = 'My sound pack'): Pack => ({ name, set: {}, extra: [] });
export const copy = <T,>(x: T): T => structuredClone(x);
export const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

export function toChange(key: string, e: Entry, game: Game | null): Change {
  const gun = isGun(key, game);
  const target: Change = gun ? { gun: key } : { slot: key };
  if (e.type === 'mute') return { ...target, mute: true };
  if (e.type === 'gain') return { ...target, gain_db: e.db };
  return { ...target, sounds: e.voices.map(toSource), ...(gun && e.clean ? { clean_shot: true } : {}) };
}

export function toSpec(p: Pack, game: Game | null): Spec {
  // The last change wins, so those for only some sounds go after the ones for all of them.
  const part = (c: Change) => !!c.only?.length;
  const set = Object.entries(p.set).map(([k, e]) => toChange(k, e, game));
  return { name: p.name, changes: [...p.extra.filter((c) => !part(c)), ...set, ...p.extra.filter(part)] };
}

export function fromSpec(spec: Spec, game: Game | null): Pack {
  const p = emptyPack(spec.name || undefined);
  for (const c of spec.changes ?? []) {
    const found = readChange(c, game);
    if (!found) p.extra.push(c);
    else for (const t of found.targets) put(p, t, found.entry);
  }
  return p;
}

/** Null when no screen can show the change. */
function readChange(c: Change, game: Game | null): { targets: string[]; entry: Entry } | null {
  if (c.only?.length) return null;
  const targets = c.slot ? [knownSlot(c.slot, game)] : gunsFor(c, game);
  if (!targets.length || targets.some((t) => !t)) return null;
  const entry: Entry | null = c.mute
    ? { type: 'mute' }
    : c.gain_db != null
      ? { type: 'gain', db: c.gain_db }
      : c.sounds?.length
        ? { type: 'sounds', voices: c.sounds.map(toVoice), clean: !!c.clean_shot }
        : null;
  return entry && { targets: targets as string[], entry };
}

function gunsFor(c: Change, game: Game | null): string[] {
  if (!game) return c.gun ? [c.gun] : [];
  const can = game.guns.filter((g) => g.editable === 'yes');
  if (c.class) return can.filter((g) => g.class === c.class).map((g) => g.id);
  const name = c.gun?.toLowerCase();
  return can.filter((g) => g.id.toLowerCase() === name || g.name.toLowerCase() === name).map((g) => g.id);
}

/** The same pack with other sound ids, for when a file got a new name. */
export function renamed(p: Pack, to: Map<string, string>): Pack {
  const swap = (x: unknown): unknown => {
    if (typeof x === 'string') return to.get(x) ?? x;
    if (Array.isArray(x)) return x.map(swap);
    if (x && typeof x === 'object') return Object.fromEntries(Object.entries(x).map(([k, v]) => [k, swap(v)]));
    return x;
  };
  return { name: p.name, set: swap(p.set) as Pack['set'], extra: swap(p.extra) as Change[] };
}

/** Sets a target. It goes last, because the last one wins where sounds are shared. */
export function put(p: Pack, key: string, entry: Entry | null) {
  delete p.set[key];
  if (entry) p.set[key] = copy(entry);
}

/** Takes everything out, also what no screen shows. */
export function clear(p: Pack) {
  p.set = {};
  p.extra = [];
}

/** The same pack for another game, where other guns can be changed. */
export const forGame = (p: Pack, from: Game | null, to: Game): Pack => fromSpec(toSpec(p, from), to);

export const changeCount = (p: Pack) => Object.keys(p.set).length + p.extra.length;
