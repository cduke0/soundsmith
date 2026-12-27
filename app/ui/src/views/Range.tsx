import { Crosshair, Footprints, Hand, RefreshCw, Skull, Swords, Target, Users } from 'lucide-react';
import { useEffect, useMemo, useRef, useState, type PointerEvent, type ReactNode } from 'react';
import { PLACES, setPlace, usePlace } from '../lib/places';
import { toSpec } from '../lib/pack';
import { hasFiles, useFresh } from '../lib/caches';
import { singleKey } from '../lib/page';
import { attempt, go, useApp } from '../lib/store';
import { CLASSES, members, targetOf, WHY_NOT } from '../lib/targets';
import { Btn, Segmented } from '../ui/controls';
import { useKept } from '../ui/hooks';
import { Shooter, stamp, type Who } from './range/gunfire';
import { Cover } from './range/Cover';
import { Scope } from './range/Scope';
import { useScene } from './range/Stage';
import { TargetWave } from './workbench/TargetWave';
import '../styles/range.css';

type PadProps = { icon: ReactNode; name: string; keys: string; ready: boolean; run: () => void };

function Pad({ icon, name, keys, ready, run }: PadProps) {
  return <button type="button" className="range-pad" disabled={!ready} onClick={run}>{icon}<span>{name}</span><kbd>{keys}</kbd></button>;
}

