// The open clip and the cut being made. This lives outside the page, so going
// to the workbench and back loses nothing.

import { useMemo } from 'react';
import { create } from 'zustand';
import type { Clip, Item, Kind, Moment, Outline, Source } from '../../lib/api';
import { call, type CallError } from '../../lib/call';
import { fileName } from '../../lib/format';
import { outlineOf } from '../../lib/outlines';
import { play, playingId, stop } from '../../lib/player';
import { app, attempt, refreshLibrary, samePack, toast, useSounds } from '../../lib/store';
import { targetKind } from '../../lib/targets';
import { pause, prepare, seek } from './media';

export type Guess = Moment['kind'];
export type Look = 'shot' | 'ding' | 'all';
export type Amount = 'few' | 'normal' | 'more';
/** Shots are usually above 8. */
const LEAST_STRENGTH: Record<Amount, number> = { few: 14, normal: 8, more: 0 };

export interface Cut {
  start: number;
  end: number;
  fade_in: number;
  fade_out: number;
}
export interface View {
  from: number;
  to: number;
}

interface State {
  clip: Clip | null;
  opening: { name: string; link: boolean } | null;
  /** Stays when a download fails, so it does not have to be pasted again. */
  link: string;
  look: Look;
  amount: Amount;
  /** The chosen moment, or null for a cut made by hand. */
  at: number | null;
  cut: Cut;
  /** What was changed about moments, so saving many keeps it. */
  changed: Record<number, Cut>;
  view: View;
  clean: number;
  ticked: ReadonlySet<number>;
  /** What cuts are called. A number is added when the name is taken. */
  base: string;
  /** What each guess is saved as. */
  kinds: Record<Guess, Kind>;
  /** Library items made from cuts, so the same one is not saved twice. */
  saved: Record<string, string>;
  saving: { done: number; of: number } | null;
}

export const LEAST = 0.01;
const FADE_IN = 0.002;
const FADE_OUT = 0.02;
const BY_HAND = 0.5;
/** How much of the clip is on the lower screen while it plays. */
const PLAYING_SPAN = 8;

const FRESH = {
  clip: null, look: 'all', at: null, cut: { start: 0, end: 0, fade_in: 0, fade_out: 0 }, changed: {}, view: { from: 0, to: 1 },
  clean: 0, ticked: new Set<number>(), base: '', saved: {}, saving: null,
} satisfies Partial<State>;

export const useClip = create<State>(() => ({
  ...FRESH, opening: null, link: '', amount: 'normal', kinds: { shot: 'guns', ding: 'headshots', other: 'guns' },
}));
const get = useClip.getState;
const set = useClip.setState;

const clamp = (v: number, a: number, b: number) => Math.min(Math.max(v, a), b);
/** Tenths of a millisecond are plenty, and keep the same cut the same. */
const round = (t: number) => +t.toFixed(4);

// ---- Opening ----

async function arrive(opening: State['opening'], read: () => Promise<Clip>) {
  if (get().opening) return toast('Still reading the last clip.', { bad: true });
  quiet();
  // The clip that is open stays until the new one is there.
  set({ opening });
  const clip = await attempt(() => read().catch((e: CallError) => {
    if (e.code === 'stopped') return undefined;
    throw e;
  }));
  if (!clip) return set({ opening: null });
  prepare(clip.file);
  // The file's own title can be very long. A library name should not be.
  const base = clip.title.slice(0, 40).trim() || 'Cut';
  set({ ...FRESH, clip, opening: null, link: '', base, look: clip.moments.some((m) => m.kind === 'shot') ? 'shot' : 'all' });
  const [first] = shownIn(clip, get().look, get().amount);
  if (first != null) choose(first);
  else cutAt(0);
}
export const openClip = (file: string) => arrive({ name: fileName(file), link: false }, () => call('open_clip', { file }));
export function fetchClip(url: string) {
  set({ link: url });
  return arrive({ name: url, link: true }, () => call('fetch_clip', { url }));
}
export function closeClip() {
  quiet();
  set(FRESH);
}

// ---- Moments ----

