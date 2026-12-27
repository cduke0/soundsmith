import { beforeEach, describe, expect, test, vi } from 'vitest';
import type { Game, GunInfo, Item, Spec } from './api';
import { call, CallError } from './call';
import { change, chooseGame, loadGameSounds, openPack, samePack, select, setEntry, takeOriginals, toast, toastChange, undo, useApp, useSounds } from './store';
import { addSounds, dropped } from './files';
import { emptyPack } from './pack';

vi.mock('./call', async (real) => ({ ...(await real<typeof import('./call')>()), call: vi.fn() }));
vi.useFakeTimers();

const gun = (id: string): GunInfo => ({ id, name: id, class: 'pistols', editable: 'yes', same: [], partly: [], seconds_between_shots: 0.2, seconds_between_sounds: null, seconds_between_suppressed: null, clip_size: 12, files: [] });
const game = (...guns: string[]): Game => ({ folder: 'D:\\Game', guns: guns.map(gun), reloads: [], others: [], effects: [{ slot: 'effect/echo', replaceable: false }], mix: [] });
const item = (id: string): Item => ({ id, name: id, kind: 'guns', group: null, source: 'mine', from: '', sounds: [id], traits: null, favourite: false });

/** What the backend answers. A function is called with the arguments. */
let answers: Record<string, unknown>;
const app = useApp.getState;
const start = app();
/** What the backend was asked with one command. */
const sent = (command: string) => (vi.mocked(call).mock.calls as unknown as [string, { spec: Spec }][]).filter((c) => c[0] === command).map((c) => c[1]);
const fail = (message: string, code: string | null = null) => () => {
  throw new CallError(message, code);
};
const texts = () => app().toasts.map((t) => t.text);

beforeEach(() => {
  vi.stubGlobal('document', { querySelector: () => null });
  vi.clearAllTimers();
  answers = { library: [], state: null, check: null, save_pack: null, use_originals: null };
  vi.mocked(call).mockReset().mockImplementation((async (command: string, args: unknown) => {
    const a = answers[command];
    return typeof a === 'function' ? a(args) : a;
  }) as typeof call);
  useApp.setState({ ...start, game: game('WEAPON_PISTOL', 'WEAPON_SMG'), packId: 'one', pack: emptyPack('One') }, true);
});

describe('undo', () => {
  test('is only offered for a real change', () => {
    toastChange('Same', change(() => {}));
    expect(app().toasts[0].action).toBeUndefined();
    toastChange('New', change((p) => void (p.name = 'Two')));
    expect(app().toasts[1].action?.run).toBe(undo);
    // Only the last change can be undone. Using the same sound again is not one.
    useSounds('WEAPON_PISTOL', ['a.wav']);
    useSounds('WEAPON_PISTOL', ['a.wav']);
    expect(app().toasts.map((t) => !!t.action)).toEqual([false, true, false]);
    expect(app().past).toHaveLength(2);
  });
  test('goes away with the pack it is for', async () => {
    toastChange('New', change((p) => void (p.name = 'Two')));
    toast('Saved', { action: { label: 'Open', run: () => {} } });
    answers.open_pack = { name: 'Other', changes: [] };
    await openPack('two');
    expect(app().toasts.map((t) => t.action?.label)).toEqual([undefined, 'Open']);
  });
  test('takes one drag as one step', () => {
    for (let db = -1; db > -20; db--) {
      setEntry('effect/echo', { type: 'gain', db }, 'level');
      vi.advanceTimersByTime(30);
    }
    expect(app().past).toHaveLength(1);
    undo();
    expect(app().pack.set).toEqual({});
    setEntry('effect/echo', { type: 'gain', db: 3 }, 'level');
    vi.advanceTimersByTime(2000);
    setEntry('effect/echo', { type: 'gain', db: 4 }, 'level');
    expect(app().past).toHaveLength(2);
  });
  test('of one pack is not joined to a change in the next', async () => {
    setEntry('effect/echo', { type: 'gain', db: 3 }, 'level');
    answers.open_pack = { name: 'Other', changes: [] };
    await openPack('two');
    setEntry('effect/echo', { type: 'gain', db: 4 }, 'level');
    expect(app().past).toHaveLength(1);
  });
});

test('the whole of a sound is only open where it can be left', () => {
  const layers = [{ file: 'a.wav' }, { file: 'b.wav' }];
  useSounds('WEAPON_PISTOL', ['a.wav']);
  useSounds('WEAPON_PISTOL', [{ layers }]);
  select('WEAPON_PISTOL', 0, -1);
  expect(app().layer).toBe(-1);
  undo();
  expect(app().layer).toBe(0);
});

