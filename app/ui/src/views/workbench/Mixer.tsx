import { Play, RotateCcw, Square, VolumeX } from 'lucide-react';
import { useMemo } from 'react';
import { db } from '../../lib/format';
import { put } from '../../lib/pack';
import { stop } from '../../lib/player';
import { change, select, setEntry, useApp } from '../../lib/store';
import { targetName } from '../../lib/targets';
import { Btn } from '../../ui/controls';
import { Fader, OFF } from '../../ui/Fader';
import { usePlaying } from '../../ui/hooks';
import { hear } from './actions';
import { mixerGroups } from './sections';
import { useEntry } from './TargetWave';

export function Mixer() {
  const game = useApp((s) => s.game)!;
  const pack = useApp((s) => s.pack);
  const groups = useMemo(() => mixerGroups(game), [game]);
  // A sound the player picked is not the mixer's to throw away.
  const moved = groups.flatMap((g) => g.slots).filter((s) => pack.set[s] && pack.set[s].type !== 'sounds');
  return (
    <div className="mixer">
      <header className="editor-head">
        <div className="grow">
          <h1>Mixer</h1>
          <p className="dim">The game's own sounds, louder, quieter or off. 0 dB is how GTA plays them.</p>
        </div>
        <Btn disabled={!moved.length} onClick={() => change((p) => moved.forEach((s) => put(p, s, null)))}><RotateCcw size={14} />Reset all</Btn>
      </header>
      {groups.map((g) => (
        <section key={g.title}>
          <h2>{g.title}</h2>
          <p className="dim">{g.about}</p>
          <div className="channels">{g.slots.map((s) => <Channel key={s} slot={s} />)}</div>
        </section>
      ))}
    </div>
  );
}

function Channel({ slot }: { slot: string }) {
  const game = useApp((s) => s.game)!;
  const { entry } = useEntry(slot);
  const playing = usePlaying() === `target:${slot}`;
  const name = targetName(slot, game);
  const muted = entry?.type === 'mute';
  const own = entry?.type === 'sounds';
  const value = muted ? OFF : entry?.type === 'gain' ? entry.db : 0;
  const set = (v: number) => setEntry(slot, v <= OFF ? { type: 'mute' } : v ? { type: 'gain', db: v } : null, 'level');
  return (
    <div className="panel channel">
      <h3 title={name}>{name}</h3>
      {own ? (
        <button type="button" className="channel-own" onClick={() => select(slot)} data-tip="Shape it, or change how loud it is">Your own sound</button>
      ) : (
        <>
          <Fader value={value} onChange={set} label={name} />
          <span className={`small ${entry ? '' : 'faint'}`}>{db(value)}</span>
        </>
      )}
      <div className="row" style={{ gap: 4 }}>
        <Btn look={muted ? 'tiny icon on' : 'tiny icon'} disabled={own} aria-pressed={muted} tip={muted ? 'Turn on' : 'Silence'} onClick={() => setEntry(slot, muted ? null : { type: 'mute' })}><VolumeX size={13} /></Btn>
        <Btn look="tiny icon" tip={playing ? 'Stop' : 'Play'} disabled={muted} onClick={() => (playing ? stop() : void hear(slot))}>
          {playing ? <Square size={10} fill="currentColor" /> : <Play size={12} fill="currentColor" />}
        </Btn>
      </div>
    </div>
  );
}