function shownIn(clip: Clip | null, look: Look, amount: Amount): number[] {
  const out: number[] = [];
  clip?.moments.forEach((m, i) => {
    if (m.strength >= LEAST_STRENGTH[amount] && (look === 'all' || m.kind === look)) out.push(i);
  });
  return out;
}
export const shown = () => shownIn(get().clip, get().look, get().amount);
export function useShown(): number[] {
  const clip = useClip((s) => s.clip);
  const look = useClip((s) => s.look);
  const amount = useClip((s) => s.amount);
  return useMemo(() => shownIn(clip, look, amount), [clip, look, amount]);
}
/** Ticks on moments that are filtered away do not count. */
export function useTicked(): number[] {
  const list = useShown();
  const ticked = useClip((s) => s.ticked);
  return useMemo(() => list.filter((i) => ticked.has(i)), [list, ticked]);
}

export function setTicks(change: (ticks: Set<number>) => void) {
  const ticked = new Set(get().ticked);
  change(ticked);
  set({ ticked });
}
export const toggleTick = (i: number) => setTicks((t) => void (t.has(i) ? t.delete(i) : t.add(i)));
/** Ticks everything from one moment to another. */
export function tickTo(from: number, to: number) {
  const [a, b] = [Math.min(from, to), Math.max(from, to)];
  setTicks((t) => shown().forEach((i) => i >= a && i <= b && t.add(i)));
}

// ---- The cut ----

/** Tiny fades, so a cut never starts or ends with a click. */
function plainCut(start: number, end: number): Cut {
  const [a, b] = [round(start), round(end)];
  return { start: a, end: b, fade_in: FADE_IN, fade_out: round(Math.min(FADE_OUT, (b - a) / 4)) };
}
/** Over loud music a shot never seems to end by itself, and what is left of it would be a click. */
const SHORTEST = 0.25;
/** What a moment is cut to: what was trimmed by hand, or what was found. */
export function cutOf(s: Pick<State, 'clip' | 'changed'>, i: number): Cut {
  if (s.changed[i]) return s.changed[i];
  const { moments, seconds } = s.clip!;
  const { start, end } = moments[i];
  const next = moments[i + 1]?.start ?? seconds;
  return plainCut(start, Math.max(end, Math.min(start + SHORTEST, next, seconds)));
}

/** Shows a stretch with room around it. */
function around(cut: Cut): View {
  const total = get().clip!.seconds;
  const span = Math.min(Math.max((cut.end - cut.start) * 3, 1), total);
  const from = clamp((cut.start + cut.end - span) / 2, 0, total - span);
  return { from, to: from + span };
}

export function choose(i: number) {
  const cut = cutOf(get(), i);
  set({ at: i, cut, view: around(cut) });
  seek(cut.start);
}
export function cutAt(time: number) {
  const total = get().clip!.seconds;
  const start = clamp(time, 0, Math.max(total - BY_HAND, 0));
  const cut = plainCut(start, Math.min(start + BY_HAND, total));
  set({ at: null, cut, view: around(cut) });
  seek(cut.start);
}
/** The next or previous moment, going round at the ends. */
export function step(by: number, tick = false) {
  const { at, clip, cut } = get();
  const list = shown();
  if (!clip || !list.length) return;
  const here = at != null ? clip.moments[at].start : cut.start;
  const next = by > 0
    ? (list.find((i) => clip.moments[i].start > here + 0.002) ?? list[0])
    : (list.findLast((i) => clip.moments[i].start < here - 0.002) ?? list.at(-1)!);
  if (tick && at != null) setTicks((t) => void t.add(at).add(next));
  choose(next);
  void hearCut();
}

export function setCut(part: Partial<Cut>) {
  const { cut, at, changed } = get();
  const next = { ...cut, ...part };
  const length = next.end - next.start;
  next.fade_in = round(clamp(next.fade_in, 0, length));
  next.fade_out = round(clamp(next.fade_out, 0, length - next.fade_in));
  next.start = round(next.start);
  next.end = round(next.end);
  set({ cut: next, ...(at != null ? { changed: { ...changed, [at]: next } } : {}) });
  hearSoon();
}
/** A part marked by hand is a cut of its own, not a change to a moment. */
export function markPart(start: number, end: number) {
  set({ at: null, cut: plainCut(start, end) });
  hearSoon();
}
export function setClean(clean: number) {
  set({ clean });
  hearSoon();
}

