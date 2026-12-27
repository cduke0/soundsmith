import { Check, ChevronDown, LoaderCircle } from 'lucide-react';
import { memo, useDeferredValue, useEffect, useRef, useState, useMemo } from 'react';
import type { Moment } from '../../lib/api';
import { clock, plural, seconds } from '../../lib/format';
import { useOutline } from '../../lib/outlines';
import { useApp } from '../../lib/store';
import { canVary } from '../../lib/targets';
import { Btn, Segmented } from '../../ui/controls';
import { MenuButton } from '../../ui/Menu';
import { Wave } from '../../ui/Wave';
import { KindPicker } from './CutPanel';
import { cutOf,
  choose, firstNumber, guessOf, hearCut, partOutline, saveSet, savedMoment, saveTicked, setTicks, tickTo, toggleTick, useClip, useSet, useShown, useTicked,
  type Amount, type Guess, type Look,
} from './state';
import { TargetPicker } from './TargetPicker';
import { Tick } from './Tick';

const LOOKS: [Look, string][] = [['shot', 'Gunshots'], ['ding', 'Headshots'], ['all', 'All']];
const AMOUNTS: [Amount, string, string][] = [
  ['few', 'Fewer', 'Only the loudest and most sudden sounds'], ['normal', 'Normal', 'Clear shots and hits'], ['more', 'More', 'Quiet sounds as well'],
];
const GUESS: Record<Guess, string> = { shot: 'Gunshot', ding: 'Headshot', other: 'Sound' };
const ROW = 46;
const EXTRA = 6;

export function Moments() {
  const { file, moments } = useClip((s) => s.clip!);
  const look = useClip((s) => s.look);
  const amount = useClip((s) => s.amount);
  // The list may trail a little while someone drags through the whole clip.
  const at = useDeferredValue(useClip((s) => s.at));
  const list = useShown();
  const ticked = useTicked();
  const box = useRef<HTMLDivElement>(null);
  const [top, setTop] = useState(0);
  const [height, setHeight] = useState(600);
  /** Where a click with Shift starts from. */
  const anchor = useRef<number | null>(null);

  useEffect(() => {
    const el = box.current!;
    const resized = new ResizeObserver(() => setHeight(el.clientHeight));
    resized.observe(el);
    return () => resized.disconnect();
  }, []);
  // Keeps the chosen moment in sight while stepping, and when the filter changes.
  useEffect(() => {
    const el = box.current!;
    const y = at == null ? -1 : list.indexOf(at) * ROW;
    if (y < 0) return;
    const over = Math.max(el.scrollTop - y, y + ROW - el.scrollTop - el.clientHeight);
    // One step moves the list by a row. A jump puts the moment in the middle.
    if (over > ROW) el.scrollTop = y - (el.clientHeight - ROW) / 2;
    else if (over > 0) el.scrollTop += y < el.scrollTop ? -over : over;
  }, [at, list, height]);

  function press(i: number, e: React.MouseEvent, onTick = false) {
    if (e.shiftKey && (anchor.current ?? at) != null) {
      tickTo(anchor.current ?? at!, i);
      return;
    }
    anchor.current = i;
    if (onTick || e.ctrlKey) return toggleTick(i);
    choose(i);
    void hearCut();
  }
  const first = Math.max(0, Math.floor(top / ROW) - EXTRA);
  const visible = list.slice(first, first + Math.ceil(height / ROW) + EXTRA * 2);
  const every = list.length > 0 && ticked.length === list.length;

  return (
    <aside className="panel clip-moments" aria-label="Moments">
      <div className="clip-moments-top">
        <Segmented full label="What to show" value={look} options={LOOKS} onChange={(l) => useClip.setState({ look: l })} />
        <Segmented full label="How many" value={amount} options={AMOUNTS} onChange={(a) => useClip.setState({ amount: a })} />
        <label className="row clip-all">
          <Tick checked={every} some={ticked.length > 0 && !every} disabled={!list.length} onChange={() => setTicks((t) => list.forEach((i) => (every ? t.delete(i) : t.add(i))))} aria-label="Tick all" />
          <span className="grow">{ticked.length ? `${ticked.length} of ${list.length} ticked` : plural(list.length, 'moment')}</span>
          <span className="small faint" data-tip="J and K step through them, and X ticks the one you are on">{ticked.length ? 'Shift ticks a range' : 'Tick to save many'}</span>
        </label>
      </div>
      <div
        ref={box} className="clip-list" role="listbox" aria-label="Moments" aria-multiselectable="true" tabIndex={0} aria-activedescendant={at != null ? `moment-${at}` : undefined}
        onScroll={(e) => setTop(e.currentTarget.scrollTop)}
      >
        <div style={{ height: list.length * ROW, position: 'relative' }}>
          {visible.map((i, n) => (
            <Row key={i} i={i} file={file} moment={moments[i]} y={(first + n) * ROW} on={i === at} ticked={ticked.includes(i)} onPress={press} />
          ))}
        </div>
        {!list.length && <None look={look} amount={amount} any={moments.length > 0} />}
      </div>
      {ticked.length > 0 && <Keep list={ticked} />}
    </aside>
  );
}

