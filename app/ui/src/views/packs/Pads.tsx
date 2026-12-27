// The first few sounds of a pack as a row of small pads, each of which plays.

import { useEffect, useMemo, useState } from 'react';
import type { PackInfo, Source, Spec } from '../../lib/api';
import { call } from '../../lib/call';
import { toSource } from '../../lib/edit';
import { outlineOf, useOutline } from '../../lib/outlines';
import { fromSpec } from '../../lib/pack';
import { play, stop } from '../../lib/player';
import { app, attempt, useApp } from '../../lib/store';
import { targetName } from '../../lib/targets';
import { usePlaying } from '../../ui/hooks';
import { Wave } from '../../ui/Wave';

const MOST = 8;
/** The newest packs get a preview. Each one is a file to read. */
const PREVIEWS = 12;

interface Pad {
  name: string;
  source: Source;
}

/** One pad for each different sound. A class of guns often shares one. */
function padsOf(spec: Spec): Pad[] {
  const { game } = app();
  const pads = new Map<string, Pad>();
  for (const [target, entry] of Object.entries(fromSpec(spec, game).set)) {
    if (entry.type !== 'sounds') continue;
    const source = toSource(entry.voices[0]);
    const key = JSON.stringify(source);
    if (!pads.has(key)) pads.set(key, { name: targetName(target, game), source });
    if (pads.size === MOST) break;
  }
  return [...pads.values()];
}

// ---- Looking into packs that are not open ----

const known = new Map<string, { modified: number; spec: Spec }>();
let turn: Promise<unknown> = Promise.resolve();

export async function readPack({ id, modified }: PackInfo): Promise<Spec> {
  const had = known.get(id);
  return had?.modified === modified ? had.spec : call('read_pack', { id });
}

/** The changes of every pack in the list, read once until they are edited. */
export function useSpecs(): Record<string, Spec> {
  const packs = useApp((s) => s.packs);
  const open = useApp((s) => s.packId);
  const [specs, set] = useState<Record<string, Spec>>(() => Object.fromEntries([...known].map(([id, k]) => [id, k.spec])));
  useEffect(() => {
    let current = true;
    const missing = packs.slice(0, PREVIEWS).filter((p) => p.id !== open && p.changes > 0 && known.get(p.id)?.modified !== p.modified);
    if (missing.length) turn = turn.then(async () => {
      for (const p of missing) {
        const spec = await call('read_pack', { id: p.id }).catch(() => null);
        if (spec) known.set(p.id, { modified: p.modified, spec });
      }
      if (current) set(Object.fromEntries([...known].map(([id, k]) => [id, k.spec])));
    });
    return () => {
      current = false;
    };
  }, [packs, open]);
  return specs;
}

export function Pads({ id, spec }: { id: string; spec: Spec }) {
  const game = useApp((s) => s.game);
  const pads = useMemo(() => padsOf(spec), [spec, game]); // eslint-disable-line react-hooks/exhaustive-deps
  if (!pads.length) return null;
  return (
    <div className="screen pack-pads">
      {pads.map((p, i) => <PadButton key={i} id={`pack:${id}:${i}`} pad={p} />)}
    </div>
  );
}

function PadButton({ id, pad: { name, source } }: { id: string; pad: Pad }) {
  const key = JSON.stringify(source);
  const { outline } = useOutline(key, () => outlineOf(source, 24));
  const playing = usePlaying() === id;
  return (
    <button
      type="button" className={playing ? 'on' : ''} data-tip={name} aria-label={`Play ${name}`}
      onClick={() => (playing ? stop() : void attempt(() => play(id, () => call('render', { source }), key)))}
    ><Wave outline={outline} bars /></button>
  );
}
