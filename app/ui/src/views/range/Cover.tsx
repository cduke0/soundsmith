// What is shown while the scene loads: the sound of the gun that waits there,
// lit as far as the scene is.

import { useEffect, useRef, useState } from 'react';
import { toSource } from '../../lib/edit';
import { originalOutline, outlineOf, useOutline } from '../../lib/outlines';
import { useApp } from '../../lib/store';
import { members } from '../../lib/targets';
import { Wave } from '../../ui/Wave';
import { useEntry } from '../workbench/TargetWave';
import { glide } from './loading';
import { loading } from './Stage';

/** What takes less time than this is not worth a word, in ms. */
const SOON = 150;
/** As long as the fade in the style sheet, in ms. */
const FADE = 320;
const SLICES = 96;

/** `target` is what the gun is called in a pack. */
export function Cover({ on, target }: { on: boolean; target: string }) {
  const [phase, setPhase] = useState<'off' | 'on' | 'out'>('off');
  useEffect(() => {
    if (on) {
      const soon = setTimeout(() => setPhase('on'), loading.fresh ? 0 : SOON);
      return () => clearTimeout(soon);
    }
    setPhase((p) => (p === 'on' ? 'out' : p));
    const gone = setTimeout(() => setPhase('off'), FADE);
    return () => clearTimeout(gone);
  }, [on]);
  return phase === 'off' ? null : <Bar target={target} out={phase === 'out'} />;
}

function Bar({ target, out }: { target: string; out: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const lit = useRef<HTMLDivElement>(null);
  const percent = useRef<HTMLSpanElement>(null);
  const [, changed] = useState(0);
  const { entry } = useEntry(target);
  const game = useApp((s) => s.game)!;
  const source = entry?.type === 'sounds' ? toSource(entry.voices[0]) : null;
  const gun = members(game, target)[0];
  const { outline } = useOutline(source ? JSON.stringify(source) : `own:${gun}`, () => (source ? outlineOf(source, SLICES) : originalOutline(gun, SLICES)));

  useEffect(() => {
    let last = performance.now();
    let frame = 0;
    let said = -1;
    const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
    loading.onChange = () => changed((n) => n + 1);
    loading.watched = true;
    const draw = (now: number) => {
      frame = requestAnimationFrame(draw);
      const seconds = Math.min(0.1, Math.max(0, now - last) / 1000);
      last = now;
      const shown = (loading.shown = glide(loading.shown, loading, seconds));
      // Only moves, so it stays smooth whatever else is going on. The picture inside moves back and seems to stand still.
      if (!lit.current) return;
      const left = (1 - (calm ? Math.floor(shown * 20) / 20 : shown)) * 100;
      for (const el of lit.current.querySelectorAll<HTMLElement>('.cover-lit')) {
        el.style.transform = `translateX(${-left}%)`;
        (el.firstElementChild as HTMLElement).style.transform = `translateX(${left}%)`;
      }
      const whole = Math.floor(shown * 100);
      if (whole !== said) {
        said = whole;
        percent.current!.textContent = `${whole} %`;
        box.current!.setAttribute('aria-valuenow', String(whole));
      }
      if (shown >= 1) loading.arrive();
    };
    frame = requestAnimationFrame(draw);
    return () => {
      cancelAnimationFrame(frame);
      loading.onChange = () => {};
      loading.watched = false;
      loading.arrive();
    };
  }, []);

  return (
    <div className={`cover ${out ? 'out' : ''}`}>
      <div ref={box} role="progressbar" aria-label="Loading the range" aria-valuemin={0} aria-valuemax={100} aria-valuetext={loading.name}>
        <div ref={lit} className="cover-bar">
          <div className="cover-wave">
            <Wave outline={outline} bars ghost />
            <div className="cover-lit"><Wave outline={outline} bars /></div>
          </div>
          <div className="cover-line"><div className="cover-lit"><i /></div></div>
        </div>
      </div>
      <p className="cover-words">
        <span className="grow" aria-live="polite">{loading.name}</span>
        <span ref={percent} aria-hidden="true" />
      </p>
      <p className="cover-note">{loading.firstLook ? 'This happens once, and again after an update of the game.' : ' '}</p>
    </div>
  );
}
