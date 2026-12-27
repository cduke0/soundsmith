// The popular and built-in guns and reload sounds, sorted by what they are for.

import type { Game, GunClass, Item } from './api';
import { members } from './targets';

const SHELVES: [string, string][] = [
  ['pistols', 'Pistols'], ['smgs', 'SMGs'], ['rifles', 'Rifles'], ['shotguns', 'Shotguns'], ['snipers', 'Snipers'], ['machine_guns', 'Machine guns'],
  ['launchers', 'Launchers'], ['suppressed', 'Suppressed'], ['energy', 'Energy guns'], ['far', 'Far away, indoors and echoes'],
  ['magazines', 'Magazines'], ['bolts', 'Slides and bolts'], ['pumps', 'Pumps'],
];
export const shelfName = (group: string | null) => SHELVES.find((s) => s[0] === group)?.[1] ?? '';

const ofClass = (c: GunClass | undefined) => (c === 'heavy' ? 'launchers' : c ?? null);

/** The shelf that fits what is being edited. */
export function shelfFor(target: string, game: Game | null): string | null {
  if (target === 'effect/suppressed') return 'suppressed';
  if (target === 'reload') return 'magazines';
  const [what, c, part] = target.split('/');
  if (what === 'reload') return part !== 'action' ? 'magazines' : c === 'shotguns' ? 'pumps' : 'bolts';
  if (target.startsWith('class:')) return ofClass(target.slice(6) as GunClass);
  if (!game) return null;
  const [first] = members(game, target);
  return ofClass(game.guns.find((g) => g.id === first)?.class);
}

/** A heading, or a sound under it. */
export type Line = string | Item;

/** Puts headings between the sounds, with the shelf that fits on top. */
export function shelve(items: Item[], first: string | null): Line[] {
  const order = SHELVES.map((s) => s[0]).sort((a, b) => +(b === first) - +(a === first));
  return order.flatMap((group) => {
    const here = items.filter((i) => i.group === group);
    return here.length ? [shelfName(group), ...here] : [];
  });
}

export const ROW = 50;
export const HEADING = 34;

/** Where each line starts, and at the end how high they all are. */
export function starts(lines: Line[]): number[] {
  const out = [0];
  for (const line of lines) out.push(out[out.length - 1] + (typeof line === 'string' ? HEADING : ROW));
  return out;
}
