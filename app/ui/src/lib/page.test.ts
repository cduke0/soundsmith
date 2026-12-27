import { afterEach, expect, test, vi } from 'vitest';
import { boxOpen, forPage, singleKey } from './page';

/** A page with these things open, each named by its selector. */
const page = (...open: string[]) => vi.stubGlobal('document', { querySelector: (s: string) => open.find((o) => s.includes(o)) ?? null });
const key = (more: Partial<KeyboardEvent> = {}, typing = false) => ({ target: { matches: () => typing }, ...more }) as unknown as KeyboardEvent;
afterEach(() => vi.unstubAllGlobals());

test('keys belong to the page when nothing is in the way', () => {
  page();
  expect([boxOpen(), forPage(key()), singleKey(key())]).toEqual([false, true, true]);
  // The window itself is not an element.
  expect(forPage({ target: {} } as KeyboardEvent)).toBe(true);
});
test('and not while someone types', () => {
  page();
  expect(forPage(key({}, true))).toBe(false);
});
test('and not while a box or a menu is open, wherever the focus is', () => {
  page('dialog[open]');
  expect([boxOpen(), forPage(key()), singleKey(key())]).toEqual([true, false, false]);
  page('.menu:popover-open');
  expect([boxOpen(), forPage(key()), singleKey(key())]).toEqual([false, false, false]);
});
test('Ctrl and Alt are for other shortcuts', () => {
  page();
  for (const held of ['ctrlKey', 'altKey', 'metaKey']) expect([forPage(key({ [held]: true })), singleKey(key({ [held]: true }))]).toEqual([true, false]);
});
