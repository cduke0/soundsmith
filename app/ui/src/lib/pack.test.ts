import { describe, expect, test } from 'vitest';
import type { Change, Game, GunInfo, Spec } from './api';
import { changeCount, clear, emptyPack, forGame, fromSpec, put, same, toSpec, renamed } from './pack';

const gun = (id: string, name: string, more: Partial<GunInfo> = {}): GunInfo => ({
  id, name, class: 'pistols', editable: 'yes', same: [], partly: [], seconds_between_shots: 0.2, seconds_between_sounds: null, seconds_between_suppressed: null, clip_size: 12, files: [], ...more,
});
const game: Game = {
  folder: '',
  guns: [
    gun('WEAPON_PISTOL', 'Pistol'), gun('WEAPON_COMBATPISTOL', 'Combat Pistol'), gun('WEAPON_REVOLVER', 'Heavy Revolver', { editable: 'dlc' }),
    gun('WEAPON_CARBINERIFLE', 'Carbine Rifle', { class: 'rifles' }),
  ],
  reloads: [{ slot: 'reload/rifles/mag_in', class: 'rifles', part: 'mag_in', guns: [], linked: [] }],
  others: [{ slot: 'others/rifles', class: 'rifles', linked: [] }],
  effects: [{ slot: 'effect/body_hits', replaceable: true }],
  mix: [{ slot: 'RESIDENT/explosions', sounds: 12 }],
};

/** What ends up in the file: `undefined` is left out, as JSON does. */
const saved = (changes: Change[], g: Game | null = game) => JSON.parse(JSON.stringify(toSpec(fromSpec({ name: 'Test', changes }, g), g))) as Spec;
const keeps = (changes: Change[], g: Game | null = game) => expect(saved(changes, g)).toEqual({ name: 'Test', changes });

describe('a pack file comes back as it was', () => {
  test('one sound on a gun', () => keeps([{ gun: 'WEAPON_PISTOL', sounds: ['builtin:guns/Deep'] }]));
  test('a clean shot', () => keeps([{ gun: 'WEAPON_PISTOL', sounds: ['a.wav'], clean_shot: true }]));
  test('several variations on a slot', () => keeps([{ slot: 'headshot', sounds: ['a.wav', 'b.wav', { file: 'c.wav', edit: { pitch: 2 } }] }]));
  test('a sound with settings', () => keeps([{ slot: 'ragdoll', sounds: [{ file: 'a.wav', edit: { start: 0.1, end: 0.4, reverse: true, loudness_db: -14 } }] }]));
  test('layers, each with its own settings', () =>
    keeps([{ gun: 'WEAPON_PISTOL', sounds: [{ layers: [{ file: 'a.wav' }, { file: 'b.wav', edit: { volume_db: -6 }, at: 0.05 }], edit: { room: 0.3 } }] }]));
  test('one layer that starts late', () => keeps([{ slot: 'headshot', sounds: [{ layers: [{ file: 'a.wav', at: 0.2 }] }] }]));
  test('silence', () => keeps([{ gun: 'WEAPON_PISTOL', mute: true }, { slot: 'effect/body_hits', mute: true }]));
  test('louder and quieter', () => keeps([{ slot: 'RESIDENT/explosions', gain_db: -20 }, { slot: 'others/rifles', gain_db: 6 }]));
  test('a gain of zero, which keeps a wider change away', () => keeps([{ slot: 'headshot', gain_db: 0 }]));
  test('without the game', () => keeps([{ class: 'rifles', sounds: ['b.wav'] }, { gun: 'WEAPON_PISTOL', sounds: ['a.wav'] }], null));

  test('the order of the changes, because the last one wins', () => {
    const changes: Change[] = [{ slot: 'ragdoll', mute: true }, { gun: 'WEAPON_CARBINERIFLE', sounds: ['a.wav'] }, { slot: 'headshot', sounds: ['b.wav'] }, { gun: 'WEAPON_PISTOL', sounds: ['c.wav'] }];
    keeps(changes);
    keeps([...changes].reverse());
  });
});

