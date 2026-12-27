import { describe, expect, test } from 'vitest';
import { fromShare, OFF, toShare } from './Fader';

const STOPS = Array.from({ length: 65 }, (_, i) => i - 40);

describe('the fader', () => {
  test('gives back every whole dB it shows', () => {
    for (const v of STOPS) expect(fromShare(toShare(v)), `${v} dB`).toBe(v);
  });
  test('goes from off at the bottom to +24 at the top', () => {
    expect(fromShare(0)).toBe(OFF);
    expect(fromShare(1)).toBe(24);
    expect(toShare(OFF)).toBe(0);
    expect(toShare(24)).toBe(1);
  });
  test('only ever goes up on the way up', () => {
    for (let i = 1; i <= 1000; i++) expect(fromShare(i / 1000)).toBeGreaterThanOrEqual(fromShare((i - 1) / 1000));
    for (const v of STOPS.slice(1)) expect(toShare(v)).toBeGreaterThan(toShare(v - 1));
  });
  test('stays on its track for any volume in a pack file', () => {
    for (const v of [-200, OFF, -59, -41, 0.5, 24]) {
      expect(toShare(v)).toBeGreaterThanOrEqual(0);
      expect(toShare(v)).toBeLessThanOrEqual(1);
    }
  });
  test('drags to the closest dB', () => {
    for (let i = 26; i <= 1000; i++) expect(Math.abs(toShare(fromShare(i / 1000)) - i / 1000)).toBeLessThan(0.02);
  });
});
