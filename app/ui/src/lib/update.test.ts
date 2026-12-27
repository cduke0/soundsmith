import { beforeEach, expect, test, vi } from 'vitest';
import { call } from './call';
import { emptyPack } from './pack';
import { useApp } from './store';
import { newsLines, restartToUpdate } from './update';

vi.mock('./call', async (real) => ({ ...(await real<typeof import('./call')>()), call: vi.fn() }));
vi.useFakeTimers();

const asked = () => vi.mocked(call).mock.calls.map((c) => c[0]).filter((c) => c === 'save_pack' || c === 'install_update');
beforeEach(() => {
  vi.mocked(call).mockReset().mockResolvedValue(null);
  useApp.setState({ packId: 'one', pack: emptyPack('One'), saving: true, working: 0, toasts: [] });
});

test('a restart saves the pack first', async () => {
  await restartToUpdate();
  expect(asked()).toEqual(['save_pack', 'install_update']);
});
test('and waits for another day when that fails', async () => {
  vi.mocked(call).mockRejectedValue(new Error('The disk is full.'));
  await restartToUpdate();
  expect(asked()).toEqual(['save_pack']);
  expect(useApp.getState().toasts[0].text).toContain('The disk is full.');
});
test('nothing is cut short', async () => {
  useApp.setState({ working: 1 });
  await restartToUpdate();
  expect(asked()).toEqual([]);
  expect(useApp.getState().toasts).toHaveLength(1);
});

test('news is shown without the signs for GitHub', () => {
  expect(newsLines('Faster.\r\n\r\n### Hear\n\n- **Range**: more `guns`, see [the notes](https://example.com).\n* <b>Not</b> HTML')).toEqual([
    { kind: 'text', text: 'Faster.' },
    { kind: 'title', text: 'Hear' },
    { kind: 'point', text: 'Range: more guns, see the notes.' },
    { kind: 'point', text: '<b>Not</b> HTML' },
  ]);
  expect(newsLines('')).toEqual([]);
});