describe('reading', () => {
  test('a class becomes its guns that can change', () => {
    const p = fromSpec({ name: '', changes: [{ class: 'pistols', sounds: ['a.wav'] }] }, game);
    expect(Object.keys(p.set)).toEqual(['WEAPON_PISTOL', 'WEAPON_COMBATPISTOL']);
    expect(p.extra).toEqual([]);
  });
  test('the guns of a class do not share one entry', () => {
    const p = fromSpec({ name: '', changes: [{ class: 'pistols', sounds: ['a.wav'] }] }, game);
    const [a, b] = Object.values(p.set);
    expect(a).toEqual(b);
    expect(a).not.toBe(b);
  });
  test('guns by name and slots in any spelling', () => {
    const p = fromSpec({ name: '', changes: [{ gun: 'combat pistol', mute: true }, { slot: 'HEADSHOT', mute: true }, { slot: 'resident/Explosions', gain_db: 3 }] }, game);
    expect(Object.keys(p.set)).toEqual(['WEAPON_COMBATPISTOL', 'headshot', 'RESIDENT/explosions']);
  });
  test('the last change to a target is the one that counts, and goes last', () => {
    const p = fromSpec({ name: '', changes: [{ slot: 'headshot', mute: true }, { slot: 'ragdoll', mute: true }, { slot: 'headshot', gain_db: 2 }] }, game);
    expect(p.set.headshot).toEqual({ type: 'gain', db: 2 });
    expect(Object.keys(p.set)).toEqual(['ragdoll', 'headshot']);
  });
  test('a pack with no name gets one', () => expect(fromSpec({ name: '', changes: [] }, game).name).toBe(emptyPack().name));
});

describe('changes no screen can show', () => {
  const strange: Change[] = [
    { slot: 'effect/from_the_future', mute: true },
    { gun: 'WEAPON_REVOLVER', sounds: ['a.wav'] },
    { gun: 'WEAPON_FROM_A_LATER_UPDATE', sounds: ['a.wav'] },
    { class: 'heavy', sounds: ['a.wav'] },
    { slot: 'headshot', sounds: [] },
    { slot: 'RESIDENT/weapons', only: ['108FBF4A'], sounds: ['a.wav'] },
  ];
  test('are kept as they are, in order', () => {
    const p = fromSpec({ name: '', changes: strange }, game);
    expect(p.set).toEqual({});
    expect(p.extra).toEqual(strange);
    keeps(strange);
  });
  test('count as changes', () => expect(changeCount(fromSpec({ name: '', changes: [...strange, { slot: 'headshot', mute: true }] }, game))).toBe(strange.length + 1));

  // The last change wins, so one for only some sounds has to follow the whole slot.
  test('stay after the change they were made on top of', () =>
    keeps([{ slot: 'headshot', sounds: ['a.wav'] }, { slot: 'headshot', only: ['108FBF4A'], sounds: ['b.wav'] }]));
});

test('a renamed file is followed everywhere', () => {
  const p = fromSpec({ name: 'my:guns/a.wav', changes: [
    { gun: 'WEAPON_PISTOL', sounds: [{ layers: [{ file: 'my:guns/a.wav' }, { file: 'b.wav' }] }] },
    { slot: 'headshot', only: ['108FBF4A'], sounds: ['my:guns/a.wav'] },
  ] }, game);
  const text = JSON.stringify(renamed(p, new Map([['my:guns/a.wav', 'my:guns/new.wav']])));
  expect(text.match(/new\.wav/g)).toHaveLength(2);
  // A pack may well be called like a sound.
  expect(text.match(/a\.wav/g)).toHaveLength(1);
});

test('clearing also takes out what no screen shows', () => {
  const p = fromSpec({ name: 'Mine', changes: [{ slot: 'headshot', mute: true }, { slot: 'headshot', only: ['108FBF4A'], sounds: ['a.wav'] }] }, game);
  clear(p);
  expect(p).toEqual(emptyPack('Mine'));
});

test('another game takes what it knows, and the rest is kept for the way back', () => {
  const small: Game = { ...game, guns: game.guns.filter((g) => g.id !== 'WEAPON_COMBATPISTOL') };
  const p = fromSpec({ name: 'Mine', changes: [{ gun: 'WEAPON_COMBATPISTOL', sounds: ['a.wav'] }, { gun: 'WEAPON_PISTOL', mute: true }] }, game);
  const there = forGame(p, game, small);
  expect([Object.keys(there.set), there.extra]).toEqual([['WEAPON_PISTOL'], [{ gun: 'WEAPON_COMBATPISTOL', sounds: ['a.wav'] }]]);
  expect(same(forGame(there, small, game), p)).toBe(true);
});

describe('putting', () => {
  test('moves a target to the end', () => {
    const p = emptyPack();
    put(p, 'headshot', { type: 'mute' });
    put(p, 'ragdoll', { type: 'mute' });
    put(p, 'headshot', { type: 'gain', db: 1 });
    expect(Object.keys(p.set)).toEqual(['ragdoll', 'headshot']);
  });
  test('keeps a copy, not the entry it was given', () => {
    const p = emptyPack();
    const entry = { type: 'gain' as const, db: 1 };
    put(p, 'headshot', entry);
    entry.db = 9;
    expect(p.set.headshot).toEqual({ type: 'gain', db: 1 });
  });
  test('nothing takes it out', () => {
    const p = emptyPack();
    put(p, 'headshot', { type: 'mute' });
    put(p, 'headshot', null);
    expect(same(p, emptyPack())).toBe(true);
  });
});
