import { describe, expect, test } from 'vitest';
import type { ForgeModel } from '../../lib/api';
import { fill, forgeId, movesText, neighbours, newSeed, PADS, plain, recipeOf, takeOf, takesFrom, TAKES, withTake } from './recipe';

const model: ForgeModel = {
  key: 'gunshot', label: 'Gunshot', kind: 'guns',
  // The backend counts in 32 bits, so its 0.35 is not quite ours.
  params: ['size', 'crack', 'tail', 'body', 'room'].map((key, i) => ({ key, label: key[0].toUpperCase() + key.slice(1), hint: '', default: [0.3499999940395355, 0, 1, 0.5, 0.02][i] })),
};

describe('the id of a sound', () => {
  test('does not depend on the order or on tiny differences', () => {
    const a = forgeId({ model: 'gunshot', seed: 8, values: { size: 0.3499999940395355, crack: 0.1 + 0.2 } });
    expect(a).toBe('forge:{"model":"gunshot","seed":8,"values":{"crack":0.3,"size":0.35}}');
    expect(forgeId({ values: { crack: 0.3, size: 0.35 }, seed: 8, model: 'gunshot' })).toBe(a);
  });
  test('can be read back', () => {
    const recipe = { model: 'gunshot', seed: 4294967295, values: { crack: 0.3 } };
    expect(recipeOf(forgeId(recipe))).toEqual(recipe);
    for (const other of ['builtin:guns/Deep', 'forge:', 'forge:{"seed":1}', 'forge:null']) expect(recipeOf(other), other).toBeNull();
  });
  test('names every value of the model, and no others', () => {
    expect(fill(model, { model: 'gunshot', seed: 1, values: { crack: 0.4, gone: 1 } }).values).toEqual({ size: 0.35, crack: 0.4, tail: 1, body: 0.5, room: 0.02 });
  });
});

describe('takes', () => {
  const recipe = { ...plain(model), seed: 4294967288 + 6 };
  test('stay with the same gun', () => {
    expect(takesFrom(recipe, 4).map(takeOf)).toEqual([6, 7, 0, 1]);
    expect(new Set(takesFrom(recipe, TAKES).map(forgeId)).size).toBe(TAKES);
    for (const t of takesFrom(recipe, TAKES)) expect(Math.floor(t.seed / TAKES)).toBe(Math.floor(recipe.seed / TAKES));
    expect(withTake(recipe, 0).seed).toBe(4294967288);
  });
  test('a new seed is the first take of a gun, and fits in 32 bits', () => {
    for (const r of [0, 0.37, 1 - Number.EPSILON]) {
      const seed = newSeed(() => r);
      expect(seed % TAKES).toBe(0);
      expect(seed).toBeLessThan(2 ** 32);
    }
  });
});

describe('neighbours', () => {
  const start = plain(model);
  test('are the same for the same roll', () => {
    expect(neighbours(model, start, 5, 'more')).toEqual(neighbours(model, start, 5, 'more'));
    expect(neighbours(model, start, 5, 'more')).not.toEqual(neighbours(model, start, 6, 'more'));
  });
  test.each(['little', 'more', 'lot'] as const)('are all different and in range (%s)', (far) => {
    for (let roll = 0; roll < 50; roll++) {
      const near = neighbours(model, start, roll, far);
      expect(new Set([...near.map((n) => forgeId(n.recipe)), forgeId(start)]).size).toBe(PADS + 1);
      for (const v of near.flatMap((n) => Object.values(n.recipe.values))) expect(v >= 0 && v <= 1).toBe(true);
      for (const n of near) expect(n.moves).toHaveLength(2);
    }
  });
  test('are still the same gun, unless they may differ a lot', () => {
    expect(neighbours(model, start, 1, 'more').every((n) => n.recipe.seed === start.seed)).toBe(true);
    expect(neighbours(model, start, 1, 'lot').some((n) => n.recipe.seed === start.seed)).toBe(false);
  });
  test('say what changed', () => {
    expect(movesText([{ label: 'Crack', up: true }, { label: 'Can ring', up: false }])).toBe('Crack up, can ring down');
    expect(movesText([])).toBe('Almost the same');
  });
});
