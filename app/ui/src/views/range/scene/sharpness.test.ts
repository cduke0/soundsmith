import { expect, test } from 'vitest';
import { Sharpness } from './sharpness';

/** A graphics card that needs `ms` for all pixels. Gives back how often the picture changed. */
function run(s: Sharpness, ms: number, seconds: number) {
  let changes = 0;
  for (let t = 0; t < seconds; t += 1 / 60) if (s.told(ms * s.ratio ** 2, 1 / 60)) changes++;
  return changes;
}

test('a quick computer keeps all pixels', () => {
  const s = new Sharpness();
  expect([run(s, 4, 60), s.ratio]).toEqual([0, 1]);
});

test('a slow one gets to what it can do in one step, and stays there', () => {
  const s = new Sharpness();
  expect(run(s, 17, 3)).toBe(1);
  expect(17 * s.ratio ** 2).toBeLessThan(11);
  const { ratio } = s;
  expect([run(s, 17, 60), s.ratio]).toEqual([0, ratio]);
});

test('a single hitch changes nothing', () => {
  const s = new Sharpness();
  run(s, 5, 2);
  expect(s.told(90, 1 / 60)).toBe(false);
  expect(run(s, 5, 5)).toBe(0);
});

test('the pixels come back once there is time to spare', () => {
  const s = new Sharpness();
  run(s, 30, 4);
  expect(s.ratio).toBeLessThan(0.7);
  run(s, 4, 60);
  expect(s.ratio).toBe(1);
});

test('it can start where it fits', () => {
  const s = new Sharpness();
  expect(s.start(6)).toBe(false);
  expect(s.ratio).toBe(1);
  expect(s.start(17)).toBe(true);
  expect(s.ratio).toBe(0.74);
  expect(new Sharpness().start(500)).toBe(true);
});

test('a card that hardly notices draws more pixels than the screen has, until it gets slower', () => {
  const s = new Sharpness();
  expect(s.start(1.8)).toBe(true);
  expect(s.ratio).toBe(1.5);
  expect([run(s, 1.8, 60), s.ratio]).toEqual([0, 1.5]);
  expect(run(s, 4, 3)).toBe(1);
  expect(s.ratio).toBe(1);
});
