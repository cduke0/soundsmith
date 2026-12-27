// Choosing files, and what to do with ones dropped on the window.

import { getCurrentWebview } from '@tauri-apps/api/webview';
import { open, save } from '@tauri-apps/plugin-dialog';
import type { Item, Kind, Source } from './api';
import { call, inApp } from './call';
import { attempt, app, go, openPack, refreshLibrary, refreshPacks, samePack, toast, useSounds } from './store';
import { plural } from './format';
import { boxOpen } from './page';
import { targetKind, volumeOnly } from './targets';

export const SOUND_TYPES = ['wav', 'mp3', 'ogg', 'flac', 'm4a', 'aiff', 'aif'];
export const CLIP_TYPES = ['mp4', 'm4v', 'mov', 'mkv', 'webm'];
const PACK_TYPES = ['zip', 'rpf'];

type Filter = { name: string; extensions: string[] };
export const SOUNDS: Filter = { name: 'Sounds', extensions: SOUND_TYPES };
export const CLIPS: Filter = { name: 'Videos and recordings', extensions: [...CLIP_TYPES, ...SOUND_TYPES] };

/** In a browser there is no file window, so the path is typed. */
const typed = (what: string) => {
  const path = window.prompt(`Path of ${what} (development only)`);
  return path ? [path] : [];
};

export async function pickFiles(filter: Filter, multiple = false): Promise<string[]> {
  if (!inApp) return typed(filter.name);
  const got = await open({ multiple, filters: [filter] });
  return got ? [got].flat() : [];
}
export async function pickFolder(title: string): Promise<string | null> {
  return inApp ? await open({ directory: true, title }) : (typed('a folder')[0] ?? null);
}
export async function pickSave(name: string, filter: Filter): Promise<string | null> {
  const safe = name.replace(/[<>:"/\\|?*]/g, '_');
  return inApp ? await save({ defaultPath: `${safe}.${filter.extensions[0]}`, filters: [filter] }) : (typed('the new file')[0] ?? null);
}

export async function saveWav(name: string, source: Source) {
  const path = await pickSave(name, { name: 'WAV sound', extensions: ['wav'] });
  if (path) await attempt(async () => {
    await call('export_wav', { source, path });
    toast('Saved');
  });
}

/** One file, or one for each take of a set. */
export async function saveItem({ name, sounds }: Item) {
  if (sounds.length === 1) return saveWav(name, sounds[0]);
  const folder = await pickFolder(`Choose where to save the ${sounds.length} sounds`);
  if (folder) await attempt(async () => toast(`${plural(await call('export_wavs', { sources: sounds, name, folder }), 'sound')} saved`));
}

const ending = (path: string) => path.split('.').pop()!.toLowerCase();

/** Copies files into the library, and puts them on a target if there is one. */
export async function addSounds(files: string[], kind: Kind, target: string | null, set: string | null = null) {
  const still = samePack();
  await attempt(async () => {
    const items = await call('add_sounds', { kind, files, set });
    await refreshLibrary();
    if (!target) toast(`${plural(items.length, 'sound')} added to your library`);
    else if (still()) useSounds(target, items.flatMap((i) => i.sounds));
  });
}

export async function importPack(path: string) {
  await attempt(async () => {
    const pack = await call('import_pack', { path });
    await Promise.all([refreshPacks(), refreshLibrary()]);
    await openPack(pack.id);
    go('workbench', 'all');
    toast(`${pack.name} is open`);
  });
}

/** Screens that open files themselves say so here. */
export const openers: { pack?: (path: string) => void; clip?: (path: string) => void } = {};
/** A file waiting for a screen that is not on yet. */
export const waiting: { pack?: string; clip?: string } = {};

export function openPackFile(path: string) {
  if (openers.pack) return openers.pack(path);
  waiting.pack = path;
  go('packs');
}
export function openClipFile(path: string) {
  if (openers.clip) return openers.clip(path);
  waiting.clip = path;
  go('clips');
}

export async function dropped(files: string[], target: string | null) {
  // A box says what it is about, and opening something could change that behind it.
  if (boxOpen()) return toast('Finish what is on screen first, then open that file again.', { bad: true });
  const { game } = app();
  const [first] = files;
  const type = ending(first);
  if (type === 'soundpack' || type === 'json') return importPack(first);
  const sounds = files.filter((f) => SOUND_TYPES.includes(ending(f)));
  // On the clips page a recording is something to cut up.
  if (sounds.length === 1 && files.length === 1 && !target && openers.clip) return openers.clip(first);
  if (sounds.length) {
    const on = target && target !== 'all' && !volumeOnly(target, game) ? target : null;
    return addSounds(sounds, on ? targetKind(on) : 'other', on);
  }
  if (CLIP_TYPES.includes(type)) return openClipFile(first);
  if (PACK_TYPES.includes(type) || !/\.[a-z0-9]{1,5}$/i.test(first)) return openPackFile(first);
  if (type === 'rar' || type === '7z') return toast('Unzip that pack first, then drop its folder here.', { bad: true });
  toast(`Soundsmith cannot open .${type} files.`, { bad: true });
}

export const targetAt = (x: number, y: number) => document.elementFromPoint(x, y)?.closest<HTMLElement>('[data-drop]') ?? null;

/** Watches for files dragged in from Windows. */
export async function watchDrops(over: (el: HTMLElement | null, on: boolean) => void) {
  if (!inApp) return () => {};
  return getCurrentWebview().onDragDropEvent(({ payload }) => {
    if (payload.type === 'leave' || (payload.type !== 'drop' && boxOpen())) return over(null, false);
    const at = payload.type === 'enter' || payload.type === 'over' || payload.type === 'drop' ? payload.position.toLogical(devicePixelRatio) : null;
    const el = at && targetAt(at.x, at.y);
    if (payload.type !== 'drop') return over(el, true);
    over(null, false);
    if (payload.paths.length) void dropped(payload.paths, el?.dataset.drop ?? null);
  });
}
