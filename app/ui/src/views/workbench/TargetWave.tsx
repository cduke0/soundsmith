import { toSource } from '../../lib/edit';
import { db } from '../../lib/format';
import { originalOutline, outlineOf, useOutline } from '../../lib/outlines';
import { entryOf, isMixed, useApp } from '../../lib/store';
import { members } from '../../lib/targets';
import { Wave } from '../../ui/Wave';
import { useMemo } from 'react';

export function useEntry(target: string) {
  const pack = useApp((s) => s.pack);
  const game = useApp((s) => s.game)!;
  return useMemo(() => ({ entry: entryOf(pack, game, target), mixed: isMixed(pack, game, target) }), [pack, game, target]);
}

/** A target's sound as a small picture. `own` also shows the game's sound, dimmed, when nothing is set. */
export function TargetWave({ target, slices = 48, own }: { target: string; slices?: number; own?: boolean }) {
  const { entry, mixed } = useEntry(target);
  const game = useApp((s) => s.game)!;
  const source = entry?.type === 'sounds' ? toSource(entry.voices[0]) : null;
  const first = members(game, target)[0];
  const key = source ? JSON.stringify(source) : own && !mixed && entry?.type !== 'mute' ? `own:${first}` : null;
  const { outline, error } = useOutline(key, () => (source ? outlineOf(source, slices) : originalOutline(first, slices)));
  if (error && source) return <span className="wave-gone" title={error}>Missing</span>;
  return <Wave outline={key ? outline : null} bars ghost={!source} />;
}

export function statusText(entry: ReturnType<typeof useEntry>['entry'], mixed: boolean): string {
  if (entry?.type === 'mute') return 'Silent';
  if (entry?.type === 'gain') return db(entry.db);
  return mixed ? 'Different sounds' : '';
}