export function look(from: number, to: number) {
  const total = get().clip!.seconds;
  const span = clamp(to - from, Math.min(0.03, total), total);
  const left = clamp(from, 0, total - span);
  set({ view: { from: left, to: left + span } });
}
export function zoom(by: number, on?: number) {
  const { view, cut } = get();
  const middle = on ?? clamp((cut.start + cut.end) / 2, view.from, view.to);
  const share = (middle - view.from) / (view.to - view.from);
  const span = clamp((view.to - view.from) * by, 0.03, get().clip!.seconds);
  look(middle - span * share, middle + span * (1 - share));
}
export const showCut = () => set({ view: around(get().cut) });
/** Turns the page when the clip plays out of view. */
export function follow(time: number) {
  const { from, to } = get().view;
  const span = Math.max(to - from, PLAYING_SPAN);
  if (time < from || time > to || span > to - from + 0.01) look(time - span * 0.05, time + span * 0.95);
}

// ---- Hearing it ----

export const HEAR = 'clip';

function sourceOf(file: string, { start, end, fade_in, fade_out }: Cut, clean: number): Source {
  return { file, edit: { start, end, fade_in, fade_out, ...(clean ? { clean } : {}) } };
}
export function useCutSource(): Source {
  const file = useClip((s) => s.clip!.file);
  const cut = useClip((s) => s.cut);
  const clean = useClip((s) => s.clean);
  return useMemo(() => sourceOf(file, cut, clean), [file, cut, clean]);
}

let soon: ReturnType<typeof setTimeout> | undefined;
export function hearCut() {
  clearTimeout(soon);
  const { clip, cut, clean } = get();
  if (!clip) return;
  pause();
  const source = sourceOf(clip.file, cut, clean);
  return attempt(() => play(HEAR, () => call('render', { source }), JSON.stringify(source)));
}
export const toggleCut = () => (playingId() === HEAR ? stop() : void hearCut());
/** Once the hand stops moving. */
function hearSoon() {
  clearTimeout(soon);
  if (app().settings.auto_play) soon = setTimeout(() => void hearCut(), 260);
}
export function quiet() {
  clearTimeout(soon);
  pause();
  stop();
}

/** The outline of a part. Its length is the part's own, which the drawing goes by. */
export const partOutline = async (file: string, slices: number, from: number, to: number): Promise<Outline> =>
  ({ ...(await outlineOf(file, slices, from, to)), seconds: to - from });

// ---- Keeping it ----

/** The guess that decides what a cut is saved as. */
export const guessAt = (s: State): Guess => (s.at != null ? s.clip!.moments[s.at].kind : 'other');
/** The same for several, when they agree. */
export function guessOf(s: State, list: number[]): Guess {
  const [first, ...rest] = new Set(list.map((i) => s.clip!.moments[i].kind));
  return first && !rest.length ? first : 'other';
}
export const setKind = (guess: Guess, kind: Kind) => set((s) => ({ kinds: { ...s.kinds, [guess]: kind } }));

const taken = (library: Item[], kind: Kind) => new Set(library.filter((i) => i.kind === kind && i.source === 'mine').map((i) => i.name.toLowerCase()));
/** The name, or the name with the first free number after it. */
export function freeName(library: Item[], kind: Kind, base: string): string {
  const names = taken(library, kind);
  const wanted = base.trim() || 'Cut';
  if (!names.has(wanted.toLowerCase())) return wanted;
  for (let n = 2; ; n++) if (!names.has(`${wanted} ${n}`.toLowerCase())) return `${wanted} ${n}`;
}
/** The first of `count` numbers that nothing is using. */
export function firstNumber(library: Item[], kind: Kind, base: string): number {
  const start = `${(base.trim() || 'Cut').toLowerCase()} `;
  const used = [...taken(library, kind)].filter((n) => n.startsWith(start)).map((n) => +n.slice(start.length)).filter(Number.isInteger);
  return Math.max(0, ...used) + 1;
}

