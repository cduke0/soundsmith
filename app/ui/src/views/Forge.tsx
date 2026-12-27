import { Crosshair, Dices, Play, Repeat, Save, Square } from 'lucide-react';
import { useEffect, useState } from 'react';
import type { ForgeModel, Recipe } from '../lib/api';
import { singleKey } from '../lib/page';
import { saveSettings, useApp } from '../lib/store';
import { Btn } from '../ui/controls';
import { usePlaying } from '../ui/hooks';
import { Knob } from '../ui/Knob';
import { Pads } from './forge/Pads';
import { Past } from './forge/Past';
import { PAD_COLUMNS, PADS, takeOf, TAKES } from './forge/recipe';
import { SaveSound } from './forge/SaveSound';
import { Screen } from './forge/Screen';
import { HEAR, hearPad, keepPad, loadModels, modelOf, newTake, nowOf, quiet, reroll, reset, surprise, toggle, turn, useForge } from './forge/state';
import { UseOn } from './forge/UseOn';
import '../styles/workbench.css';
import '../styles/forge.css';

const STEP: Record<string, number> = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: PAD_COLUMNS, ArrowUp: -PAD_COLUMNS };

function useKeys() {
  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      if (!singleKey(e)) return;
      const el = e.target as HTMLElement;
      // Someone moving with Tab expects these to press the button they are on.
      if ((e.key === ' ' || e.key === 'Enter') && el.matches?.('button:focus-visible')) return;
      const key = e.key.toLowerCase();
      const pad = e.key in STEP ? (useForge.getState().pad ?? -1) + STEP[e.key] : key >= '1' && key <= String(PADS) ? +key - 1 : null;
      if (pad != null) {
        const to = Math.max(0, pad);
        if (to >= PADS) return;
        void hearPad(to);
        // The focus goes along when it is on the pads.
        el.closest?.('.pad-grid')?.querySelectorAll<HTMLElement>('.pad-main')[to]?.focus();
      } else if (key === ' ') toggle();
      else if (key === 'enter') keepPad();
      else if (key === 'r') void surprise();
      else if (key === 't') newTake();
      else if (key === 'm') reroll();
      else return;
      e.preventDefault();
    };
    addEventListener('keydown', keys);
    return () => {
      removeEventListener('keydown', keys);
      quiet();
    };
  }, []);
}
export default function Forge() {
  const model = useForge(modelOf);
  const now = useForge(nowOf);
  useKeys();
  const failed = useForge((s) => s.models?.length === 0);
  useEffect(() => void loadModels(), []);
  if (failed) return <main className="page center"><h1>The forge did not open</h1><button className="btn key" onClick={() => void loadModels()}>Try again</button></main>;
  if (!model || !now) return <main className="page" aria-busy="true" />;
  return (
    <main className="workbench forge">
      <Past />
      <Bench model={model} recipe={now.recipe} />
      <Pads model={model} recipe={now.recipe} />
    </main>
  );
}

const percent = (v: number) => `${Math.round(v * 100)}%`;

function Bench({ model, recipe }: { model: ForgeModel; recipe: Recipe }) {
  const playing = usePlaying() === HEAR;
  const autoPlay = useApp((s) => s.settings.auto_play);
  const [box, setBox] = useState<'use' | 'save' | null>(null);
  const plain = model.params.every((p) => Math.abs(recipe.values[p.key] - p.default) < 0.005);
  const count = model.params.length;
  return (
    <div className="bench">
      <header className="editor-head">
        <div className="grow">
          <h1>{model.label}</h1>
          <p className="dim">Made from scratch on your PC, so it is yours to use and share.</p>
        </div>
        <div className="row">
          <Btn look="key big" keys="Space" tip="The sound as it is now" onClick={toggle}>
            {playing ? <Square size={13} fill="currentColor" /> : <Play size={15} fill="currentColor" />}Play
          </Btn>
          <Btn tip="Puts it on a gun, or on headshots, footsteps and the rest" onClick={() => setBox('use')}><Crosshair size={14} />Use on…</Btn>
          <Btn tip="Keeps it for other packs" onClick={() => setBox('save')}><Save size={14} />Save</Btn>
        </div>
      </header>

      <Screen recipe={recipe} label={`Take ${takeOf(recipe) + 1} of ${TAKES}`} />

      <section className="panel shape" aria-label="Shape">
        <div className="row">
          <Btn tip="A new sound of this kind" keys="R" onClick={() => void surprise()}><Dices size={15} />Surprise me</Btn>
          <Btn tip="The same gun, fired again" keys="T" onClick={newTake}><Repeat size={14} />New take</Btn>
          <span className="grow" />
          <Btn look={autoPlay ? 'tiny on' : 'tiny plain'} aria-pressed={autoPlay} tip="Plays the sound each time you change it" onClick={() => void saveSettings({ auto_play: !autoPlay })}>Play as I go</Btn>
          <Btn look="tiny plain" disabled={plain} tip="Puts every knob back in its starting place" onClick={reset}>Reset all</Btn>
        </div>
        <div className="dials" style={{ '--all': count, '--half': Math.ceil(count / 2) } as React.CSSProperties}>
          {model.params.map((p) => (
            <Knob key={p.key} name={p.label} hint={p.hint} value={recipe.values[p.key]} rest={p.default} min={0} max={1} step={0.02} show={percent} onChange={(v) => turn(p.key, v)} />
          ))}
        </div>
      </section>

      {box === 'use' && <UseOn model={model} recipe={recipe} onClose={() => setBox(null)} />}
      {box === 'save' && <SaveSound model={model} recipe={recipe} onClose={() => setBox(null)} />}
    </div>
  );
}