const Row = memo(function Row({ i, file, moment, y, on, ticked, onPress }: {
  i: number; file: string; moment: Moment; y: number; on: boolean; ticked: boolean; onPress: (i: number, e: React.MouseEvent, onTick?: boolean) => void;
}) {
  const library = useApp((s) => s.library);
  const changed = useClip((s) => s.changed[i]);
  const saved = useClip((s) => !!savedMoment(s, library, i));
  const clip = useClip((s) => s.clip);
  const { start, end } = useMemo(() => cutOf({ clip, changed: changed ? { [i]: changed } : {} }, i), [clip, changed, i]);
  const { outline } = useOutline(`${file}|${start}|${end}`, () => partOutline(file, 40, start, end), 40);
  return (
    <div
      id={`moment-${i}`} role="option" aria-selected={on} aria-checked={ticked} className={`sound-row clip-row ${on ? 'on' : ''}`} style={{ transform: `translateY(${y}px)` }}
      onClick={(e) => onPress(i, e)}
    >
      <span className="clip-tick" onClick={(e) => { e.stopPropagation(); onPress(i, e, true); }}><Tick checked={ticked} readOnly tabIndex={-1} aria-hidden="true" /></span>
      <span className="sound-wave"><Wave outline={outline} bars /></span>
      <span className="grow">
        <span className="sound-name">{clock(moment.start)}</span>
        <span className="small faint">{GUESS[moment.kind]}, {seconds(end - start)}</span>
      </span>
      {saved && <Check size={14} className="clip-saved" aria-label="In your library" />}
    </div>
  );
});

function None({ look, amount, any }: { look: Look; amount: Amount; any: boolean }) {
  return (
    <div className="empty stack">
      <p className="dim">
        {!any ? 'No loud moments in this clip. Drag across the big wave to cut out a part yourself.'
          : look === 'all' ? 'Nothing here is that loud.' : `Nothing here sounds like a ${look === 'shot' ? 'gunshot' : 'headshot'}.`}
      </p>
      {any && (
        <div className="row">
          {look !== 'all' && <Btn look="tiny" onClick={() => useClip.setState({ look: 'all' })}>Show all</Btn>}
          {amount !== 'more' && <Btn look="tiny" onClick={() => useClip.setState({ amount: 'more' })}>Show quieter ones</Btn>}
        </div>
      )}
    </div>
  );
}

/** Saves everything that is ticked, in one go. */
function Keep({ list }: { list: number[] }) {
  const guess = useClip((s) => guessOf(s, list));
  const kind = useClip((s) => s.kinds[guess]);
  const base = useClip((s) => s.base);
  const saving = useClip((s) => s.saving);
  const library = useApp((s) => s.library);
  const [picking, setPicking] = useState(false);
  const foot = useRef<HTMLDivElement>(null);
  const from = firstNumber(library, kind, base);
  const name = base.trim() || 'Cut';
  return (
    <div className="clip-keep" ref={foot}>
      <div className="row">
        <input className="field grow" value={base} maxLength={50} spellCheck={false} aria-label="Name for all of them" onChange={(e) => useClip.setState({ base: e.target.value })} />
        <KindPicker guess={guess} kind={kind} />
      </div>
      <p className="small faint cut">{list.length > 1 ? `Saved as ${name} ${from} to ${from + list.length - 1}` : `Saved as ${name} ${from}`}</p>
      <div className="row">
        <Btn look="key" className="grow" disabled={!!saving} onClick={() => void saveTicked(list, kind)}>
          {saving ? <><LoaderCircle size={14} className="spin" />{saving.of > 1 ? `Saving ${Math.min(saving.done + 1, saving.of)} of ${saving.of}` : 'Saving'}</> : `Save ${list.length} to library`}
        </Btn>
        <MenuButton
          look="icon" tip="Keep them together" disabled={!!saving || list.length < 2}
          items={() => [
            { label: 'Save as one set that plays in turn', run: () => void saveSet(list, kind) },
            { label: 'Use as variations on…', run: () => setPicking(true) },
          ]}
        ><ChevronDown size={15} /></MenuButton>
      </div>
      {picking && (
        <TargetPicker
          near={foot} only={canVary} onClose={() => setPicking(false)}
          onPick={(t) => void useSet(list, t)}
        />
      )}
    </div>
  );
}
