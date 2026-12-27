import { Check, ChevronDown, Download, Play, Square } from 'lucide-react';
import { useRef, useState } from 'react';
import type { Kind } from '../../lib/api';
import { saveWav } from '../../lib/files';
import { clock, seconds } from '../../lib/format';
import { outlineOf, useOutline } from '../../lib/outlines';
import { kindName, useApp } from '../../lib/store';
import { isGun, members, targetName } from '../../lib/targets';
import { Btn, Slider } from '../../ui/controls';
import { useKept, usePlayhead, usePlaying } from '../../ui/hooks';
import { Wave } from '../../ui/Wave';
import { forgetSaved, freeName, guessAt, HEAR, saveCut, savedAs, setClean, setKind, toggleCut, useClip, useCut, useCutSource, useTicked, type Guess } from './state';
import { TargetPicker } from './TargetPicker';

export const KINDS: Kind[] = ['guns', 'headshots', 'hits', 'ragdoll', 'footsteps', 'reloads', 'other'];
const percent = (v: number) => (v ? `${Math.round(v * 100)}%` : 'Off');

export function KindPicker({ guess, kind, onPick }: { guess: Guess; kind: Kind; onPick?: () => void }) {
  return (
    <select className="field" value={kind} aria-label="Save as" data-tip="Where it shows up in your library" onChange={(e) => {
      setKind(guess, e.target.value as Kind);
      onPick?.();
    }}>
      {KINDS.map((k) => <option key={k} value={k}>{kindName[k]}</option>)}
    </select>
  );
}

/** Hearing, cleaning, naming and keeping the cut that is on the lower screen. */
export function CutPanel() {
  const cut = useClip((s) => s.cut);
  const clean = useClip((s) => s.clean);
  const guess = useClip(guessAt);
  const kind = useClip((s) => s.kinds[guess]);
  const base = useClip((s) => s.base);
  const saving = useClip((s) => s.saving);
  const library = useApp((s) => s.library);
  const kept = useClip((s) => savedAs(s, library, s.cut));
  const name = kept?.name ?? freeName(library, kind, base);
  const source = useCutSource();
  const several = useTicked().length > 0;
  const playing = usePlaying() === HEAR;
  const [typing, setTyping] = useState<string | null>(null);

  return (
    <section className="panel clip-cut" aria-label="This cut">
      <div className="clip-part">
        <div className="row">
          <h2 className="grow">This cut</h2>
          <span className="small dim">{seconds(cut.end - cut.start)} at {clock(cut.start)}</span>
        </div>
        <Finished />
        <div className="row">
          <Btn look="big" className="clip-play" keys="Space" tip="The cut as it will be saved" onClick={toggleCut}>
            {playing ? <Square size={13} fill="currentColor" /> : <Play size={15} fill="currentColor" />}{playing ? 'Stop' : 'Play'}
          </Btn>
          <label className="row grow clip-clean" data-tip="Takes out steady background noise. Every cut gets it.">
            <span className="dim">Clean</span>
            <Slider label="Clean" min={0} max={1} step={0.05} value={clean} show={percent} onChange={setClean} onReset={() => setClean(0)} />
            <span className="small dim">{percent(clean)}</span>
          </label>
        </div>
      </div>
      <div className="clip-part">
        <div className="row">
          <input
            className="field grow" value={typing ?? name} maxLength={60} spellCheck={false} aria-label="Name" data-tip="What it is called in your library"
            onFocus={(e) => {
              setTyping(e.target.value);
              requestAnimationFrame(() => e.target.select());
            }}
            onChange={(e) => {
              setTyping(e.target.value);
              useClip.setState({ base: e.target.value });
              forgetSaved();
            }}
            onBlur={() => setTyping(null)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' || e.key === 'Escape') e.currentTarget.blur();
              if (e.key === 'Enter') void saveCut();
            }}
          />
          <KindPicker guess={guess} kind={kept?.kind ?? kind} onPick={forgetSaved} />
        </div>
        <div className="clip-save">
          <Btn look={several || kept ? undefined : 'key'} keys="S" tip={kept ? 'This cut is in your library already' : 'Keeps the cut, so it is still there when the video is gone'} disabled={!!saving || !!kept} onClick={() => void saveCut()}>
            {kept ? <><Check size={14} />In your library</> : 'Save to library'}
          </Btn>
          <Btn look="icon" tip="Export the cut as WAV" onClick={() => void saveWav(name, source)}><Download size={15} /></Btn>
        </div>
        <UseOn busy={!!saving} />
      </div>
    </section>
  );
}

/** The cut with its fades and cleaning, the way it will sound. */
function Finished() {
  const source = useCutSource();
  const { outline } = useOutline(JSON.stringify(source), () => outlineOf(source, 160), 90);
  const share = usePlayhead(HEAR);
  return <span className="screen clip-finished"><Wave outline={outline} bars />{share != null && <i className="playhead" style={{ left: `${share * 100}%` }} />}</span>;
}

/** One click for the gun that was used last, and a list for the others. */
function UseOn({ busy }: { busy: boolean }) {
  const game = useApp((s) => s.game);
  const [last, setLast] = useKept<string | null>('clip-target', null);
  const [open, setOpen] = useState(false);
  const row = useRef<HTMLDivElement>(null);
  // A gun can be missing when the game was changed.
  const target = last && game && members(game, last).length && (!last.startsWith('WEAPON_') || isGun(last, game)) ? last : null;
  const name = target && targetName(target, game);
  return (
    <div className="clip-use" ref={row}>
      {target ? (
        <>
          <Btn keys="U" tip={`Saves the cut and puts it on ${name}`} disabled={busy} onClick={() => void useCut(target)}><span className="cut">Use on {name}</span></Btn>
          <Btn look="icon" tip="Use on something else" aria-haspopup="dialog" aria-expanded={open} disabled={busy} onClick={() => setOpen(true)}><ChevronDown size={15} /></Btn>
        </>
      ) : <Btn keys="U" tip="Saves the cut and puts it on a gun or another sound" aria-haspopup="dialog" aria-expanded={open} disabled={busy} onClick={() => setOpen(true)}>Use on a gun<ChevronDown size={14} /></Btn>}
      {open && (
        <TargetPicker
          near={row} onClose={() => setOpen(false)}
          onPick={(t) => {
            setLast(t);
            void useCut(t);
          }}
        />
      )}
    </div>
  );
}
