import { ArrowDown, ArrowUp, Shuffle } from 'lucide-react';
import { memo, useEffect, useMemo } from 'react';
import type { ForgeModel, Recipe } from '../../lib/api';
import { outlineOf, useOutline } from '../../lib/outlines';
import { Btn, Segmented } from '../../ui/controls';
import { usePlayhead } from '../../ui/hooks';
import { Wave } from '../../ui/Wave';
import { forgeId, movesText, neighbours, PAD_COLUMNS, type Far, type Move } from './recipe';
import { hearPad, keepPad, padHear, reroll, setFar, useForge, warm } from './state';

const FAR: [Far, string, string][] = [
  ['little', 'A little', 'Close to your sound'],
  ['more', 'More', 'Clearly different'],
  ['lot', 'A lot', 'Hardly the same gun any more'],
];
/** The pads wait for a knob to rest, so the big screen stays quick. */
const REST = 260;

/** Neighbours of the sound, to go further by ear. */
export function Pads({ model, recipe }: { model: ForgeModel; recipe: Recipe }) {
  const { roll, far, pad } = useForge();
  const near = useMemo(() => neighbours(model, recipe, roll, far).map((n) => ({ id: forgeId(n.recipe), moves: n.moves })), [model, recipe, roll, far]);
  useEffect(() => {
    let current = true;
    const timer = setTimeout(() => void warm(near.map((n) => n.id), () => current), REST * 2);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [near]);

  return (
    <aside className="panel pads" aria-label="Mutations">
      <div className="pads-top">
        <h2>Mutations</h2>
        <p className="small dim">Eight ways your sound could go. Hear them with <kbd>1</kbd> to <kbd>8</kbd>, keep one with <kbd>Enter</kbd>, and go on from there.</p>
        <div className="row">
          <Segmented full label="How different" value={far} options={FAR} onChange={setFar} />
          <Btn look="icon" tip="Eight others" keys="M" onClick={reroll}><Shuffle size={14} /></Btn>
        </div>
      </div>
      <div className="pad-grid" role="group" aria-label="Mutations of the sound" style={{ '--columns': PAD_COLUMNS } as React.CSSProperties}>
        {near.map((n, i) => <Pad key={i} i={i} id={n.id} moves={n.moves} on={pad === i} />)}
      </div>
    </aside>
  );
}

const Pad = memo(function Pad({ i, id, moves, on }: { i: number; id: string; moves: Move[]; on: boolean }) {
  const { outline, error } = useOutline(id, () => outlineOf(id, 120), REST);
  const head = usePlayhead(padHear(i));
  return (
    <div className={`pad ${on ? 'on' : ''}`}>
      <button
        type="button" className="pad-main" aria-pressed={on} aria-label={`${i + 1}: ${movesText(moves)}`} aria-keyshortcuts={`${i + 1}`}
        onClick={() => void hearPad(i)} onDoubleClick={() => keepPad(i)}
        onKeyDown={(e) => {
          // On the pad that was just heard, Enter keeps it.
          if (e.key !== 'Enter' || !on) return;
          e.preventDefault();
          e.stopPropagation();
          keepPad(i);
        }}
      >
        <span className="screen pad-screen">
          <Wave outline={outline} bars />
          {head != null && <i className="playhead" style={{ left: `${head * 100}%` }} />}
        </span>
        <span className="pad-text small">
          <b>{i + 1}</b>
          {error ? 'Cannot be made' : (
            <span className="grow">{moves.map((m) => <span key={m.label} className="pad-move"><span className="cut">{m.label}</span>{m.up ? <ArrowUp size={12} /> : <ArrowDown size={12} />}</span>)}</span>
          )}
        </span>
      </button>
      {on && <Btn look="key tiny" className="pad-keep" tip="Go on from this one" keys="Enter" onClick={() => keepPad(i)}>Keep</Btn>}
    </div>
  );
});
