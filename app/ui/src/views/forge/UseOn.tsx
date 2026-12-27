import { useEffect, useMemo, useRef, useState } from 'react';
import type { ForgeModel, GunClass, Recipe } from '../../lib/api';
import { app, useApp, useSounds } from '../../lib/store';
import { canVary, className, members, targetKind, targetName, volumeOnly } from '../../lib/targets';
import { Btn, Dialog, SearchField, Segmented } from '../../ui/controls';
import { rackSections } from '../workbench/sections';
import { statusText, TargetWave, useEntry } from '../workbench/TargetWave';
import { COUNTS, forgeId, takesFrom, usualCount, type Count } from './recipe';
import { nowOf, usedOn, useForge } from './state';

interface Group {
  title: string;
  inClass?: GunClass;
  targets: string[];
}

/** The rack's list, with each class as a group of its own. */
function useGroups(): Group[] {
  const game = useApp((s) => s.game)!;
  return useMemo(
    () =>
      rackSections(game)
        .flatMap(({ title, rows }): Group[] =>
          title === 'Guns'
            ? rows.map((r) => {
                const inClass = r.target.slice(6) as GunClass;
                return { title: className(inClass), inClass, targets: [r.target, ...(r.inside ?? [])] };
              })
            : [{ title, targets: rows.flatMap((r) => [r.target, ...(r.inside ?? [])]) }],
        )
        .map((g) => ({ ...g, targets: g.targets.filter((t) => !volumeOnly(t, game)) }))
        .filter((g) => g.targets.length),
    [game],
  );
}

export function UseOn({ model, recipe, onClose }: { model: ForgeModel; recipe: Recipe; onClose: () => void }) {
  const game = useApp((s) => s.game)!;
  const groups = useGroups();
  const [search, setSearch] = useState('');
  const [count, setCount] = useState<Count | null>(null);
  const [picked, setPicked] = useState(() => {
    const all = groups.flatMap((g) => g.targets);
    const before = nowOf(useForge.getState())?.on;
    if (before && all.includes(before)) return before;
    // What is open in the workbench is the next best guess, if this kind of sound goes there.
    const fits = all.filter((t) => targetKind(t) === model.kind);
    return fits.find((t) => t === app().target) ?? fits[0] ?? all[0];
  });
  const box = useRef<HTMLDivElement>(null);
  const opened = useRef(false);

  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  const shown = groups
    .map((g) => ({
      ...g,
      targets: g.targets.filter((t) => {
        const names = members(game, t).map((m) => targetName(m, game));
        const text = [targetName(t, game, g.inClass), g.title, ...(t.startsWith('class:') ? [] : names)].join(' ').toLowerCase();
        return words.every((w) => text.includes(w));
      }),
    }))
    .filter((g) => g.targets.length);
  // A gun can be in two classes, so a row is its class and its target.
  const rows = shown.flatMap((g) => g.targets.map((target) => ({ target, key: `${g.title}|${target}` })));
  const target = rows.some((r) => r.target === picked) ? picked : rows[0]?.target;
  const varies = !!target && canVary(target);
  const takes = count ?? usualCount(model.kind);

  useEffect(() => {
    const row = box.current!.querySelector('[aria-selected=true]');
    void row?.scrollIntoView({ block: opened.current ? 'nearest' : 'center' });
    opened.current = true;
  }, [target]);

  function step(by: number) {
    const i = rows.findIndex((r) => r.target === target);
    let next = i + by;
    while (rows[next]?.target === target) next += by;
    if (rows[next]) setPicked(rows[next].target);
  }
  function use(on = target) {
    if (!on) return;
    useSounds(on, takesFrom(recipe, canVary(on) ? +takes : 1).map(forgeId));
    usedOn(on);
    onClose();
  }

  return (
    <Dialog onClose={onClose} label="Use this sound">
      <div
        className="use-on"
        onKeyDown={(e) => {
          const el = e.target as Element;
          if (el.closest('.foot') && !(e.key === 'Enter' && el.closest('.takes'))) return;
          if (e.key === 'ArrowDown') step(1);
          else if (e.key === 'ArrowUp') step(-1);
          else if (e.key === 'Enter') use();
          else return;
          e.preventDefault();
        }}
      >
        <h2>Use this sound on</h2>
        <SearchField value={search} onChange={setSearch} placeholder="Find a gun or sound" list={['use-list', target && `use-${target}`]} />
        <div ref={box} id="use-list" className="use-list" role="listbox" aria-label="Guns and sounds" tabIndex={-1}>
          {shown.map((g) => (
            <section key={g.title}>
              <h3 className="rack-title">{g.title}</h3>
              {g.targets.map((t) => <Row key={t} target={t} inClass={g.inClass} on={t === target} onPick={() => setPicked(t)} onUse={() => use(t)} />)}
            </section>
          ))}
          {!shown.length && <p className="faint empty">Nothing is called that.</p>}
        </div>
        <div className="foot">
          <div className="grow takes">
            {varies && <Segmented label="How many" value={takes} options={COUNTS} onChange={setCount} />}
          </div>
          <Btn onClick={onClose}>Cancel</Btn>
          <Btn look="key" disabled={!target} onClick={() => use()}>Use</Btn>
        </div>
        <p className="small faint">{varies ? 'With several takes the game plays a different one each time.' : 'It goes in your pack, and you can still change it here later.'}</p>
      </div>
    </Dialog>
  );
}

function Row({ target, inClass, on, onPick, onUse }: { target: string; inClass?: GunClass; on: boolean; onPick: () => void; onUse: () => void }) {
  const game = useApp((s) => s.game)!;
  const { entry, mixed } = useEntry(target);
  const name = targetName(target, game, inClass);
  return (
    <div id={`use-${target}`} role="option" aria-selected={on} className={`rack-row ${on ? 'on' : ''}`} onClick={onPick} onDoubleClick={onUse}>
      <span className="grow cut" title={name}>{name}</span>
      {entry?.type === 'sounds' ? <span className="rack-wave"><TargetWave target={target} slices={20} /></span> : <span className="small faint">{statusText(entry, mixed)}</span>}
    </div>
  );
}
