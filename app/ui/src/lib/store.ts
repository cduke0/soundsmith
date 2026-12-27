// The state every screen shares. The pack only changes through `change`, so
// undo and saving cannot miss anything.

import { create } from 'zustand';
import type { Change, Check, Game, GameState, Item, Kind, PackInfo, Settings, Source, Start, Update } from './api';
import { filesChanged, gameChanged } from './caches';
import { call, CallError } from './call';
import { isStacked, toVoice, type Voice } from './edit';
import { copy, emptyPack, forGame, fromSpec, put, same, toSpec, type Entry, type Pack, renamed } from './pack';
import { setVolume, stop } from './player';
import { canVary, isSlot, members, targetName } from './targets';

export type View = 'workbench' | 'range' | 'clips' | 'forge' | 'packs' | 'settings';
export interface Toast {
  id: number;
  text: string;
  bad: boolean;
  action?: { label: string; run: () => void };
}

const HISTORY = 200;

interface State {
  ready: boolean;
  version: string;
  dataFolder: string;
  settings: Settings;
  game: Game | null;
  problem: string | null;
  state: GameState | null;

  packs: PackInfo[];
  packId: string;
  pack: Pack;
  past: Pack[];
  future: Pack[];
  saving: boolean;
  check: Check | null;
  /** Why the pack cannot be built as it is, such as a sound file that is gone. */
  broken: CallError | null;

  view: View;
  /** The target being edited, or `all` for the whole pack. */
  target: string;
  /** Which variation of a slot, and which layer of it, is open. -1 is the whole sound. */
  voice: number;
  layer: number;

  library: Item[];
  gameSounds: Item[] | null;
  /** Why the game's sounds could not be listed. */
  gameSoundsError: CallError | null;
  /** How many jobs are writing files, which closing the window would cut short. */
  working: number;
  /** What is known about a new version. Null outside the app, where there is none. */
  update: Update | null;
  toasts: Toast[];
}

const START: State = {
  ready: false, version: '', dataFolder: '',
  settings: { game: null, folders: [], theme: 'dark', volume: 0.8, auto_play: true, auto_update: true, last_pack: null },
  game: null, problem: null, state: null,
  packs: [], packId: '', pack: emptyPack(), past: [], future: [], saving: false, check: null, broken: null,
  view: 'workbench', target: 'all', voice: 0, layer: 0,
  library: [], gameSounds: null, gameSoundsError: null, working: 0, update: null, toasts: [],
};

export const useApp = create<State>(() => START);
export const app = useApp.getState;
const set = useApp.setState;

// ---- Messages ----

let toastId = 0;
export function toast(text: string, options: { bad?: boolean; action?: Toast['action'] } = {}) {
  const id = ++toastId;
  set((s) => ({ toasts: [...s.toasts.slice(-2), { id, text, bad: !!options.bad, action: options.action }] }));
  setTimeout(() => dropToast(id), options.bad ? 8000 : options.action ? 6000 : 2800);
}
/** An Undo button only fits the last change. Once there is another, it would undo that one instead. */
const withoutUndo = (toasts: Toast[]) => toasts.map((t) => (t.action?.run === undo ? { ...t, action: undefined } : t));
export const dropToast = (id: number) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
/** Says what was done to the pack. There is only something to undo when it `changed`. */
export const toastChange = (text: string, changed: boolean) => toast(text, { action: changed ? { label: 'Undo', run: undo } : undefined });

/** Runs something, showing its error instead of losing it. */
export async function attempt<T>(work: () => Promise<T>): Promise<T | undefined> {
  try {
    return await work();
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e), { bad: true });
    return undefined;
  }
}

// ---- Starting ----

export async function start() {
  const s: Start = await call('start');
  setVolume(s.settings.volume);
  set({
    ready: true, version: s.version, dataFolder: s.data_folder, settings: s.settings, game: s.game, problem: s.problem, packs: s.packs,
    packId: s.open.id, pack: fromSpec(s.open.spec, s.game), past: [], future: [],
  });
  void refreshLibrary();
  void refreshState();
  checkSoon();
}