export default function Range() {
  const game = useApp((s) => s.game)!;
  const pack = useApp((s) => s.pack);
  const target = useApp((s) => s.target);
  const guns = useMemo(() => game.guns.filter((g) => g.editable === 'yes' || g.editable === 'shared_only'), [game]);
  const [kept, setKept] = useKept('range-gun', 'WEAPON_CARBINERIFLE');
  const place = usePlace((s) => s.place);
  const [who, setWho] = useState<Who>('pack');
  const [loaded, setLoaded] = useState<'no' | 'yes' | 'failed'>('no');
  const ready = loaded === 'yes';
  const [, redraw] = useState(0);
  const [holding, setHolding] = useState(false);
  const [aiming, setAiming] = useState(false);
  /** What the mouse holds down, if it was pressed on the scene. */
  const mouse = useRef({ here: false, fires: false, aims: false });
  const shooter = useRef<Shooter | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const screen = useRef<HTMLDivElement>(null);
  const gun = guns.find((g) => g.id === kept) ?? guns[0];
  const spec = useMemo(() => toSpec(pack, game), [pack, game]);
  // Files of the player can be replaced while this page is open.
  const fresh = useFresh();
  const key = who === 'pack' ? `${stamp(spec)}|${hasFiles(JSON.stringify(spec)) ? fresh : 0}` : 'game';

  // Arriving from a gun on the workbench continues with that gun.
  useEffect(() => {
    const first = members(game, target).find((m) => guns.some((g) => g.id === m));
    if (first && !members(game, target).includes(kept)) setKept(first);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const s = new Shooter(game, gun, place, who === 'pack' ? spec : null);
    // Marks stay on the scope while they scroll out, whatever is chosen next.
    s.onChange = () => redraw((n) => n + 1);
    const before = shooter.current;
    before?.stop();
    s.marks = before?.marks ?? [];
    s.heard = before?.heard ?? [];
    shooter.current = s;
    let current = true;
    setLoaded('no');
    void attempt(() => s.prepare()).then((ok) => current && setLoaded(ok ? 'yes' : 'failed'));
    return () => {
      current = false;
      s.stop();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [game, gun, place, key]);

  // Declared after the shooter's own effect, so it always meets the new one.
  const { state: seen, waiting, show } = useScene(screen, shooter, gun, place, key);
  const bodyHit = () => {
    show.current?.hurt();
    void shooter.current?.cue('effect/body_hits', 'Hit');
  };
  const step = () => {
    show.current?.step();
    void shooter.current?.cue('footsteps', 'Step');
  };
  // Somebody who can fall is heard when they land.
  const falls = () => {
    if (!show.current?.fall()) void shooter.current?.cue('ragdoll', 'Down');
  };
  const point = (e: PointerEvent<HTMLElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    show.current?.point(((e.clientX - r.left) / r.width) * 2 - 1, 1 - ((e.clientY - r.top) / r.height) * 2);
  };

  const press = () => {
    setHolding(true);
    shooter.current?.hold();
  };
  const release = () => {
    setHolding(false);
    shooter.current?.release();
  };

  // While one button is down, browsers tell of the other one only through moves. So every event is asked for both.
  const buttons = (down: number) => {
    const m = mouse.current;
    const [fires, aims] = [(down & 1) > 0, (down & 2) > 0];
    m.here = fires || aims;
    if (fires !== m.fires) (fires ? press : release)();
    if (aims !== m.aims) setAiming(aims);
    Object.assign(m, { fires, aims });
  };

  useEffect(() => show.current?.sights(aiming), [aiming, show, seen]);

  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement;
      if (!singleKey(e)) return;
      const s = shooter.current;
      const k = e.key.toLowerCase();
      if (k === ' ') {
        // Someone moving with Tab expects Space to press the button they are on.
        if (el.matches?.('button:focus-visible')) return;
        if (!e.repeat) press();
      } else if (k === 'arrowdown' || k === 'arrowup') {
        const i = guns.indexOf(gun) + (k === 'arrowdown' ? 1 : -1);
        const next = guns[(i + guns.length) % guns.length];
        setKept(next.id);
        list.current?.querySelector(`[data-gun="${next.id}"]`)?.scrollIntoView({ block: 'nearest' });
      } else if (e.repeat) return;
      else if (k === 'r') void s?.reload();
      else if (k === 'h') void s?.headshot();
      else if (k === 'b') bodyHit();
      else if (k === 'f') step();
      else if (k === 'e') void s?.theirs();
      else if (k === 'd') falls();
      else if (k === 'a') setAiming((a) => !a);
      else if (k === 'c') setWho((w) => (w === 'pack' ? 'game' : 'pack'));
      else if (k === 'escape') s?.stop();
      else return;
      e.preventDefault();
    };
    const up = (e: KeyboardEvent) => e.key === ' ' && release();
    addEventListener('keydown', down);
    addEventListener('keyup', up);
    const away = () => {
      buttons(0);
      release();
    };
    addEventListener('blur', away);
    return () => {
      removeEventListener('keydown', down);
      removeEventListener('keyup', up);
      removeEventListener('blur', away);
    };
  });

  const s = shooter.current;
  const size = Math.max(1, Math.min(gun.clip_size || 1, 200));
  const ammo = s && s.gun === gun ? s.ammo : size;
  const perMinute = Math.round(60 / Math.max(gun.seconds_between_shots, 0.02));
  const hint = loaded === 'failed' ? 'This gun could not be loaded'
    : !ready ? 'Loading the gun…'
      : waiting ? 'Getting the gun…'
        : seen === 'yes' ? 'Hold the right button to aim' : 'Click or hold to fire';
  const hasHits = game.effects.some((e) => e.slot === 'effect/body_hits');
  const changed = members(game, targetOf(game, gun.id)).some((m) => pack.set[m]);

  return (
    <main className="range">
      <nav className="panel range-guns" aria-label="Guns" ref={list}>
        {CLASSES.map(([c, name]) => {
          const here = guns.filter((g) => g.class === c);
          return here.length > 0 && (
            <section key={c}>
              <h3 className="rack-title">{name}</h3>
              {here.map((g) => (
                <button key={g.id} type="button" data-gun={g.id} className={`rack-row ${g === gun ? 'on' : ''}`} aria-current={g === gun || undefined} onClick={() => setKept(g.id)}>
                  <span className="grow cut">{g.name}</span>
                  {members(game, targetOf(game, g.id)).some((m) => pack.set[m]) && <span className="rack-wave"><TargetWave target={targetOf(game, g.id)} slices={20} /></span>}
                </button>
              ))}
            </section>
          );
        })}
      </nav>

      <div className="range-main">
        <header className="editor-head">
          <div className="grow">
            <h1>{gun.name}</h1>
            <p className="dim">
              {size === 1 ? 'One shot at a time' : `${size} rounds, ${perMinute} a minute`}
              {gun.editable !== 'yes' ? `. ${WHY_NOT[gun.editable]}` : !changed && who === 'pack' && '. This gun has GTA\'s own sound in your pack.'}
            </p>
          </div>
          <Segmented label="Whose sounds" value={who} onChange={setWho} options={[['pack', 'Your pack', 'Press C to switch'], ['game', 'GTA\'s own', 'Press C to switch']]} />
          <Btn onClick={() => go('workbench', targetOf(game, gun.id))} disabled={gun.editable !== 'yes'} tip="Change this gun on the workbench">Edit sound</Btn>
        </header>

        <div className="range-stage"><div
          ref={screen} className={`screen range-screen ${holding ? 'firing' : ''} ${seen === 'yes' ? 'seen' : ''} ${seen === 'no' ? '' : 'staged'} ${aiming ? 'aiming' : ''}`} role="button" tabIndex={0} aria-label={`Fire the ${gun.name}`}
          onPointerDown={(e) => {
            point(e);
            e.currentTarget.setPointerCapture(e.pointerId);
            buttons(e.buttons);
          }}
          onPointerMove={(e) => {
            point(e);
            if (mouse.current.here) buttons(e.buttons);
          }}
          onPointerUp={(e) => buttons(e.buttons)}
          onPointerLeave={() => show.current?.away()}
          onLostPointerCapture={() => buttons(0)}
          onContextMenu={(e) => e.preventDefault()}
        >
          <Scope shooter={shooter} gun={`${gun.id}|${place}|${key}`} over={seen !== 'no'} />
          <span className="range-hint">{hint}</span>
          <div className="range-ammo" aria-label={`${ammo} rounds left`}>
            <span className="rounds" aria-hidden="true">{size <= 60 && Array.from({ length: size }, (_, i) => <i key={i} className={i < ammo ? '' : 'spent'} />)}</span>
            <strong>{ammo}</strong>
          </div>
        </div><Cover on={seen === 'loading'} target={targetOf(game, gun.id)} /></div>

        <div className="row wrap range-places">
          <Segmented label="Where" value={place} onChange={setPlace} options={PLACES} />
          <span className="grow" />
          <Btn disabled={!ready} onClick={() => shooter.current?.magDump()} tip="Empties the magazine, then reloads"><Crosshair size={14} />Mag dump</Btn>
          <Btn disabled={!ready} onClick={() => shooter.current?.duel()} tip="Steps, their gun, yours, a headshot: a whole fight in five seconds"><Swords size={14} />Play a fight</Btn>
        </div>
        <div className="range-pads">
          <Pad ready={ready} icon={<Skull size={16} />} name="Headshot" keys="H" run={() => void shooter.current?.headshot()} />
          {hasHits && <Pad ready={ready} icon={<Target size={16} />} name="Body hit" keys="B" run={bodyHit} />}
          <Pad ready={ready} icon={<RefreshCw size={16} />} name="Reload" keys="R" run={() => void shooter.current?.reload()} />
          <Pad ready={ready} icon={<Users size={16} />} name="Their gun" keys="E" run={() => void shooter.current?.theirs()} />
          <Pad ready={ready} icon={<Footprints size={16} />} name="Footstep" keys="F" run={step} />
          <Pad ready={ready} icon={<Hand size={16} />} name="Body falls" keys="D" run={falls} />
        </div>
      </div>
    </main>
  );
}
