import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import type { Game, GunInfo } from '../../lib/api';

let now = 10;
const played: { key: string; at: number }[] = [];
vi.mock('../../lib/call', () => ({ call: vi.fn(async (command: string, args: { slot?: string; part?: string; starts?: number }) => args.slot ?? (args.part === 'shot' ? command : `${args.part}${args.starts ?? ''}`)) }));
vi.mock('../../lib/player', () => ({
  audioTime: () => now,
  load: async (_key: string, get: () => Promise<unknown>) => ({ duration: 0.5, key: await get() }),
  fire: (buffer: { key: string }, at: number) => {
    const it = { key: buffer.key, at };
    played.push(it);
    // A sound that is stopped before it starts is not heard.
    return () => void (at > now && played.splice(played.indexOf(it), 1));
  },
}));
vi.mock('./bands', () => ({ bandsOf: () => new Float32Array(3) }));
const { Shooter } = await import('./gunfire');

const gun = { id: 'WEAPON_A', name: 'A', class: 'rifles', clip_size: 3, seconds_between_shots: 0.1, editable: 'yes' } as unknown as GunInfo;
const game = {
  guns: [gun], effects: [{ slot: 'effect/body_hits' }], others: [{ slot: 'others/rifles' }],
  reloads: ['mag_out', 'mag_in', 'action'].map((part) => ({ class: 'rifles', slot: `reload/rifles/${part}` })),
} as unknown as Game;
const watcher = () => ({ shot: vi.fn(), reload: vi.fn(() => null as null | { length: number; mag_in?: number }), theirs: vi.fn(), comes: vi.fn(() => true), stop: vi.fn() });
const ready = async (it = gun) => {
  const s = new Shooter(game, it, 'close', null);
  await s.prepare();
  await vi.advanceTimersByTimeAsync(0);
  return s;
};
/** Lets time go by for the timers and the sound together. */
const wait = async (seconds: number) => {
  for (let i = 0; i < Math.round(seconds / 0.005); i++) {
    now += 0.005;
    await vi.advanceTimersByTimeAsync(5);
  }
};
const auto = { ...gun, id: 'WEAPON_AK', clip_size: 30, seconds_between_shots: 0.158, seconds_between_sounds: 0.077, seconds_between_suppressed: null } as GunInfo;
const times = (key: string) => played.filter((p) => p.key === key).map((p) => +(p.at - 10).toFixed(3));
const when = (key: string) => played.filter((p) => p.key === key).map((p) => +(p.at - now).toFixed(3));

beforeEach(() => {
  vi.useFakeTimers();
  now = 10;
  played.length = 0;
});
afterEach(() => vi.useRealTimers());