describe('choosing the game', () => {
  const spec = () => sent('save_pack').at(-1)!.spec;
  test('keeps edits that are not on the disk yet', async () => {
    answers.set_game = game('WEAPON_PISTOL');
    answers.open_pack = { name: 'Old', changes: [] };
    useSounds('WEAPON_PISTOL', ['a.wav']);
    useSounds('WEAPON_SMG', ['b.wav']);
    expect(await chooseGame('D:\\Other')).toBe(true);
    expect(spec().changes).toHaveLength(2);
    expect(sent('open_pack')).toEqual([]);
    expect([Object.keys(app().pack.set), app().pack.extra]).toEqual([['WEAPON_PISTOL'], [{ gun: 'WEAPON_SMG', sounds: ['b.wav'], clean_shot: true }]]);
    // Undo still works in the new game.
    undo();
    expect([Object.keys(app().pack.set), app().pack.extra]).toEqual([['WEAPON_PISTOL'], []]);
  });
  test('stops when the pack cannot be saved', async () => {
    answers.save_pack = fail('The disk is full');
    answers.set_game = game('WEAPON_PISTOL');
    const before = app().game;
    useSounds('WEAPON_PISTOL', ['a.wav']);
    expect(await chooseGame('D:\\Other')).toBe(false);
    expect(await chooseGame('D:\\Other')).toBe(false);
    expect([sent('set_game'), app().game, app().past.length]).toEqual([[], before, 1]);
    expect(texts()).toEqual(['WEAPON_PISTOL: a', 'Your pack could not be saved: The disk is full', 'This pack still cannot be saved, so the game stays the same.']);
  });
  test('reads the pack from the disk the first time', async () => {
    useApp.setState({ game: null });
    answers.set_game = game('WEAPON_PISTOL');
    answers.open_pack = { name: 'One', changes: [{ gun: 'WEAPON_PISTOL', mute: true }, { class: 'pistols', sounds: ['a.wav'] }] };
    await chooseGame('D:\\Other');
    expect(app().pack.set.WEAPON_PISTOL.type).toBe('sounds');
  });
});

describe("the game's sounds", () => {
  test('say why they are not there, and can be asked for again', async () => {
    answers.game_sounds = fail('No originals', 'no_originals');
    await loadGameSounds();
    expect([app().gameSounds, app().gameSoundsError?.code]).toEqual([null, 'no_originals']);
    answers.game_sounds = [item('game:a')];
    const again = loadGameSounds();
    expect(app().gameSoundsError).toBeNull();
    await again;
    expect(app().gameSounds).toHaveLength(1);
  });
  test('are asked for once at a time', async () => {
    answers.game_sounds = [];
    await Promise.all([loadGameSounds(), loadGameSounds()]);
    expect(sent('game_sounds')).toHaveLength(1);
  });
  test('are read again when the originals are there', async () => {
    answers.game_sounds = fail('No originals', 'no_originals');
    await loadGameSounds();
    answers.game_sounds = [item('game:a')];
    await takeOriginals('D:\\Clean');
    await vi.waitFor(() => expect(app().gameSounds).toHaveLength(1));
  });
  test('are not listed for nobody', async () => {
    await takeOriginals('D:\\Clean');
    expect(sent('game_sounds')).toEqual([]);
  });
  test('of the last originals are thrown away', async () => {
    let arrive = (_: Item[]) => {};
    answers.game_sounds = () => new Promise((done) => (arrive = done));
    const old = loadGameSounds();
    answers.game_sounds = [item('game:new')];
    await takeOriginals('D:\\Clean');
    arrive([item('game:old')]);
    await old;
    await vi.waitFor(() => expect(app().gameSounds?.[0].id).toBe('game:new'));
  });
});

describe('slow work', () => {
  test('knows when another pack was opened', async () => {
    const still = samePack();
    expect(still()).toBe(true);
    answers.open_pack = { name: 'Two', changes: [] };
    await openPack('two');
    expect(still()).toBe(false);
    expect(texts()).toHaveLength(1);
  });
  test('does not put added files in a pack that was opened meanwhile', async () => {
    answers.open_pack = { name: 'Two', changes: [] };
    answers.add_sounds = async () => {
      await openPack('two');
      return [item('my:guns/a.wav')];
    };
    await addSounds(['D:\\a.wav'], 'guns', 'WEAPON_PISTOL');
    expect([app().packId, app().pack.set]).toEqual(['two', {}]);
    answers.add_sounds = [item('my:guns/a.wav')];
    await addSounds(['D:\\a.wav'], 'guns', 'WEAPON_PISTOL');
    expect(Object.keys(app().pack.set)).toEqual(['WEAPON_PISTOL']);
  });
});

test('a dropped file waits while a box is open', async () => {
  answers.import_pack = { id: 'two', name: 'Two' };
  answers.open_pack = { name: 'Two', changes: [] };
  answers.packs = [];
  vi.stubGlobal('document', { querySelector: () => ({}) });
  await dropped(['D:\\Two.soundpack'], null);
  expect([sent('import_pack'), app().packId, texts().length]).toEqual([[], 'one', 1]);
  vi.stubGlobal('document', { querySelector: () => null });
  await dropped(['D:\\Two.soundpack'], null);
  expect(app().packId).toBe('two');
});
