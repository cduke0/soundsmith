import { expect, test, vi } from 'vitest';
import { atOnce, CalledOff, Job, type Steps } from './work';

// Node hands out all messages before anything else gets a turn. A browser does not.
vi.stubGlobal('MessageChannel', class {
  port1: { onmessage: () => void } = { onmessage: () => {} };
  port2 = { postMessage: () => void setTimeout(() => this.port1.onmessage()) };
});

function* count(to: number, ms = 0): Steps<number> {
  let sum = 0;
  for (let i = 1; i <= to; i++) {
    for (const until = performance.now() + ms; performance.now() < until;);
    sum += i;
    yield i / to;
  }
  return sum;
}

test('work gives the same in turns and at once', async () => {
  const heard: number[] = [];
  expect(await new Job().run(count(4), (part) => heard.push(part))).toBe(10);
  expect(heard).toEqual([0.25, 0.5, 0.75, 1]);
  expect(atOnce(count(4))).toBe(10);
});

test('other things get their turn while it goes on', async () => {
  const job = new Job();
  let turns = 0;
  let going = true;
  const other = (async () => {
    while (going) {
      await new Promise((r) => setTimeout(r));
      turns++;
    }
  })();
  await Promise.all([job.run(count(20, 3)), job.run(count(20, 3))]);
  going = false;
  await other;
  expect(turns).toBeGreaterThan(5);
});

test('it ends when it is called off, also between two parts of it', async () => {
  const job = new Job();
  const all = Promise.allSettled([job.run(count(1000, 1)), job.run(count(1000, 1)), job.until(performance.now() + 30)]);
  setTimeout(() => job.stop(), 10);
  for (const end of await all) expect(end.status === 'rejected' && end.reason).toBeInstanceOf(CalledOff);
});

test('when one part fails the others end, and the reason is the first one', async () => {
  const job = new Job();
  let other = 0;
  const failing = (async () => {
    await job.until(performance.now() + 10);
    throw new Error('The game does not have this place');
  })();
  const long = (async () => {
    for (; other < 1000; other++) await job.until(performance.now() + 2);
  })();
  await expect(job.all([failing, long])).rejects.toThrow('does not have');
  expect(other).toBeLessThan(50);
  expect(await new Job().all([Promise.resolve(1), Promise.resolve('a')])).toEqual([1, 'a']);
});