test('a scene sees every shot when it is heard', async () => {
  const s = await ready();
  s.watcher = watcher();
  s.hold();
  s.release();
  expect(s.watcher.shot).toHaveBeenCalledWith(played[0].at, expect.anything(), null);
  expect(s.ammo).toBe(2);
});
test('automatic fire is heard at its own speed, not the speed of the bullets', async () => {
  const s = await ready(auto);
  s.watcher = watcher();
  s.hold();
  await wait(1);
  s.release();
  const heard = [...times('first'), ...times('later')];
  expect(heard).toHaveLength(13);
  heard.forEach((at, i) => expect(at).toBeCloseTo(i * 0.077, 2));
  // One end with the echo of a long burst, when the next start would have come.
  expect(times('end5')).toEqual([1.001]);
  expect(times('shot')).toEqual([]);
  expect(s.watcher.shot).toHaveBeenCalledTimes(7);
  expect(s.ammo).toBe(23);
});
test('a quick tap is one bullet and one bang', async () => {
  const s = await ready(auto);
  s.hold();
  await wait(0.06);
  s.release();
  await wait(0.5);
  expect([times('first'), times('later'), times('end1')]).toEqual([[0], [], [0.077]]);
  expect(s.ammo).toBe(29);
  // Too soon for another bullet, so nothing is heard either.
  played.length = 0;
  s.hold();
  s.release();
  now += 0.05;
  s.hold();
  s.release();
  expect([played.filter((p) => p.key === 'first').length, s.ammo]).toEqual([1, 28]);
});
test('an empty magazine ends the burst and is changed', async () => {
  const s = await ready({ ...auto, clip_size: 3 });
  s.hold();
  await wait(0.7);
  expect([times('first').length + times('later').length, times('end5').length, times('reload/rifles/mag_out').length]).toEqual([7, 1, 1]);
  await wait(2);
  expect(s.ammo).toBe(3);
});
test('other guns play a whole shot for every bullet', async () => {
  const s = await ready();
  s.hold();
  await wait(0.15);
  s.release();
  expect(times('shot')).toEqual([0, 0.1, 0.2]);
  // With a suppressor the same gun can be different.
  const quiet = new Shooter(game, { ...auto, seconds_between_sounds: 0.077 }, 'suppressed', null);
  await quiet.prepare();
  played.length = 0;
  now = 10;
  quiet.hold();
  await wait(0.1);
  quiet.stop();
  expect([times('shot'), times('first')]).toEqual([[0, 0.158], []].map((t) => t.filter((at) => at < 0.1)));
});
test('a fight with an automatic gun has one burst', async () => {
  const s = await ready(auto);
  s.duel();
  await wait(4);
  // Five bullets last 0.79 seconds.
  expect([times('first').length, times('later').length, times('end5').length, times('shot').length, s.ammo]).toEqual([1, 10, 1, 0, 25]);
});
test('a headshot waits for the gun to get there, but only when there is one to see', async () => {
  const s = await ready();
  await s.headshot();
  expect([when('shot'), when('headshot')]).toEqual([[0], [0.03]]);
  played.length = 0;
  s.watcher = watcher();
  await s.headshot();
  expect([when('shot'), when('headshot')]).toEqual([[0.13], [0.16]]);
  expect(s.watcher.shot).toHaveBeenLastCalledWith(now + 0.13, expect.anything(), 'head');
});
test('a reload is heard as it is seen, and otherwise at the usual times', async () => {
  const s = await ready();
  await s.reload();
  await vi.advanceTimersByTimeAsync(0);
  expect(['mag_out', 'mag_in', 'action'].map((p) => when(`reload/rifles/${p}`)[0])).toEqual([0, 0.752, 1.344]);
  played.length = 0;
  now += 5;
  const w = watcher();
  w.reload.mockReturnValue({ length: 2, mag_in: 0.6 });
  s.watcher = w;
  s.ammo = 0;
  await s.reload();
  await vi.advanceTimersByTimeAsync(0);
  expect(['mag_out', 'mag_in', 'action'].map((p) => when(`reload/rifles/${p}`)[0])).toEqual([0, 0.6, 1.68]);
  // An empty gun is reloaded in another way.
  expect(w.reload).toHaveBeenCalledWith(now, true);
  await vi.advanceTimersByTimeAsync(1900);
  expect(s.ammo).toBe(3);
});
test('in a fight, steps and the fall come from whoever is seen', async () => {
  const s = await ready();
  s.duel();
  await vi.advanceTimersByTimeAsync(0);
  expect([when('footsteps').length, when('ragdoll').length]).toEqual([6, 1]);
  s.stop();
  played.length = 0;
  s.watcher = watcher();
  s.duel();
  await vi.advanceTimersByTimeAsync(0);
  expect([when('footsteps').length, when('ragdoll').length, when('headshot').length]).toEqual([0, 0, 1]);
  // Somebody far away is only heard.
  s.stop();
  played.length = 0;
  s.watcher.comes = () => false;
  s.duel();
  await vi.advanceTimersByTimeAsync(0);
  expect([when('footsteps').length, when('ragdoll').length]).toEqual([6, 1]);
});
