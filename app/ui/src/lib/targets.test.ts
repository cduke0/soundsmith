import { describe, expect, test } from 'vitest';
import type { Game, GunInfo } from './api';
import { canVary, firstGun, gunNames, isGun, isSlot, knownSlot, members, reach, sharing, targetKind, targetName, targetOf, targetsIn, volumeOnly } from './targets';

const gun = (id: string, name: string, more: Partial<GunInfo> = {}): GunInfo => ({
  id: `WEAPON_${id}`, name, class: 'pistols', editable: 'yes', seconds_between_shots: 0.2, seconds_between_sounds: null, seconds_between_suppressed: null, clip_size: 12, files: [], ...more,
  same: (more.same ?? []).map((s) => `WEAPON_${s}`), partly: (more.partly ?? []).map((s) => `WEAPON_${s}`),
});

// The Pistol and its Mk II share a shot. So do the SMG, the Gusenberg and the
// Carbine, but the first and last of those only through the one in between.
const game: Game = {
  folder: '',
  guns: [
    gun('PISTOL', 'Pistol', { same: ['PISTOL_MK2'], partly: ['COMBATPISTOL'] }),
    gun('PISTOL_MK2', 'Pistol Mk II', { same: ['PISTOL'] }),
    gun('COMBATPISTOL', 'Combat Pistol', { partly: ['SMG'] }),
    gun('REVOLVER', 'Heavy Revolver', { editable: 'dlc' }),
    gun('SMG', 'SMG', { class: 'smgs', same: ['GUSENBERG'] }),
    gun('GUSENBERG', 'Gusenberg Sweeper', { class: 'machine_guns', same: ['SMG', 'CARBINERIFLE'] }),
    gun('CARBINERIFLE', 'Carbine Rifle', { class: 'rifles', same: ['GUSENBERG'] }),
    gun('SPECIALCARBINE', 'Special Carbine', { class: 'rifles' }),
  ],
  reloads: [
    { slot: 'reload/rifles/mag_out', class: 'rifles', part: 'mag_out', guns: ['Carbine Rifle'], linked: [] },
    { slot: 'reload/rifles/mag_in', class: 'rifles', part: 'mag_in', guns: ['Carbine Rifle'], linked: ['reload/shotguns/mag_in'] },
    { slot: 'reload/shotguns/mag_in', class: 'shotguns', part: 'mag_in', guns: ['Pump Shotgun'], linked: ['reload/rifles/mag_in'] },
  ],
  others: [{ slot: 'others/pistols', class: 'pistols', linked: ['WEAPON_PISTOL'] }, { slot: 'others/rifles', class: 'rifles', linked: [] }],
  effects: [{ slot: 'effect/body_hits', replaceable: true }, { slot: 'effect/echo', replaceable: false }],
  mix: [{ slot: 'RESIDENT/explosions', sounds: 12 }, { slot: 'PAIN', sounds: 900 }],
};
const ids = (list: GunInfo[]) => list.map((g) => g.id.slice(7));

describe('guns that share a shot', () => {
  test('are found through each other', () => {
    expect(ids(sharing(game, 'WEAPON_SMG'))).toEqual(['SMG', 'GUSENBERG', 'CARBINERIFLE']);
    expect(ids(sharing(game, 'WEAPON_CARBINERIFLE'))).toEqual(['SMG', 'GUSENBERG', 'CARBINERIFLE']);
    expect(ids(sharing(game, 'WEAPON_COMBATPISTOL'))).toEqual(['COMBATPISTOL']);
  });
  test('are one target, whichever of them is asked for', () => {
    expect(targetOf(game, 'WEAPON_CARBINERIFLE')).toBe('group:WEAPON_SMG');
    expect(targetOf(game, 'WEAPON_SMG')).toBe('group:WEAPON_SMG');
    expect(targetOf(game, 'WEAPON_COMBATPISTOL')).toBe('WEAPON_COMBATPISTOL');
  });
  test('show once in every class they are in', () => {
    expect(targetsIn(game, 'pistols')).toEqual(['group:WEAPON_PISTOL', 'WEAPON_COMBATPISTOL']);
    expect(targetsIn(game, 'smgs')).toEqual(['group:WEAPON_SMG']);
    expect(targetsIn(game, 'rifles')).toEqual(['group:WEAPON_SMG', 'WEAPON_SPECIALCARBINE']);
    expect(targetsIn(game, 'heavy')).toEqual([]);
  });
});

test('members of every kind of target', () => {
  expect(members(game, 'WEAPON_COMBATPISTOL')).toEqual(['WEAPON_COMBATPISTOL']);
  expect(members(game, 'group:WEAPON_PISTOL')).toEqual(['WEAPON_PISTOL', 'WEAPON_PISTOL_MK2']);
  expect(members(game, 'class:rifles')).toEqual(['WEAPON_SMG', 'WEAPON_GUSENBERG', 'WEAPON_CARBINERIFLE', 'WEAPON_SPECIALCARBINE']);
  expect(members(game, 'reload')).toEqual(['reload/rifles/mag_in', 'reload/shotguns/mag_in']);
  expect(members(game, 'others')).toEqual(['others/pistols', 'others/rifles']);
  expect(members(game, 'headshot')).toEqual(['headshot']);
});

