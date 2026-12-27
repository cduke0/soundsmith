import { Play, Square } from 'lucide-react';
import { useState } from 'react';
import type { GunClass } from '../../lib/api';
import { stop } from '../../lib/player';
import { select, useApp, voicesName } from '../../lib/store';
import { targetName } from '../../lib/targets';
import { usePlaying } from '../../ui/hooks';
import { Menu } from '../../ui/Menu';
import { hear, targetMenu } from './actions';
import { statusText, TargetWave, useEntry } from './TargetWave';

/** Targets as pads, each with its sound on a small screen. */
export function Tiles({ targets, inClass }: { targets: string[]; inClass?: GunClass }) {
  const [menu, setMenu] = useState<{ target: string; x: number; y: number } | null>(null);
  return (
    <div className="tiles">
      {targets.map((t) => (
        <Tile key={t} target={t} inClass={inClass} onMenu={(e) => { e.preventDefault(); setMenu({ target: t, x: e.clientX, y: e.clientY }); }} />
      ))}
      {menu && <Menu items={targetMenu(menu.target)} at={menu} onClose={() => setMenu(null)} />}
    </div>
  );
}

function Tile({ target, inClass, onMenu }: { target: string; inClass?: GunClass; onMenu: (e: React.MouseEvent) => void }) {
  const game = useApp((s) => s.game)!;
  const { entry, mixed } = useEntry(target);
  const playing = usePlaying() === `target:${target}`;
  const name = targetName(target, game, inClass);
  const sound = entry?.type === 'sounds' ? voicesName(entry.voices) : statusText(entry, mixed) || "GTA's own";
  return (
    <div className={`tile ${entry ? 'set' : ''}`} data-drop={target} onContextMenu={onMenu}>
      <button type="button" className="tile-main" onClick={() => select(target)} aria-label={`${name}: ${sound}`}>
        <span className="screen tile-screen"><TargetWave target={target} own /></span>
        <span className="tile-name" title={name}>{name}</span>
        <span className={`small cut ${entry ? 'dim' : 'faint'}`} title={sound}>{sound}</span>
      </button>
      <button type="button" className="tile-play" aria-label={playing ? 'Stop' : `Play ${name}`} disabled={entry?.type === 'mute'} onClick={() => (playing ? stop() : void hear(target))}>
        {playing ? <Square size={11} fill="currentColor" /> : <Play size={13} fill="currentColor" />}
      </button>
    </div>
  );
}
