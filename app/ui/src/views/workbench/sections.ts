// What the rack lists, in order.

import type { Game } from '../../lib/api';
import { CLASSES, targetsIn } from '../../lib/targets';

export interface RackRow {
  target: string;
  /** Rows inside it, which can be folded away. */
  inside?: string[];
}
export interface RackSection {
  title: string;
  rows: RackRow[];
}

const FIGHT = ['headshot', 'effect/body_hits', 'effect/melee_hits', 'effect/bullet_impacts', 'effect/bullet_whizz', 'ragdoll'];
/** What the game adds to the shots of nearly every gun. */
const AROUND = ['effect/suppressed', 'effect/shell_casings', 'effect/echo', 'effect/distance', 'effect/indoor'];
const MOVE = ['footsteps', 'effect/clothing'];

export function rackSections(game: Game): RackSection[] {
  const has = (slot: string) => !slot.startsWith('effect/') || game.effects.some((e) => e.slot === slot);
  const rows = (slots: string[]) => slots.filter(has).map((target) => ({ target }));
  const guns = CLASSES.map(([c]) => ({ target: `class:${c}`, inside: targetsIn(game, c) })).filter((r) => r.inside.length);
  return [
    { title: 'Guns', rows: guns },
    { title: 'Around every shot', rows: rows(AROUND) },
    { title: 'Fights', rows: rows(FIGHT) },
    { title: 'Movement', rows: rows(MOVE) },
    { title: 'Reloads', rows: game.reloads.length ? [{ target: 'reload', inside: game.reloads.map((r) => r.slot) }] : [] },
  ].filter((s) => s.rows.length);
}

/** Channels of the mixer, by group. */
export function mixerGroups(game: Game): { title: string; about: string; slots: string[] }[] {
  const effects = game.effects.map((e) => e.slot);
  const other = effects.filter((s) => !AROUND.includes(s) && !FIGHT.includes(s));
  return [
    { title: "Other players' guns", about: "How loud everyone else's guns are to you. They share layers with yours, so your own shots change a little too.", slots: game.others.map((o) => o.slot) },
    { title: 'Around your shots', about: 'What GTA adds to every gun: its echo, its far-off part, the boom of a room and the falling shells.', slots: AROUND.filter((l) => effects.includes(l)) },
    { title: 'The world', about: 'Turn down what gets in the way of hearing a fight.', slots: [...other, ...game.mix.map((m) => m.slot)] },
  ].filter((g) => g.slots.length);
}