describe('reach', () => {
  test('a gun names the ones that share a layer', () => expect(reach(game, 'WEAPON_COMBATPISTOL')).toEqual({ same: [], partly: ['SMG'] }));
  test('a group leaves its own guns out', () => expect(reach(game, 'group:WEAPON_PISTOL')).toEqual({ same: [], partly: ['Combat Pistol'] }));
  test('a class names guns outside it', () => {
    expect(reach(game, 'class:rifles')).toEqual({ same: ['SMG', 'Gusenberg Sweeper'], partly: [] });
    expect(reach(game, 'class:pistols')).toEqual({ same: [], partly: ['SMG'] });
  });
  test('a reload and other players name what they are linked to', () => {
    expect(reach(game, 'reload/rifles/mag_in')).toEqual({ same: ['Shotguns: shells in'], partly: [] });
    expect(reach(game, 'others/pistols')).toEqual({ same: [], partly: ['Pistol'] });
    expect(reach(game, 'headshot')).toEqual({ same: [], partly: [] });
  });
});

describe('names', () => {
  const named = (...names: string[]) => gunNames(names.map((n) => gun('X', n)));
  test('a Mk II joins its first version', () => {
    expect(named('Pistol', 'Pistol Mk II')).toBe('Pistol + Mk\u00a0II');
    expect(named('Pistol Mk II', 'Flare Gun', 'Pistol')).toBe('Flare Gun, Pistol + Mk\u00a0II');
  });
  test('a Mk II alone keeps its name', () => {
    expect(named('SMG Mk II')).toBe('SMG Mk II');
    expect(named('SMG Mk II', 'Pistol')).toBe('SMG Mk II, Pistol');
  });

  test.each([
    ['WEAPON_COMBATPISTOL', 'Combat Pistol'],
    ['group:WEAPON_PISTOL', 'Pistol + Mk\u00a0II'],
    ['group:WEAPON_SMG', 'SMG, Gusenberg Sweeper, Carbine Rifle'],
    ['class:pistols', 'All pistols'],
    ['class:smgs', 'All SMGs'],
    ['class:machine_guns', 'All machine guns'],
    ['headshot', 'Headshot'],
    ['effect/body_hits', 'Body hits'],
    ['reload', 'All reloads'],
    ['reload/rifles/mag_out', 'Rifles: mag out'],
    ['reload/shotguns/action', 'Shotguns: pump'],
    ['others', "Other players' guns"],
    ['others/rifles', 'Rifles'],
    ['RESIDENT/explosions', 'Explosions'],
    ['PAIN', 'Screams and groans'],
    ['RESIDENT/some_new_file', 'some new file'],
  ])('%s is called %s', (target, name) => expect(targetName(target, game)).toBe(name));

  test('under a class, only its own guns are named', () => {
    expect(targetName('group:WEAPON_SMG', game, 'rifles')).toBe('Carbine Rifle');
    expect(targetName('group:WEAPON_SMG', game, 'pistols')).toBe('SMG, Gusenberg Sweeper, Carbine Rifle');
  });
});

describe('what a target can do', () => {
  test('only slots play several sounds in turn', () => {
    for (const t of ['headshot', 'footsteps', 'effect/body_hits', 'reload/rifles/mag_in']) expect(canVary(t), t).toBe(true);
    for (const t of ['WEAPON_PISTOL', 'group:WEAPON_PISTOL', 'class:pistols', 'reload', 'others/rifles']) expect(canVary(t), t).toBe(false);
  });
  test('some only have a volume', () => {
    for (const t of ['effect/echo', 'others/rifles', 'RESIDENT/explosions', 'PAIN']) expect(volumeOnly(t, game), t).toBe(true);
    for (const t of ['effect/body_hits', 'headshot', 'WEAPON_PISTOL', 'class:pistols', 'reload/rifles/mag_in']) expect(volumeOnly(t, game), t).toBe(false);
  });
  test('guns and slots are told apart', () => {
    expect(['WEAPON_PISTOL', 'group:WEAPON_PISTOL', 'class:pistols'].some(isSlot)).toBe(false);
    expect(['headshot', 'reload', 'others/rifles', 'PAIN'].every(isSlot)).toBe(true);
    expect(isGun('WEAPON_PISTOL', game)).toBe(true);
    expect(isGun('WEAPON_UNKNOWN', game)).toBe(false);
    expect(isGun('WEAPON_UNKNOWN', null)).toBe(true);
  });
  test('the kind of sound that fits', () => {
    expect(['WEAPON_PISTOL', 'class:pistols', 'headshot', 'ragdoll', 'footsteps', 'reload', 'reload/rifles/mag_in', 'effect/body_hits'].map(targetKind))
      .toEqual(['guns', 'guns', 'headshots', 'ragdoll', 'footsteps', 'reloads', 'reloads', 'hits']);
  });
  test('a gun to play for a group', () => {
    expect(firstGun(game, 'class:rifles')?.id).toBe('WEAPON_SMG');
    expect(firstGun(game, 'group:WEAPON_PISTOL')?.id).toBe('WEAPON_PISTOL');
    expect(firstGun(game, 'headshot')).toBeUndefined();
  });
});

test('slots get their proper spelling', () => {
  expect(knownSlot('Resident/EXPLOSIONS', game)).toBe('RESIDENT/explosions');
  expect(knownSlot('Reload/Rifles/Mag_In', game)).toBe('reload/rifles/mag_in');
  expect(knownSlot('Ragdoll', game)).toBe('ragdoll');
  expect(knownSlot('reload/rifles', game)).toBeNull();
  expect(knownSlot('RESIDENT/nothing', game)).toBeNull();
  expect(knownSlot('reload/rifles/mag_in', null)).toBe('reload/rifles/mag_in');
});
