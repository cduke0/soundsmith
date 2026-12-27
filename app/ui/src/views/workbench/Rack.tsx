import { ChevronRight, LayoutGrid, SlidersVertical } from 'lucide-react';
import { useMemo, useState } from 'react';
import type { GunClass } from '../../lib/api';
import { className, members, targetName, WHY_NOT } from '../../lib/targets';
import { app, select, useApp } from '../../lib/store';
import { SearchField } from '../../ui/controls';
import { useKept } from '../../ui/hooks';
import { Menu } from '../../ui/Menu';
import { targetMenu } from './actions';
import { rackSections } from './sections';
import { statusText, TargetWave, useEntry } from './TargetWave';

const rowName = (target: string) => {
  const { game } = app();
  if (target.startsWith('class:')) return className(target.slice(6) as GunClass);
  return targetName(target, game);
};

export function Rack() {
  const game = useApp((s) => s.game)!;
  const sections = useMemo(() => rackSections(game), [game]);
  const [search, setSearch] = useState('');
  const [folded, setFolded] = useKept<string[]>('rack-folded', ['reload']);
  const [menu, setMenu] = useState<{ target: string; x: number; y: number } | null>(null);
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  // Every gun in a group counts, so "mk ii" finds the card it is on.
  const fits = (t: string) => {
    const text = [rowName(t), ...members(game, t).map((m) => targetName(m, game))].join(' ').toLowerCase();
    return words.every((w) => text.includes(w));
  };
  const named = (name: string) => words.every((w) => name.toLowerCase().includes(w));
  // Guns without a page are only listed for someone who looks for them, with the reason.
  const locked = words.length ? game.guns.filter((g) => g.editable !== 'yes' && named(g.name)) : [];
  const found = locked.length > 0 || named('Whole pack') || named('Mixer') || sections.some((s) => s.rows.some((r) => (r.inside ?? [r.target]).some(fits)));
  const open = (e: React.MouseEvent, target: string) => {
    e.preventDefault();
    select(target);
    setMenu({ target, x: e.clientX, y: e.clientY });
  };

  return (
    <nav
      className="panel rack" aria-label="What to change"
      onKeyDown={(e) => {
        const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
        if (!by || (e.target as Element).tagName === 'INPUT') return;
        const rows = [...e.currentTarget.querySelectorAll<HTMLElement>('.rack-row')];
        const next = rows[rows.indexOf((e.target as Element).closest('.rack-row') as HTMLElement) + by];
        if (!next) return;
        e.preventDefault();
        next.focus();
        next.click();
      }}
    >
      <div className="rack-top"><SearchField value={search} onChange={setSearch} placeholder="Find a gun or sound" /></div>
      <div className="rack-list">
        {named('Whole pack') && <Special target="all" icon={<LayoutGrid size={15} />} name="Whole pack" />}
        {named('Mixer') && <Special target="mixer" icon={<SlidersVertical size={15} />} name="Mixer" />}
        {sections.map(({ title, rows }) => {
          const shown = rows
            .map((r) => ({ ...r, inside: words.length ? r.inside?.filter(fits) : r.inside }))
            .filter((r) => !words.length || r.inside?.length || (!r.inside && fits(r.target)));
          return shown.length > 0 && (
            <section key={title}>
              <h3 className="rack-title">{title}</h3>
              {shown.map(({ target, inside }) => {
                const shut = !words.length && folded.includes(target);
                return (
                  <div key={target}>
                    <Row
                      target={target} head={!!inside} open={inside ? !shut : undefined} onMenu={open}
                      onFold={inside && (() => setFolded(shut ? folded.filter((f) => f !== target) : [...folded, target]))}
                    />
                    {!shut && inside?.map((t) => <Row key={t} target={t} parent={target} onMenu={open} />)}
                  </div>
                );
              })}
            </section>
          );
        })}
        {locked.length > 0 && (
          <section>
            <h3 className="rack-title">Cannot be changed</h3>
            {locked.map((g) => <p key={g.id} className="rack-locked"><strong>{g.name}</strong>{WHY_NOT[g.editable as keyof typeof WHY_NOT]}</p>)}
          </section>
        )}
        {!found && <p className="faint" style={{ padding: 12 }}>Nothing is called that.</p>}
      </div>
      {menu && <Menu items={targetMenu(menu.target)} at={menu} onClose={() => setMenu(null)} />}
    </nav>
  );
}

function Special({ target, icon, name }: { target: string; icon: React.ReactNode; name: string }) {
  const on = useApp((s) => s.target === target);
  return (
    <button type="button" className={`rack-row special ${on ? 'on' : ''}`} aria-current={on || undefined} onClick={() => select(target)}>
      {icon}<span className="grow cut">{name}</span>
    </button>
  );
}

function Row({ target, parent, head, open, onFold, onMenu }: {
  target: string; parent?: string; head?: boolean; open?: boolean; onFold?: () => void; onMenu: (e: React.MouseEvent, target: string) => void;
}) {
  const on = useApp((s) => s.target === target);
  const game = useApp((s) => s.game)!;
  const pack = useApp((s) => s.pack);
  const { entry, mixed } = useEntry(target);
  const inClass = parent?.startsWith('class:') ? (parent.slice(6) as GunClass) : undefined;
  // Reload rows sit under their own heading, so the class is all they need up front.
  const name = head ? rowName(target) : targetName(target, game, inClass);
  const set = head ? members(game, target).filter((m) => pack.set[m]).length : 0;
  return (
    <div className={`rack-line ${head ? 'head' : ''}`} data-drop={target}>
      {onFold && (
        <button type="button" className="fold" aria-label={open ? `Fold ${name}` : `Unfold ${name}`} aria-expanded={open} tabIndex={-1} onClick={onFold}>
          <ChevronRight size={13} />
        </button>
      )}
      <button
        type="button" className={`rack-row ${on ? 'on' : ''} ${parent ? 'inside' : ''}`} aria-current={on || undefined}
        onClick={() => select(target)} onContextMenu={(e) => onMenu(e, target)} onDoubleClick={onFold} aria-expanded={onFold && open}
        onKeyDown={(e) => {
          if (!onFold || (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') || (e.key === 'ArrowRight') === !!open) return;
          e.preventDefault();
          onFold();
        }}
      >
        <span className="grow cut" title={name}>{name}</span>
        {head && !open && set > 0 && <span className="small faint">{set}</span>}
        {entry?.type === 'sounds' && !(head && open) ? <span className="rack-wave"><TargetWave target={target} slices={20} /></span> : !head && <span className="small faint">{statusText(entry, mixed)}</span>}
      </button>
    </div>
  );
}