/** False when the pack cannot be saved. Then the game stays the one it was. */
export async function chooseGame(folder: string): Promise<boolean> {
  if (!(await savedFirst('so the game stays the same'))) return false;
  // Without a game nothing can have been edited, and the file has the changes in their own order.
  const spec = app().game ? null : await call('open_pack', { id: app().packId });
  const game = await call('set_game', { folder });
  listing = null;
  gameChanged();
  set((s) => {
    // Gun names only mean something in their own game, so the pack is read again. From here, because the file may be behind.
    const again = (p: Pack) => forGame(p, s.game, game);
    return {
      game, problem: null, gameSounds: null, gameSoundsError: null, settings: { ...s.settings, game: folder },
      pack: spec ? fromSpec(spec, game) : again(s.pack), past: s.past.map(again), future: s.future.map(again), target: 'all', voice: 0, layer: 0,
    };
  });
  void refreshState();
  checkSoon();
  return true;
}

/** Takes the game's original files from a folder. What was called original before was not. */
export async function takeOriginals(folder: string) {
  await call('use_originals', { folder });
  const { gameSounds, gameSoundsError } = app();
  const listed = listing || gameSounds || gameSoundsError;
  listing = null;
  gameChanged();
  set({ gameSounds: null, gameSoundsError: null });
  if (listed) void loadGameSounds();
  await refreshState();
}

export const refreshState = async () => {
  if (!app().game) return;
  const state = await call('state').catch(() => null);
  // Better what was last known than nothing.
  if (!state || same(state, app().state)) return;
  set({ state });
  // The game's files are different now, which may be all that was wrong.
  if (app().broken) checkSoon();
};

export async function saveSettings(part: Partial<Settings>) {
  const settings = { ...app().settings, ...part };
  set({ settings });
  if (part.volume != null) setVolume(part.volume);
  await attempt(() => call('save_settings', { settings }));
}

// ---- The library ----

/** After anything that adds, renames or deletes files. A new one can have the name of an old one. */
export async function refreshLibrary() {
  filesChanged();
  const library = await attempt(() => call('library'));
  if (!library) return;
  set({ library });
  void measure();
}

/** Stands for the list that is on its way. Another game or other originals make it worthless. */
let listing: object | null = null;
export async function loadGameSounds() {
  if (listing || app().gameSounds || !app().game) return;
  const mine = (listing = {});
  set({ gameSoundsError: null });
  const got = await call('game_sounds').then((gameSounds) => ({ gameSounds }), (gameSoundsError: CallError) => ({ gameSoundsError }));
  if (listing !== mine) return;
  listing = null;
  set(got);
}

/** Fills in what is not known about sounds yet, a few at a time. */
let measuring = false;
async function measure() {
  if (measuring) return;
  measuring = true;
  try {
    const skip = new Set<string>();
    for (;;) {
      const next = app().library.filter((i) => !i.traits && !skip.has(i.id)).slice(0, 32);
      if (!next.length) break;
      next.forEach((i) => skip.add(i.id));
      const got = await call('analyse', { sounds: next.map((i) => i.sounds[0]) });
      set((s) => ({ library: s.library.map((i) => (i.traits ? i : { ...i, traits: got[i.sounds[0]] ?? null })) }));
    }
  } catch {
    // Filters simply miss these sounds. They still play.
  } finally {
    measuring = false;
  }
}

export async function favourite(item: Item) {
  const on = !item.favourite;
  const flip = (list: Item[]) => list.map((i) => (i.id === item.id ? { ...i, favourite: on } : i));
  set((s) => ({ library: flip(s.library), gameSounds: s.gameSounds && flip(s.gameSounds) }));
  await attempt(() => call('set_favourite', { id: item.id, on }));
}

/** What to call a sound, from the library when it is there. */
export function soundName(id: string): string {
  const s = app();
  const item = s.library.find((i) => i.sounds.includes(id)) ?? s.gameSounds?.find((i) => i.id === id);
  if (item) return item.name;
  if (id.startsWith('forge:')) return 'Forged sound';
  if (id.startsWith('game:')) return 'Game sound';
  const last = id.split(/[\\/:]/).pop()!.replace(/\.[^.]+$/, '');
  // A take of a set is a number; the set's name says more.
  return /^\d+$/.test(last) ? (id.split(/[\\/:]/).at(-2) ?? last) : last;
}
export function voicesName(voices: Voice[]): string {
  if (voices.length > 1 && voices.every((v) => v.layers.length === 1 && v.layers[0].file.startsWith('forge:'))) return `${voices.length} forged sounds`;
  const names = [...new Set(voices.map((v) => v.layers.map((l) => soundName(l.file)).join(' + ')))];
  return names.length === 1 ? names[0] : `${voices.length} variations`;
}

