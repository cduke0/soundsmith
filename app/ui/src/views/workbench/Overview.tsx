import { ChevronDown, Info, TriangleAlert } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import type { Change, Kit } from '../../lib/api';
import { call } from '../../lib/call';
import { changeCount, clear, fromSpec, put } from '../../lib/pack';
import { stop, turnNow } from '../../lib/player';
import { app, attempt, change, toastChange, useApp } from '../../lib/store';
import { CLASSES } from '../../lib/targets';
import { Btn } from '../../ui/controls';
import { MenuButton } from '../../ui/Menu';
import { ChooseOriginals } from '../Originals';
import { hearSound } from './actions';
import { rackSections } from './sections';
import { Tiles } from './Tiles';

function useKit(kit: Kit, replace: boolean) {
  const { game } = app();
  const from = fromSpec({ name: kit.name, changes: kit.changes }, game);
  const changed = change((p) => {
    if (replace) clear(p);
    for (const [k, e] of Object.entries(from.set)) if (replace || !p.set[k]) put(p, k, e);
  });
  toastChange(`${kit.name} is on`, changed);
}

/** A few sounds of a kit, one after the other. Ends when anything else is played, or all is stopped. */
async function preview(kit: Kit) {
  const first = (test: (c: Change) => boolean) => kit.changes.find((c) => test(c) && !!c.sounds?.length)?.sounds![0];
  const pick = kit.popular
    ? ['WEAPON_COMBATPISTOL', 'WEAPON_ADVANCEDRIFLE', 'headshot'].map((t) => first((c) => (c.gun ?? c.slot) === t))
    : ['pistols', 'rifles', 'snipers'].map((name) => first((c) => c.class === name));
  for (const s of pick) {
    if (typeof s !== 'string') continue;
    await hearSound(s);
    const mine = turnNow();
    await new Promise((r) => setTimeout(r, 480));
    if (turnNow() !== mine) return;
  }
}

function Kits({ empty }: { empty: boolean }) {
  const [kits, setKits] = useState<Kit[]>([]);
  const [heard, setHeard] = useState<string | null>(null);
  useEffect(() => void attempt(() => call('kits')).then((k) => k && setKits(k)), []);
  const last = useRef(heard);
  last.current = heard;
  useEffect(() => () => void (last.current && stop()), []);
  async function listen(kit: Kit) {
    setHeard(kit.name);
    await preview(kit);
    setHeard((h) => (h === kit.name ? null : h));
  }
  if (!kits.length) return null;
  const popular = kits.filter((k) => k.popular);
  const own = kits.filter((k) => !k.popular);
  const shelves: [string, string, Kit[]][] = [
    [empty ? 'Start with a popular pack' : 'Popular packs', 'The sounds of packs people already use, on the guns they were made for. Change anything you like afterwards.', popular],
    [empty ? 'Or with a kit' : 'Kits', 'Whole packs made only of the sounds this app makes itself.', own],
  ];
  return shelves.filter(([, , all]) => all.length > 0).map(([title, about, all]) => (
    <section key={title}>
      <h2>{title}</h2>
      <p className="dim" style={{ marginTop: 2 }}>{about}</p>
      <div className="kits">
        {all.map((k) => (
          <div key={k.name} className="kit">
            <h3>{k.name}</h3>
            <p className="small dim grow">{k.about}</p>
            <div className="row">
              {empty ? (
                <Btn look="tiny" onClick={() => useKit(k, true)}>{k.popular ? 'Use pack' : 'Use kit'}</Btn>
              ) : (
                <MenuButton look="tiny" items={() => [
                  { label: 'Only where nothing is set', run: () => useKit(k, false) },
                  { label: 'Replace the whole pack', run: () => useKit(k, true) },
                ]}>{k.popular ? 'Use pack' : 'Use kit'}<ChevronDown size={12} /></MenuButton>
              )}
              <Btn look="plain tiny" onClick={() => (heard === k.name ? stop() : void listen(k))}>{heard === k.name ? 'Stop' : 'Listen'}</Btn>
            </div>
          </div>
        ))}
      </div>
    </section>
  ));
}

export function Overview() {
  const game = useApp((s) => s.game)!;
  const empty = useApp((s) => changeCount(s.pack) === 0);
  const name = useApp((s) => s.pack.name);
  const extra = useApp((s) => s.pack.extra.length);
  const notes = useApp((s) => s.check?.notes);
  const broken = useApp((s) => s.broken);
  const sections = useMemo(() => rackSections(game), [game]);
  const guns = sections.find((s) => s.title === 'Guns');
  const set = useApp((s) => s.pack.set);
  // There are twenty of these, so they only show once some are changed.
  const all = sections.find((s) => s.title === 'Reloads')?.rows[0].inside;
  const reloads = all?.some((r) => set[r]) ? all : null;
  const rest = sections.filter((s) => s.title !== 'Guns' && s.title !== 'Reloads');
  return (
    <div className="overview">
      <header>
        <h1>{name}</h1>
        <p className="dim">{empty ? 'Nothing is changed yet. Start with one of these, or pick a gun and give it a sound from the library on the right.' : 'Everything in the pack at a glance. Click one to shape it, or drag a sound from the library onto it.'}</p>
      </header>
      {broken && (
        <div className="pack-problem" role="alert">
          <TriangleAlert size={16} /><p><strong>This pack cannot go in the game yet.</strong> {broken.message}</p>
          {broken.code === 'no_originals' && <ChooseOriginals look="tiny" />}
        </div>
      )}
      {empty && <Kits empty />}
      {guns?.rows.map(({ target, inside }) => (
        <section key={target}>
          <h2>{CLASSES.find((c) => `class:${c[0]}` === target)![1]}</h2>
          <Tiles targets={inside!} inClass={CLASSES.find((c) => `class:${c[0]}` === target)![0]} />
        </section>
      ))}
      {rest.map((s) => <section key={s.title}><h2>{s.title}</h2><Tiles targets={s.rows.map((r) => r.target)} /></section>)}
      {reloads && <section><h2>Reloads</h2><Tiles targets={reloads} /></section>}
      {!empty && <Kits empty={false} />}
      {!empty && !!(notes?.length || extra) && (
        <section>
          <h2>Good to know</h2>
          <ul className="info-list">
            {notes?.map((n, i) => <li key={i}><Info size={14} /><span>{n.text}</span></li>)}
            {extra > 0 && <li><Info size={14} /><span>{extra === 1 ? 'One change was' : `${extra} changes were`} made outside this app. There is no screen for them, but they are kept.</span></li>}
          </ul>
        </section>
      )}
    </div>
  );
}
