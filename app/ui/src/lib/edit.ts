// Settings of a sound: what they are, and what "nothing changed" looks like.

import type { Edit, Layer, SoundId, Source } from './api';

export const PLAIN: Readonly<Edit> = {
  start: 0, end: null, pitch: 0, bass_db: 0, mid_db: 0, treble_db: 0, low_cut: 0, high_cut: 0,
  punch: 0, drive: 0, room: 0, clean: 0, reverse: false, fade_in: 0, fade_out: 0, volume_db: 0, loudness_db: null,
};

export interface VoiceLayer {
  file: SoundId;
  edit: Edit;
  /** Seconds after the sound starts. */
  at: number;
}

/** One finished sound: its layers, then settings for the whole. */
export interface Voice {
  layers: VoiceLayer[];
  edit: Edit;
}

export const plainEdit = (): Edit => ({ ...PLAIN });
export const isPlain = (e: Edit) => (Object.keys(PLAIN) as (keyof Edit)[]).every((k) => e[k] === PLAIN[k]);
export const fullLayer = (l: Layer): VoiceLayer => ({ file: l.file, edit: { ...PLAIN, ...l.edit }, at: l.at ?? 0 });

/** Only what differs from the defaults, so pack files stay short. */
export function slim(e: Edit): Partial<Edit> | undefined {
  const changed = Object.entries(e).filter(([k, v]) => v !== PLAIN[k as keyof Edit]);
  return changed.length ? (Object.fromEntries(changed) as Partial<Edit>) : undefined;
}

export function voiceOf(file: SoundId, edit: Partial<Edit> = {}): Voice {
  return { layers: [{ file, edit: { ...PLAIN, ...edit }, at: 0 }], edit: plainEdit() };
}

/** Whether only the list of layers can show all there is to it. */
export const isStacked = (v: Voice) => v.layers.length !== 1 || v.layers[0].at !== 0 || !isPlain(v.edit);

/** Settings that add up, and how far their knobs go. */
const ADD = { pitch: [-12, 12], bass_db: [-18, 18], mid_db: [-18, 18], treble_db: [-18, 18], volume_db: [-24, 18] } as const;

/** A layer's own settings with those of the whole on top, as close as one set of them gets. */
function folded(own: Edit, whole: Edit): Edit {
  const all = { ...whole, ...slim(own) };
  for (const [k, [low, high]] of Object.entries(ADD) as [keyof typeof ADD, readonly [number, number]][]) all[k] = Math.min(high, Math.max(low, own[k] + whole[k]));
  all.reverse = own.reverse !== whole.reverse;
  // Matching the loudness of the whole made up for any volume before it.
  if (whole.loudness_db != null) Object.assign(all, { loudness_db: whole.loudness_db, volume_db: whole.volume_db });
  // The whole was trimmed with the other layers in it, so that could leave nothing of this one.
  return { ...all, start: own.start, end: own.end };
}

/** Takes a layer out. The last one stays, because a sound needs something to play. */
export function dropLayer(v: Voice, i: number) {
  if (v.layers.length < 2 || !v.layers[i]) return;
  v.layers.splice(i, 1);
  if (v.layers.length > 1) return;
  // With one layer, nothing on screen shows a delay or settings for the whole.
  const [last] = v.layers;
  last.at = 0;
  last.edit = folded(last.edit, v.edit);
  v.edit = plainEdit();
}

export function toVoice(s: Source): Voice {
  if (typeof s === 'string') return voiceOf(s);
  if ('layers' in s) return { layers: s.layers.map(fullLayer), edit: { ...PLAIN, ...s.edit } };
  return voiceOf(s.file, s.edit);
}

export function toSource(v: Voice): Source {
  const [first] = v.layers;
  if (v.layers.length === 1 && isPlain(v.edit) && first.at === 0) {
    const edit = slim(first.edit);
    return edit ? { file: first.file, edit } : first.file;
  }
  return {
    layers: v.layers.map((l) => ({ file: l.file, edit: slim(l.edit), at: l.at || undefined })),
    edit: slim(v.edit),
  };
}
