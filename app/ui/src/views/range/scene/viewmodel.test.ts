import { AnimationClip, BoxGeometry, Group, Mesh, QuaternionKeyframeTrack, Vector3, VectorKeyframeTrack } from 'three';
import { expect, test } from 'vitest';
import type { Move } from './assets';
import { fromHere } from './target';
import { borrowed, magazineTimes, sightLine } from './viewmodel';
import { MOVER } from './wire';

const move = (tags: Move['tags'], ...tracks: AnimationClip['tracks']): Move => ({ clip: new AnimationClip('', 2, tracks), tags });
const held = { name: 'CreateAmmoClipInLeftHand', at: 0.6 };
const home = { name: 'CreateAmmoClip', at: 1 };

test('the magazine is gone from the moment the game puts it back too early', () => {
  // It falls a little with every picture, is back at 0.5 s, and seated at 1 s.
  const falls = new VectorKeyframeTrack('WAPClip.position', [0, 0.3, 0.4, 0.5, 1.2], [0, 0, 0, 0, -0.03, 0, 0, -0.3, 0, 0, 0, 0, 0, 0, 0]);
  expect(magazineTimes(move([held, home]), move([], falls))).toEqual({ gone: expect.closeTo(0.4), held: 0.6, home: 1 });
});
test('without such a jump it changes hands at once', () => {
  expect(magazineTimes(move([held, home]), undefined)).toEqual({ gone: 0.6, held: 0.6, home: 1 });
});
test('a gun without a magazine has nothing to hide', () => {
  expect(magazineTimes(move([home]), undefined)).toBeNull();
  expect(magazineTimes(move([]), undefined)).toBeNull();
});
test('a fall goes the way somebody faces', () => {
  // In the game: from 1 m up, facing backwards, one metre along.
  const { clip } = move([], new VectorKeyframeTrack(`${MOVER}.position`, [0, 1], [0, 1, 0, 0, 1, -1]), new QuaternionKeyframeTrack(`${MOVER}.quaternion`, [0, 1], [0, 1, 0, 0, 0, 1, 0, 0]));
  fromHere(clip);
  const [place, turn] = clip.tracks;
  expect(new Vector3().fromArray(place.values, 0).length()).toBeCloseTo(0);
  expect(new Vector3().fromArray(place.values, 3).distanceTo(new Vector3(0, 0, 1))).toBeCloseTo(0);
  expect(Math.abs(turn.values[3])).toBeCloseTo(1);
});

/** A gun out of blocks: where along the barrel, how low, how high, and how far to the side. */
const gunOf = (...blocks: [x: number, low: number, high: number, side?: number, wide?: number][]) => {
  const gun = new Group();
  for (const [x, low, high, side = 0, wide = 0.004] of blocks) {
    const m = new Mesh(new BoxGeometry(0.02, high - low, wide));
    m.position.set(x, (low + high) / 2, side);
    gun.add(m);
  }
  gun.updateMatrixWorld(true);
  return gun;
};
const height = (gun: Group) => sightLine(gun).rear.y * 1000;

test('open sights: over the highest point', () => {
  expect(height(gunOf([0.1, -0.05, 0.05], [0.3, 0.05, 0.056]))).toBeCloseTo(56.6);
});
test('a hooded sight: at the tip of the post', () => {
  expect(height(gunOf([0.1, -0.05, 0.05], [0.3, 0.05, 0.08], [0.3, 0.0835, 0.0845]))).toBeCloseTo(80.6);
});
test('a slit is no opening, and a barrel on top is no hood', () => {
  expect(height(gunOf([0.1, -0.05, 0.05], [0.3, 0.0505, 0.0515]))).toBeCloseTo(52.1);
  expect(height(gunOf([0.1, -0.05, 0.02], [0.3, 0.06, 0.18]))).toBeCloseTo(180.6);
});
test('a launcher: through the frame on its side', () => {
  const frame: [number, number, number, number, number][] = [[0.2, 0.05, 0.08, -0.05, 0.02], [0.2, 0.1, 0.104, -0.05, 0.02]];
  const { rear, front } = sightLine(gunOf([0.1, -0.05, 0.05, 0, 0.06], ...frame));
  expect(rear.y).toBeCloseTo(0.0926, 4);
  expect([rear.z, front.z].map((z) => Math.abs(z + 0.05) < 0.002)).toEqual([true, true]);
});
test('a carrying handle is not a sight', () => {
  expect(sightLine(gunOf([0.1, -0.05, 0.1], [0.3, 0.166, 0.19])).handle).toBe(true);
  expect(sightLine(gunOf([0.1, -0.05, 0.05], [0.3, 0.05, 0.08], [0.3, 0.0835, 0.0845])).handle).toBe(false);
});
test('what is taken off does not count', () => {
  const gun = gunOf([0.1, -0.05, 0.05], [0.3, 0.05, 0.09]);
  expect(sightLine(gun, [gun.children[1]]).rear.y).toBeCloseTo(0.0506);
});

test('a gun borrows from its own family first, then from the rifles', () => {
  const of = (gun: string) => borrowed([`weapons@first_person@aim_rng@generic@${gun}@str`]).map(([name, d]) => `${name} ${d.split('generic@')[1]}`);
  expect(of('shotgun@sawnoff')).toEqual(['aim_med_loop shotgun@shared@core', 'aim_med_loop assault_rifle@shared@core']);
  expect(of('pistol@combat_pistol')).toContain('reload_aim pistol@pistol_str');
  expect(borrowed([])).toEqual([]);
});