// ---- The pack ----

let saveTimer: ReturnType<typeof setTimeout> | undefined;
let checkTimer: ReturnType<typeof setTimeout> | undefined;

/** `join` folds quick changes of one control, such as a turning knob, into one undo step. */
let joined: { key: string; at: number } | null = null;
/** False when it made no difference. */
export function change(edit: (p: Pack) => void, join?: string): boolean {
  const before = app().pack;
  const pack = copy(before);
  edit(pack);
  if (same(pack, before)) return false;
  const now = performance.now();
  const folds = join != null && joined?.key === join && now - joined.at < 900;
  joined = join != null ? { key: join, at: now } : null;
  set((s) => ({ pack, future: [], toasts: withoutUndo(s.toasts), past: folds ? s.past : [...s.past.slice(1 - HISTORY), before] }));
  changed();
  return true;
}

function changed() {
  set({ saving: true });
  clearTimeout(saveTimer);
  saveTimer = setTimeout(saveNow, 400);
  checkSoon();
}

/** Whether the last try failed, so that trying again does not fill the screen with messages. */
let warned = false;
/** False when it could not be saved. It then keeps trying. */
export async function saveNow(): Promise<boolean> {
  clearTimeout(saveTimer);
  const { packId, pack, game } = app();
  if (!packId) return true;
  try {
    await call('save_pack', { id: packId, spec: toSpec(pack, game) });
    warned = false;
  } catch (e) {
    if (!warned) toast(`Your pack could not be saved: ${(e as Error).message}`, { bad: true });
    warned = true;
    saveTimer = setTimeout(saveNow, 3000);
    return false;
  }
  set((s) => ({
    // More may have changed while this was being written.
    saving: s.pack !== pack,
    packs: s.packs.map((p) => (p.id === packId ? { ...p, name: pack.name, changes: Object.keys(pack.set).length + pack.extra.length, modified: Date.now() } : p)),
  }));
  void refreshState();
  return true;
}

/** Messages from the builder name guns and other targets the way pack files do. */
const withNames = (text: string, game: Game) => text
  .replace(/WEAPON_\w+/g, (id) => targetName(id, game))
  .replace(/\b(reload|effect|resident|weapons_player)\/[\w/]+/gi, (slot) => targetName(slot.toLowerCase(), game));

function checkSoon() {
  clearTimeout(checkTimer);
  checkTimer = setTimeout(async () => {
    const { pack, game } = app();
    if (!game) return;
    try {
      const check = await call('check', { spec: toSpec(pack, game) });
      if (app().pack === pack) set({ check, broken: null });
    } catch (e) {
      if (app().pack === pack) set({ check: null, broken: new CallError(withNames((e as CallError).message, game), (e as CallError).code) });
    }
  }, 700);
}

/** Follows files that got new names, in the pack and in everything undo can bring back. */
export function follow(from: string[], to: string[]) {
  const map = new Map(from.map((id, i) => [id, to[i]]));
  const { pack } = app();
  set((s) => ({ pack: renamed(s.pack, map), past: s.past.map((p) => renamed(p, map)), future: s.future.map((p) => renamed(p, map)) }));
  if (!same(pack, app().pack)) changed();
}
/** Whether the open pack plays any of these. */
export const usesAny = (ids: string[]) => {
  const text = JSON.stringify(app().pack);
  return ids.some((id) => text.includes(JSON.stringify(id)));
};

function step(from: 'past' | 'future', to: 'past' | 'future') {
  const s = app();
  const pack = s[from].at(-1);
  if (!pack) return;
  joined = null;
  set({ [from]: s[from].slice(0, -1), [to]: [...s[to], s.pack], pack, toasts: withoutUndo(s.toasts) } as Pick<State, 'past' | 'future' | 'pack' | 'toasts'>);
  // A variation or layer that is gone cannot stay open.
  select(s.target, s.voice, s.layer);
  changed();
}
export const undo = () => step('past', 'future');
export const redo = () => step('future', 'past');

