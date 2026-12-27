// A list of everything in the pack, to put a sound on. Grouped like the rack.

import { useEffect, useMemo, useRef, useState, type RefObject } from 'react';
import type { GunClass } from '../../lib/api';
import { useApp } from '../../lib/store';
import { members, targetName, volumeOnly } from '../../lib/targets';
import { SearchField } from '../../ui/controls';
import { rackSections } from '../workbench/sections';
import { TargetWave, useEntry } from '../workbench/TargetWave';

const EDGE = 8;

export function TargetPicker({ near, only, onPick, onClose }: {
  near: RefObject<HTMLElement | null>; only?: (target: string) => boolean; onPick: (target: string) => void; onClose: () => void;
}) {
  const game = useApp((s) => s.game)!;
  const ref = useRef<HTMLDivElement>(null);
  const [search, setSearch] = useState('');

  useEffect(() => {
    const el = ref.current!;
    el.showPopover();
    const r = near.current!.getBoundingClientRect();
    const { offsetWidth: w, offsetHeight: h } = el;
    const below = r.bottom + 4 + h < innerHeight - EDGE;
    el.style.left = `${Math.max(EDGE, Math.min(r.right - w, innerWidth - w - EDGE))}px`;
    el.style.top = `${below ? r.bottom + 4 : Math.max(EDGE, r.top - 4 - h)}px`;
    el.style.transformOrigin = below ? 'right top' : 'right bottom';
    el.querySelector('input')!.focus();
  }, [near]);

  const sections = useMemo(() => {
    const words = search.toLowerCase().split(/\s+/).filter(Boolean);
    const fits = (t: string) => {
      if (volumeOnly(t, game) || (only && !only(t))) return false;
      const text = [targetName(t, game), ...members(game, t).map((m) => targetName(m, game))].join(' ').toLowerCase();
      return words.every((w) => text.includes(w));
    };
    return rackSections(game)
      .map(({ title, rows }) => ({
        title,
        rows: rows.flatMap(({ target, inside }) => {
          const parent = target.startsWith('class:') ? (target.slice(6) as GunClass) : undefined;
          // While searching, "pistol" should list pistols, not "All pistols" first.
          const head = fits(target) && !(words.length && inside) ? [{ target, head: !!inside, inClass: undefined }] : [];
          return [...head, ...(inside ?? []).filter(fits).map((t) => ({ target: t, head: false, inClass: parent }))];
        }),
      }))
      .filter((s) => s.rows.length);
  }, [game, search, only]);

  const pick = (target: string) => {
    ref.current?.hidePopover();
    onPick(target);
  };
  return (
    <div
      ref={ref} className="menu clip-targets" popover="auto" role="dialog" aria-label="Use the sound on"
      onToggle={(e) => (e as unknown as ToggleEvent).newState === 'closed' && onClose()}
      onKeyDown={(e) => {
        e.stopPropagation();
        const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
        const all = [...ref.current!.querySelectorAll<HTMLElement>('.rack-row')];
        const on = all.indexOf(document.activeElement as HTMLElement);
        if (by) (on + by < 0 ? ref.current!.querySelector('input') : all[Math.min(on + by, all.length - 1)])?.focus();
        else if (e.key === 'Enter' && on < 0) all[0]?.click();
        else return;
        e.preventDefault();
      }}
    >
      <SearchField value={search} onChange={setSearch} placeholder="Find a gun or sound" />
      <div className="clip-targets-list">
        {sections.map(({ title, rows }) => (
          <section key={title}>
            <h3 className="rack-title">{title}</h3>
            {rows.map((r) => <Row key={r.target} {...r} onPick={() => pick(r.target)} />)}
          </section>
        ))}
        {!sections.length && <p className="faint" style={{ padding: 12 }}>Nothing is called that.</p>}
      </div>
    </div>
  );
}

function Row({ target, head, inClass, onPick }: { target: string; head: boolean; inClass?: GunClass; onPick: () => void }) {
  const game = useApp((s) => s.game);
  const { entry } = useEntry(target);
  return (
    <button type="button" className={`rack-row ${head ? 'clip-head-row' : ''}`} onClick={onPick}>
      <span className="grow cut">{targetName(target, game, inClass)}</span>
      {entry?.type === 'sounds' && <span className="rack-wave"><TargetWave target={target} slices={20} /></span>}
    </button>
  );
}
