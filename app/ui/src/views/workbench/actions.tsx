// What can be done to a target, offered on right-click everywhere it appears.

import { ClipboardPaste, Copy, Download, Hammer, RotateCcw, Save, VolumeX } from 'lucide-react';
import { call } from '../../lib/call';
import { toSource, voiceOf } from '../../lib/edit';
import { saveWav } from '../../lib/files';
import { copy, type Entry } from '../../lib/pack';
import { play } from '../../lib/player';
import { app, attempt, entryOf, refreshLibrary, setEntry, toast, toastChange, voicesName } from '../../lib/store';
import { canVary, isSlot, members, targetKind, targetName, volumeOnly } from '../../lib/targets';
import { askText } from '../../ui/ask';
import type { MenuItem } from '../../ui/Menu';
import { openInForge } from '../forge/state';

let copied: Entry | null = null;

/** A gun has one shot, so only the first of several variations fits on it. */
const fitting = (target: string, e: Entry): Entry => (e.type === 'sounds' && !canVary(target) && target !== 'reload' ? { ...e, voices: e.voices.slice(0, 1) } : e);

export function reset(target: string) {
  const { game } = app();
  const changed = setEntry(target, null);
  toastChange(`${targetName(target, game)} has GTA's own sound again`, changed);
}

export async function saveToLibrary(target: string) {
  const { pack, game } = app();
  const e = game && entryOf(pack, game, target);
  if (e?.type !== 'sounds') return;
  const name = await askText('Save to your library', voicesName(e.voices), 'Save', 'Keeps the finished sound, with everything you changed, so other packs can use it.');
  if (!name) return;
  await attempt(async () => {
    await call('save_sound', { kind: targetKind(target), name, sources: e.voices.map(toSource) });
    await refreshLibrary();
    toast(`${name} is in your library`);
  });
}

export async function exportWav(target: string, voice: number) {
  const { pack, game } = app();
  const e = game && entryOf(pack, game, target);
  if (e?.type !== 'sounds') return;
  await saveWav(`${targetName(target, game)} - ${voicesName([e.voices[voice]])}`, toSource(e.voices[voice]));
}

export function targetMenu(target: string, voice = 0): MenuItem[] {
  const { pack, game } = app();
  if (!game || target === 'all' || target === 'mixer') return [];
  const e = entryOf(pack, game, target);
  const some = members(game, target).some((k) => pack.set[k]);
  const fader = volumeOnly(target, game);
  const layers = e?.type === 'sounds' ? (e.voices[voice] ?? e.voices[0]).layers : [];
  const forged = layers.find((l) => l.file.startsWith('forge:'))?.file;
  const canPaste = copied && (copied.type === 'sounds' ? !fader : copied.type === 'mute' || isSlot(target));
  return [
    { label: 'Copy sound', icon: <Copy size={14} />, off: !e, run: () => { copied = copy(e); toast('Copied'); } },
    { label: 'Paste sound', icon: <ClipboardPaste size={14} />, off: !canPaste, run: () => setEntry(target, fitting(target, copied!)) },
    null,
    ...(forged ? [{ label: 'Open in Forge', icon: <Hammer size={14} />, run: () => void openInForge(forged, target) }] : []),
    { label: 'Save to library', icon: <Save size={14} />, off: e?.type !== 'sounds', run: () => void saveToLibrary(target) },
    { label: 'Export as WAV', icon: <Download size={14} />, off: e?.type !== 'sounds', run: () => void exportWav(target, voice) },
    null,
    { label: 'Silence', icon: <VolumeX size={14} />, off: e?.type === 'mute', run: () => setEntry(target, { type: 'mute' }) },
    { label: "Use GTA's own sound", icon: <RotateCcw size={14} />, off: !some, run: () => reset(target) },
  ];
}

/** Plays what a target sounds like now: its new sound, or the game's own as loud as it was set. */
export function hear(target: string, id = `target:${target}`) {
  const { pack, game } = app();
  if (!game) return;
  const e = entryOf(pack, game, target);
  if (e?.type === 'sounds') {
    const source = toSource(e.voices[Math.floor(Math.random() * e.voices.length)]);
    return attempt(() => play(id, () => call('render', { source }), JSON.stringify(source)));
  }
  const key = members(game, target)[0];
  if (e?.type === 'gain') return attempt(() => play(id, () => call('event', { spec: { name: '', changes: [{ slot: key, gain_db: e.db }] }, slot: key, take: 0 }), `gain:${key}:${e.db}`));
  if (e?.type !== 'mute') return attempt(() => play(id, () => call('original', { target: key, take: 0 }), `original:${key}:0`));
}
export const hearSound = (id: string) => attempt(() => play(`target:${id}`, () => call('render', { source: toSource(voiceOf(id)) }), JSON.stringify(id)));
