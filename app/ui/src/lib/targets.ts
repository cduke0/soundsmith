// What a change can be for, and what to call it.
//
// A target is a gun id, a slot, or a group of either:
//   class:pistols      every gun of a class
//   group:WEAPON_SMG   guns that play the very same shot, named by the first
//   reload             every reload
//   others             every class of other players' guns

import type { Game, GunClass, GunInfo, Kind } from './api';

export const CLASSES: [GunClass, string][] = [
  ['pistols', 'Pistols'], ['smgs', 'SMGs'], ['rifles', 'Rifles'], ['shotguns', 'Shotguns'],
  ['snipers', 'Snipers'], ['machine_guns', 'Machine guns'], ['heavy', 'Heavy'],
];
export const className = (c: GunClass) => CLASSES.find((x) => x[0] === c)![1];

export interface SlotText {
  name: string;
  about: string;
  kind: Kind;
}

/** Slots with a page of their own. */
export const SLOTS: Record<string, SlotText> = {
  headshot: { name: 'Headshot', about: 'Plays when a bullet hits a head. Several variations play at random.', kind: 'headshots' },
  ragdoll: { name: 'Ragdoll', about: 'Plays when a body lands on something: falling, tripping or dying.', kind: 'ragdoll' },
  footsteps: { name: 'Footsteps', about: "Changes everyone's footsteps, not only yours. Some servers ban loud ones, so check the rules.", kind: 'footsteps' },
  'effect/body_hits': { name: 'Body hits', about: 'Bullets hitting arms, legs and torso.', kind: 'hits' },
  'effect/melee_hits': { name: 'Melee hits', about: 'Punches, kicks and pistol whips that land.', kind: 'hits' },
  'effect/bullet_impacts': { name: 'Bullet impacts', about: 'Bullets hitting walls, roads, metal, wood, glass and cars. Grass and sand keep the sound GTA gives them.', kind: 'hits' },
  'effect/bullet_whizz': { name: 'Bullets passing', about: 'Bullets that fly past you.', kind: 'hits' },
  'effect/shell_casings': { name: 'Shell casings', about: 'Empty shells hitting the ground. A new sound replaces the first bounce, and the others go quiet.', kind: 'hits' },
  'effect/clothing': { name: 'Clothing', about: 'The rustle of clothes while moving.', kind: 'footsteps' },
  'effect/vehicle_impacts': { name: 'Car crashes', about: 'Vehicles hitting things.', kind: 'hits' },
  'effect/echo': { name: 'Echo', about: 'The echo after your shots. Every gun shares it.', kind: 'guns' },
  'effect/distance': { name: 'Far-off gunfire', about: 'The rumble of a shot from far away. It is also the tail of your own shots.', kind: 'guns' },
  'effect/indoor': { name: 'Indoor boom', about: 'What rooms add to your shots.', kind: 'guns' },
  'effect/suppressed': { name: 'Suppressed shots', about: 'Your guns with a suppressor on. They share these layers, so one sound is for all of them.', kind: 'guns' },
};

/** Whole game files with one volume. */
const FILES: Record<string, string> = {
  'resident/explosions': 'Explosions', 'resident/weather': 'Weather', 'resident/ambience': 'Ambience',
  'resident/doors': 'Doors', 'resident/vehicles': 'Vehicles', 'resident/movement': 'Movement', 'resident/melee': 'Melee',
  'resident/collisions': 'Object impacts', 'resident/collision': 'Collisions', 'resident/frontend': 'Menus',
  'resident/animals_footsteps': 'Animals', 'resident/player_switch': 'Character switch', pain: 'Screams and groans',
  'resident/weapons': 'All shared gun sounds', 'resident/feet_materials': 'Every footstep', 'resident/feet_resident': 'Shoes and landings',
  'resident/low_latency': 'Hit marker',
};
/** The same files where the room in them is shown, by what a pack puts there. */
const ROOM: Record<string, string> = {
  'resident/weapons': 'Shared gun layers and reloads', 'resident/collision': 'Headshots, hits and ragdoll', 'resident/feet_materials': 'Footsteps',
  'resident/feet_resident': 'Extra footstep layers',
};

const STEP: Record<string, Partial<Record<GunClass, string>> & { any: string }> = {
  mag_out: { any: 'mag out' },
  mag_in: { any: 'mag in', shotguns: 'shells in', heavy: 'rocket in' },
  action: { any: 'bolt', pistols: 'slide', shotguns: 'pump', heavy: 'loading' },
};
export const stepName = (part: string, c: GunClass) => STEP[part]?.[c] ?? STEP[part]?.any ?? part;

export const isGun = (key: string, game: Game | null) => (game ? game.guns.some((g) => g.id === key) : key.startsWith('WEAPON_'));