const keyOf = (cut: Cut, clean: number) => JSON.stringify([cut, clean]);
/** The library item this very cut was saved as, if it is still there. */
export function savedAs(s: State, library: Item[], cut: Cut): Item | undefined {
  const id = s.saved[keyOf(cut, s.clean)];
  return id ? library.find((i) => i.id === id) : undefined;
}
/** With another name or kind, the cut is worth saving again. */
export const forgetSaved = () => set((s) => {
  const { [keyOf(s.cut, s.clean)]: _, ...saved } = s.saved;
  return { saved };
});
export const savedMoment = (s: State, library: Item[], i: number) => savedAs(s, library, cutOf(s, i));

/** Runs a few at a time. One that fails does not stop the others. */
async function each<T>(list: T[], work: (item: T, n: number) => Promise<void>): Promise<Error[]> {
  const failed: Error[] = [];
  let next = 0;
  await Promise.all(Array.from({ length: 4 }, async () => {
    while (next < list.length) {
      const n = next++;
      await work(list[n], n).catch((e: Error) => void failed.push(e));
    }
  }));
  return failed;
}

/** One at a time, so a double click does not save twice. */
async function once(of: number, work: () => Promise<void>) {
  if (get().saving) return;
  set({ saving: { done: 0, of } });
  await attempt(work);
  set({ saving: null });
}

async function keep(kind: Kind): Promise<Item> {
  const s = get();
  const { cut, clean, clip } = s;
  const before = savedAs(s, app().library, cut);
  if (before) return before;
  const item = await call('save_sound', { kind, name: freeName(app().library, kind, s.base), sources: [sourceOf(clip!.file, cut, clean)] });
  set((now) => ({ saved: { ...now.saved, [keyOf(cut, clean)]: item.id } }));
  await refreshLibrary();
  return item;
}

export const saveCut = () => once(1, async () => {
  const s = get();
  const there = savedAs(s, app().library, s.cut);
  const item = await keep(s.kinds[guessAt(s)]);
  toast(there ? `${item.name} is already in your library` : `${item.name} is in your library`);
});

/** Saves first, so the pack keeps working when the video is gone. */
const keepAndUse = (target: string, save: () => Promise<Item>) => once(1, async () => {
  const still = samePack();
  const { sounds } = await save();
  if (still()) useSounds(target, sounds);
});
export const useCut = (target: string) => keepAndUse(target, () => keep(targetKind(target)));

export const saveTicked = (list: number[], kind: Kind) => once(list.length, async () => {
  const s = get();
  const { clip, clean, base } = s;
  const fresh = list.filter((i) => !savedMoment(s, app().library, i));
  if (!fresh.length) return void toast('Those are all in your library already');
  const first = firstNumber(app().library, kind, base);
  const saved: Record<string, string> = {};
  let done = 0;
  set({ saving: { done, of: fresh.length } });
  const failed = await each(fresh, async (i, n) => {
    const cut = cutOf(s, i);
    const item = await call('save_sound', { kind, name: `${base.trim() || 'Cut'} ${first + n}`, sources: [sourceOf(clip!.file, cut, clean)] });
    saved[keyOf(cut, clean)] = item.id;
    set({ saving: { done: ++done, of: fresh.length } });
  });
  set((now) => ({ saved: { ...now.saved, ...saved }, ticked: failed.length ? now.ticked : new Set() }));
  await refreshLibrary();
  if (done) toast(`${done === 1 ? '1 sound is' : `${done} sounds are`} in your library`);
  if (failed.length) throw failed[0];
});

/** Several cuts as one item, which the game plays in turn. */
async function keepSet(list: number[], kind: Kind): Promise<Item> {
  const s = get();
  const item = await call('save_sound', { kind, name: freeName(app().library, kind, s.base), sources: list.map((i) => sourceOf(s.clip!.file, cutOf(s, i), s.clean)) });
  set({ ticked: new Set() });
  await refreshLibrary();
  return item;
}
export const saveSet = (list: number[], kind: Kind) => once(1, async () => void toast(`${(await keepSet(list, kind)).name} is in your library, as one set`));
export const useSet = (list: number[], target: string) => keepAndUse(target, () => keepSet(list, targetKind(target)));
