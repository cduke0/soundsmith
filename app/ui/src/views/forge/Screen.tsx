import { useEffect, useRef, useState } from 'react';
import type { Outline, Recipe, SoundId } from '../../lib/api';
import { seconds } from '../../lib/format';
import { outlineOf } from '../../lib/outlines';
import { usePlayhead } from '../../ui/hooks';
import { Wave } from '../../ui/Wave';
import { forgeId } from './recipe';
import { HEAR } from './state';

const EVERY = 60;
const SPANS = [0.1, 0.2, 0.3, 0.4, 0.5, 0.75, 1, 1.5, 2, 3, 4, 6, 8, 12];

/**
 * Redraws while a knob is still turning. Only one drawing is asked for at a
 * time, and the next is always of the newest sound.
 */
function useLive(id: SoundId, slices: number) {
  const [state, set] = useState<{ outline: Outline | null; error: string | null }>({ outline: null, error: null });
  const want = useRef<SoundId | null>(id);
  const busy = useRef(false);
  useEffect(() => {
    want.current = id;
    if (busy.current) return;
    busy.current = true;
    void (async () => {
      for (let next: SoundId | null = null; want.current && want.current !== next; ) {
        next = want.current;
        try {
          const outline = await outlineOf(next, slices);
          if (want.current) set({ outline, error: null });
        } catch (e) {
          if (want.current === next) set({ outline: null, error: (e as Error).message });
        }
        await new Promise((r) => setTimeout(r, EVERY));
      }
      busy.current = false;
    })();
  }, [id, slices]);
  useEffect(() => () => void (want.current = null), []);
  return state;
}

/** The sound against a ruler, so a longer one also looks longer. */
export function Screen({ recipe, label }: { recipe: Recipe; label: string }) {
  const { outline, error } = useLive(forgeId(recipe), 900);
  const head = usePlayhead(HEAR);
  const span = SPANS.find((s) => s >= (outline?.seconds ?? 0)) ?? outline!.seconds;
  const wide = outline ? outline.seconds / span : 1;
  const ticks = Array.from({ length: 5 }, (_, i) => (span * i) / 5);
  return (
    <div className="screen forge-screen">
      {error && <p className="screen-note">{error}</p>}
      <div className="forge-wave" style={{ width: `${wide * 100}%` }}>
        <Wave outline={outline} />
        {head != null && <i className="playhead" style={{ left: `${head * 100}%` }} />}
      </div>
      {outline && (
        <>
          <div className="forge-read"><strong>{seconds(outline.seconds)}</strong><span>{label}</span></div>
          <div className="ruler" aria-hidden="true">{ticks.map((t) => <span key={t} style={{ left: `${(t / span) * 100}%` }}>{span <= 1 ? `${Math.round(t * 1000)} ms` : `${+t.toFixed(2)} s`}</span>)}</div>
        </>
      )}
    </div>
  );
}
