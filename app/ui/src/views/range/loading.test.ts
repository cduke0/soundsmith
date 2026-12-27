import { expect, test } from 'vitest';
import { glide, Loading, stepsTo } from './loading';

const steps = [{ id: 'a', name: 'A', share: 1 }, { id: 'b', name: 'B', share: 3 }];

test('steps count by their share and never go back', () => {
  const l = new Loading();
  l.begin(steps);
  expect([l.value, l.name, l.next]).toEqual([0, 'A', 0.25]);
  l.told('b', 0.5);
  expect([l.value, l.name]).toEqual([0.375, 'A']);
  l.told('b', 0.1);
  expect(l.value).toBe(0.375);
  l.told('a', 1);
  expect([l.value, l.name, l.next]).toEqual([0.625, 'B', 1]);
  l.done();
  expect([l.value, l.next]).toEqual([1, 1]);
});

test('it says when the name of the step changes, and only then', () => {
  const l = new Loading();
  const heard: string[] = [];
  l.onChange = () => heard.push(l.name);
  l.begin(steps);
  l.told('a', 0.5);
  l.told('a', 1);
  l.told('b', 0.2);
  l.told('b', 1);
  expect(heard).toEqual(['A', 'B']);
});

test('the first look at a game takes most of the bar', () => {
  const l = new Loading();
  l.begin(stepsTo('docks', true));
  l.told('start', 1);
  l.told('game', 0.5);
  expect([l.firstLook, l.name]).toEqual([true, 'Looking through your game']);
  expect(l.value).toBeGreaterThan(0.35);
  l.told('game', 1);
  expect(l.name).toBe('Reading your game');
  // The next place needs no such look.
  l.begin(stepsTo('bunker', false));
  expect([l.firstLook, l.value, l.name]).toEqual([false, 0, 'Reading your game']);
});

test('the bar always moves, forwards, and ends only when all is done', () => {
  const l = new Loading();
  l.begin(steps);
  let shown = 0;
  const run = (seconds: number) => {
    for (let t = 0; t < seconds; t += 1 / 60) {
      const to = glide(shown, l, 1 / 60);
      expect(to).toBeGreaterThan(shown);
      shown = to;
    }
  };
  // Nothing is heard for ten seconds: it still creeps, but stays within the step.
  run(10);
  expect(shown).toBeLessThan(0.25);
  l.told('a', 1);
  run(1);
  expect(shown).toBeGreaterThan(0.25);
  expect(shown).toBeLessThan(1);
  l.done();
  let frames = 0;
  for (; shown < 1; frames++) shown = glide(shown, l, 1 / 60);
  expect(frames).toBeLessThan(40);
});

test('it does not jump back when a long step comes in at the front', () => {
  const l = new Loading();
  l.begin(steps);
  l.told('a', 1);
  let shown = 0;
  for (let i = 0; i < 60; i++) shown = glide(shown, l, 1 / 60);
  l.told('game', 0.01);
  const to = glide(shown, l, 1 / 60);
  expect(to).toBeGreaterThanOrEqual(shown);
});

test('the picture waits for the bar, but only for one that is there', async () => {
  const l = new Loading();
  l.begin(steps);
  l.done();
  await l.arrived();
  l.watched = true;
  let there = false;
  const arrived = l.arrived().then(() => (there = true));
  await Promise.resolve();
  expect(there).toBe(false);
  l.arrive();
  await arrived;
  expect(there).toBe(true);
});

test('only a start from nothing is sure to take long', () => {
  const l = new Loading();
  l.begin(stepsTo('docks', true));
  expect(l.fresh).toBe(true);
  l.done();
  expect(l.fresh).toBe(false);
  l.begin(stepsTo('bunker', false));
  expect(l.fresh).toBe(false);
});
