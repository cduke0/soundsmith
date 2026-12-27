import { expect, test } from 'vitest';
import { typed } from './Knob';

test('a typed value means what the knob shows', () => {
  expect(typed('62', true)).toBeCloseTo(0.62);
  expect(typed('62%', true)).toBeCloseTo(0.62);
  expect(typed('-3,5', false)).toBe(-3.5);
  expect(typed('1.2k', false)).toBe(1200);
  expect(typed('1.2 kHz', false)).toBe(1200);
  expect(typed('80 Hz', false)).toBe(80);
  expect(typed('off', false)).toBeNaN();
});
