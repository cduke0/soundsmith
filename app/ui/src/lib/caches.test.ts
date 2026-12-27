import { beforeEach, describe, expect, test, vi } from 'vitest';
import type { Outline } from './api';
import { cache, filesChanged, gameChanged, hasFiles, useFresh } from './caches';
import { call } from './call';
import { originalOutline, outlineOf } from './outlines';
import { load } from './player';

vi.mock('./call', () => ({ call: vi.fn() }));
/** Decoding gives the bytes back, which is enough to tell sounds apart. */
vi.stubGlobal('AudioContext', class {
  destination = {};
  createGain = () => ({ gain: {}, connect: (to: unknown) => to });
  createAnalyser = () => ({ connect: () => {} });
  createDynamicsCompressor = () => ({ threshold: {}, knee: {}, ratio: {}, attack: {}, release: {}, connect: (to: unknown) => to });
  decodeAudioData = async (wav: ArrayBuffer) => wav;
});

const settled = () => new Promise((done) => setTimeout(done));
const sound = (n: number) => async () => n as unknown as ArrayBuffer;
beforeEach(gameChanged);

describe('what belongs to a file', () => {
  test.each([
    ['a sound of your own', 'my:guns/a.wav'], ['a file', 'D:\\Sounds\\a.wav'], ['the same with other slashes', 'd:/Sounds/a.wav'], ['a file on the network', '\\\\pc\\Sounds\\a.wav'],
    ['a file with settings', { file: 'D:\\a.wav', edit: { pitch: 2 } }], ['a layer', { layers: [{ file: 'builtin:guns/Deep' }, { file: 'my:guns/a.wav' }] }],
    ['a pack', { name: 'A', changes: [{ gun: 'WEAPON_PISTOL', sounds: ['my:guns/a.wav'] }] }],
  ])('%s', (_, source) => expect(hasFiles(JSON.stringify(source))).toBe(true));
  test.each([
    ['a built-in sound', 'builtin:guns/Deep'], ['a forged one', 'forge:{"model":"gunshot","seed":8,"values":{"crack":0.5}}'], ['one of the game', 'game:resident/weapons/108FBF4A'],
    ['one in a pack that is open', 'pack:ab12cd34/3'],
  ])('not %s', (_, source) => expect(hasFiles(JSON.stringify(source))).toBe(false));
});

test('only what can change is let go of', () => {
  const c = cache<number>();
  const gone = ['"my:guns/a.wav"', '{"name":"A","changes":[{"slot":"headshot","sounds":["D:\\\\a.wav"]}]}|headshot||0', 'range|k3x9|WEAPON_PISTOL|close|first|0'];
  const kept = ['"builtin:guns/Deep"', '"forge:{\\"model\\":\\"gunshot\\"}"', '"game:resident/weapons/108FBF4A"', 'original:WEAPON_PISTOL:0', 'gain:effect/echo:-6', 'range|game|WEAPON_PISTOL|close|first|0'];
  [...gone, ...kept].forEach((key) => c.set(key, 1));
  const before = useFresh.getState();
  filesChanged();
  expect([...c.keys()]).toEqual(kept);
  expect(useFresh.getState()).toBe(before + 1);
  gameChanged();
  expect(c.size).toBe(0);
});

describe('playing', () => {
  test('a file is read again after it changed, and a built-in sound is not', async () => {
    for (const key of ['"my:a.wav"', '"builtin:a"']) await load(key, sound(1));
    filesChanged();
    expect(await load('"my:a.wav"', sound(2))).toBe(2);
    expect(await load('"builtin:a"', sound(2))).toBe(1);
  });
  test('what was still loading when it changed is not kept', async () => {
    let arrive = (_: ArrayBuffer) => {};
    const old = load('"my:a.wav"', () => new Promise((done) => (arrive = done)));
    filesChanged();
    const next = load('"my:a.wav"', sound(2));
    arrive(1 as unknown as ArrayBuffer);
    expect([await old, await next]).toEqual([1, 2]);
    expect(await load('"my:a.wav"', sound(3))).toBe(2);
  });
});

describe('outlines', () => {
  const outline = (seconds: number): Outline => ({ seconds, bands: [] });
  test('are drawn again for files only', async () => {
    vi.mocked(call).mockResolvedValue(outline(1));
    await Promise.all([outlineOf('my:a.wav', 40), outlineOf('builtin:a', 40), originalOutline('headshot', 40)]);
    filesChanged();
    vi.mocked(call).mockResolvedValue(outline(2));
    const now = await Promise.all([outlineOf('my:a.wav', 40), outlineOf('builtin:a', 40), originalOutline('headshot', 40)]);
    expect(now.map((o) => o.seconds)).toEqual([2, 1, 1]);
  });
  test('one that fails late does not throw out its successor', async () => {
    let fail = (_: Error) => {};
    vi.mocked(call).mockReturnValueOnce(new Promise((_, no) => (fail = no)));
    const old = outlineOf('my:a.wav', 40);
    filesChanged();
    vi.mocked(call).mockResolvedValue(outline(2));
    await outlineOf('my:a.wav', 40);
    fail(new Error('gone'));
    await expect(old).rejects.toThrow('gone');
    await settled();
    const asked = vi.mocked(call).mock.calls.length;
    await outlineOf('my:a.wav', 40);
    expect(vi.mocked(call).mock.calls.length).toBe(asked);
  });
});