/** The slot's proper spelling, or null when no screen shows it. */
export function knownSlot(slot: string, game: Game | null): string | null {
  const low = slot.toLowerCase();
  if (low in SLOTS) return low;
  const all = game ? [...game.reloads, ...game.others, ...game.effects, ...game.mix].map((s) => s.slot) : [];
  return all.find((s) => s.toLowerCase() === low) ?? (!game && /^(reload|others)\//.test(low) ? low : null);
}

// ---- Groups ----

const gun = (game: Game, id: string) => game.guns.find((g) => g.id === id);

/** Every gun joined to this one by a shared shot, itself included. */
export function sharing(game: Game, id: string): GunInfo[] {
  const found = [id];
  for (const next of found) for (const other of gun(game, next)?.same ?? []) if (!found.includes(other)) found.push(other);
  return game.guns.filter((g) => found.includes(g.id));
}

/** What to select to change a gun: itself, or the guns it shares its shot with. */
export function targetOf(game: Game, id: string): string {
  const all = sharing(game, id);
  return all.length > 1 ? `group:${all[0].id}` : id;
}

/** The targets of a class that can be changed. */
export function targetsIn(game: Game, c: GunClass): string[] {
  return [...new Set(game.guns.filter((g) => g.class === c && g.editable === 'yes').map((g) => targetOf(game, g.id)))];
}

/** The gun ids or slots behind a target. */
export function members(game: Game, target: string): string[] {
  if (target === 'others') return game.others.map((o) => o.slot);
  if (target === 'reload') return game.reloads.filter((r) => r.part === 'mag_in').map((r) => r.slot);
  if (target.startsWith('group:')) return sharing(game, target.slice(6)).map((g) => g.id);
  if (target.startsWith('class:')) return [...new Set(targetsIn(game, target.slice(6) as GunClass).flatMap((t) => members(game, t)))];
  return [target];
}

export const isSlot = (target: string) => !target.startsWith('WEAPON_') && !target.startsWith('class:') && !target.startsWith('group:');
/** Whether several sounds can play in turn. A gun has one shot. */
export const canVary = (target: string) => isSlot(target) && target !== 'reload' && !target.startsWith('others');
/** Whether it can only be turned up, down or off. */
export function volumeOnly(target: string, game: Game | null): boolean {
  if (target.startsWith('others') || target.toLowerCase() === 'pain' || /^(resident|weapons_player)\//i.test(target)) return true;
  return game?.effects.find((e) => e.slot === target)?.replaceable === false;
}

// ---- Names ----

/** `Pistol, Pistol Mk II` becomes `Pistol + Mk II`. */
export function gunNames(list: GunInfo[]): string {
  const names = list.map((g) => g.name);
  return names
    .filter((n) => !(n.endsWith(' Mk II') && names.includes(n.slice(0, -6))))
    .map((n) => (names.includes(`${n} Mk II`) ? `${n} + Mk\u00a0II` : n))
    .join(', ');
}

export function targetName(target: string, game: Game | null, inClass?: GunClass): string {
  const slot = SLOTS[target];
  if (slot) return slot.name;
  if (target === 'reload') return 'All reloads';
  if (target === 'others') return "Other players' guns";
  if (target === 'class:heavy') return 'All heavy weapons';
  if (target.startsWith('class:')) return `All ${className(target.slice(6) as GunClass).replace(/^(?!SMG)./, (c) => c.toLowerCase())}`;
  if (target.toLowerCase() in FILES) return FILES[target.toLowerCase()];
  if (target.startsWith('others/')) return className(target.slice(7) as GunClass);
  if (target.startsWith('reload/')) {
    const [, c, part] = target.split('/');
    return `${className(c as GunClass)}: ${stepName(part, c as GunClass)}`;
  }
  if (!game) return target;
  if (target.startsWith('group:')) {
    const all = sharing(game, target.slice(6));
    const here = inClass ? all.filter((g) => g.class === inClass) : all;
    return gunNames(here.length ? here : all);
  }
  return gun(game, target)?.name ?? target.replace(/^(RESIDENT|WEAPONS_PLAYER|effect)\//i, '').replace(/_/g, ' ');
}

export function targetKind(target: string): Kind {
  if (target in SLOTS) return SLOTS[target].kind;
  if (target.startsWith('reload')) return 'reloads';
  return isSlot(target) ? 'other' : 'guns';
}

/** What a game file has in it, in words. Files of single guns are named by those. */
export function fileTitle(file: string, game: Game | null): string {
  const low = file.toLowerCase();
  if (low in ROOM) return ROOM[low];
  if (low in FILES) return FILES[low];
  const guns = game?.guns.filter((g) => g.files.includes(low)) ?? [];
  return guns.length ? gunNames(guns) : 'Other guns';
}

/** Why a gun has no page of its own. */
export const WHY_NOT: Record<Exclude<GunInfo['editable'], 'yes'>, string> = {
  dlc: 'Its shot is in the files of a later game update, which a pack cannot change.',
  shared_only: 'Its shot is made only of sounds that other guns share.',
  no_sound: 'It has no shot to replace.',
};

// ---- Reach ----

/** What else changes with a target: `same` fully, `partly` only a layer. */
export function reach(game: Game, target: string): { same: string[]; partly: string[] } {
  const reload = game.reloads.find((r) => r.slot === target);
  if (reload) return { same: reload.linked.map((s) => targetName(s, game)), partly: [] };
  const theirs = game.others.find((o) => o.slot === target);
  if (theirs) return { same: [], partly: theirs.linked.map((s) => targetName(s, game)) };
  if (isSlot(target)) return { same: [], partly: [] };
  const own = members(game, target);
  const outside = target.startsWith('class:') ? game.guns.filter((g) => own.includes(g.id) && g.class !== target.slice(6)) : [];
  const partly = game.guns.filter((g) => !own.includes(g.id) && own.some((o) => gun(game, o)?.partly.includes(g.id)));
  return { same: outside.map((g) => g.name), partly: partly.map((g) => g.name) };
}

/** A gun to play for a target that stands for several. */
export function firstGun(game: Game, target: string): GunInfo | undefined {
  return gun(game, members(game, target)[0]);
}