/** Saves before something that needs the file to be right. Says so when that does not work. */
export async function savedFirst(so = 'so it stays open'): Promise<boolean> {
  if (!app().saving) return true;
  const known = warned;
  if (await saveNow()) return true;
  if (known) toast(`This pack still cannot be saved, ${so}.`, { bad: true });
  return false;
}
/** For slow work that ends in the pack. Call the result when it is done: false, with a message, when another pack was opened. */
export function samePack(): () => boolean {
  const { packId } = app();
  return () => {
    if (app().packId === packId) return true;
    toast('You opened another pack in the meantime, so nothing was added to it. New sounds are in your library.', { bad: true });
    return false;
  };
}
export async function openPack(id: string) {
  if (!(await savedFirst())) return;
  const spec = await attempt(() => call('open_pack', { id }));
  if (!spec) return;
  stop();
  joined = null;
  set((s) => ({
    packId: id, pack: fromSpec(spec, s.game), past: [], future: [], check: null, broken: null, target: 'all', voice: 0, layer: 0, toasts: withoutUndo(s.toasts),
  }));
  checkSoon();
}
export const refreshPacks = async () => {
  const packs = await attempt(() => call('packs'));
  if (packs) set({ packs });
};
export async function newPack(name = 'New pack', changes: Change[] = []) {
  if (!(await savedFirst())) return;
  const made = await attempt(() => call('create_pack', { name, changes }));
  if (!made) return;
  await refreshPacks();
  await openPack(made.id);
  set({ view: 'workbench' });
}

// ---- Entries ----

/** What a target has, or null when it has nothing or its members differ. */
export function entryOf(pack: Pack, game: Game, target: string): Entry | null {
  const keys = members(game, target);
  // Guns that share a shot play one sound, and the last one set wins.
  if (target.startsWith('group:')) {
    const last = Object.keys(pack.set).filter((k) => keys.includes(k)).at(-1);
    return last ? pack.set[last] : null;
  }
  const first = pack.set[keys[0]];
  return first && keys.every((k) => same(pack.set[k], first)) ? first : null;
}
export const isMixed = (pack: Pack, game: Game, target: string) => !entryOf(pack, game, target) && members(game, target).some((k) => pack.set[k]);

/** False when it made no difference. */
export function setEntry(target: string, entry: Entry | null, join?: string): boolean {
  const { game } = app();
  return !!game && change((p) => members(game, target).forEach((k) => put(p, k, entry)), join && `${target}|${join}`);
}

/** Puts sounds on a target. A gun has one shot, so it takes only the first. */
export function useSounds(target: string, sources: Source[], quiet = false) {
  const { game, pack } = app();
  if (!game || !sources.length) return;
  const voices = (canVary(target) || target === 'reload' ? sources : sources.slice(0, 1)).map(toVoice);
  const before = entryOf(pack, game, target);
  const clean = before?.type === 'sounds' ? before.clean : !isSlot(target);
  const changed = setEntry(target, { type: 'sounds', voices, clean });
  if (app().target === target) set({ voice: 0, layer: 0 });
  if (!quiet) toastChange(`${targetName(target, game)}: ${voicesName(voices)}`, changed);
}

export function editVoices(target: string, edit: (voices: Voice[]) => void, join?: string) {
  const { game } = app();
  if (!game) return;
  change((p) => {
    for (const k of members(game, target)) {
      const e = p.set[k];
      if (e?.type === 'sounds') edit(e.voices);
    }
  }, join && `${target}|${join}`);
}

// ---- Getting around ----

export function select(target: string, voice = 0, layer = 0) {
  const { game, pack } = app();
  const e = game && target !== 'all' ? entryOf(pack, game, target) : null;
  const voices = e?.type === 'sounds' ? e.voices : [];
  const v = Math.max(0, Math.min(voice, voices.length - 1));
  // The whole can only be open where there is a button to leave it.
  const least = voices[v] && isStacked(voices[v]) ? -1 : 0;
  set({ target, voice: v, layer: Math.max(least, Math.min(layer, (voices[v]?.layers.length ?? 1) - 1)) });
}
export function go(view: View, target?: string) {
  if (view !== app().view) stop();
  set({ view });
  if (target) select(target);
}

export const kindName: Record<Kind, string> = {
  guns: 'Guns', headshots: 'Headshots', hits: 'Hits', ragdoll: 'Ragdoll', footsteps: 'Footsteps', reloads: 'Reloads', other: 'Other',
};
