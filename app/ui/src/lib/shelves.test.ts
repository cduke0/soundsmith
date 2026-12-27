import { describe, expect, test } from 'vitest';
import type { Game, GunClass, Item } from './api';
import { HEADING, ROW, shelfFor, shelve, starts } from './shelves';

const gun = (id: string, c: GunClass, same: string[] = []) => ({
  id, name: id, class: c, editable: 'yes' as const, same, partly: [], seconds_between_shots: 0.1, clip_size: 10, files: [],
});
const game = { folder: '', guns: [gun('WEAPON_SMG', 'smgs', ['WEAPON_MG']), gun('WEAPON_MG', 'machine_guns', ['WEAPON_SMG']), gun('WEAPON_RPG', 'heavy')], reloads: [], others: [], effects: [], mix: [] } as unknown as Game;
const item = (name: string, group: string | null) => ({ id: name, name, group }) as Item;

describe('the shelf that fits', () => {
  test.each([
    ['WEAPON_RPG', 'launchers'], ['WEAPON_MG', 'machine_guns'], ['group:WEAPON_SMG', 'smgs'], ['class:heavy', 'launchers'], ['class:pistols', 'pistols'],
    ['reload', 'magazines'], ['reload/rifles/mag_in', 'magazines'], ['reload/rifles/action', 'bolts'], ['reload/shotguns/action', 'pumps'],
    ['effect/suppressed', 'suppressed'], ['headshot', null], ['mixer', null], ['all', null],
  ])('%s', (target, shelf) => expect(shelfFor(target, game)).toBe(shelf));
});

test('the shelf that fits is on top, and empty ones have no heading', () => {
  const lines = shelve([item('a', 'pistols'), item('b', 'pumps'), item('c', 'rifles'), item('d', 'pistols')], 'rifles');
  expect(lines.map((l) => (typeof l === 'string' ? l : l.name))).toEqual(['Rifles', 'c', 'Pistols', 'a', 'd', 'Pumps', 'b']);
  expect(starts(lines)).toEqual([0, HEADING, HEADING + ROW, 2 * HEADING + ROW, 2 * HEADING + 2 * ROW, 2 * HEADING + 3 * ROW, 3 * HEADING + 3 * ROW, 3 * HEADING + 4 * ROW]);
});
