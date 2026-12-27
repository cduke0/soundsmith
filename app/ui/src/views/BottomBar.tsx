import { ChevronDown, FolderOpen, Plus } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { FileUse } from '../lib/api';
import { megabytes, plural } from '../lib/format';
import { analyser, watch } from '../lib/player';
import { change, go, newPack, openPack, useApp } from '../lib/store';
import { changeCount } from '../lib/pack';
import { fileTitle } from '../lib/targets';
import { Btn, Dialog } from '../ui/controls';
import { MenuButton } from '../ui/Menu';
import { InstallDialog, RestoreDialog } from './Install';

export function BottomBar() {
  const pack = useApp((s) => s.pack);
  const packs = useApp((s) => s.packs);
  const packId = useApp((s) => s.packId);
  const state = useApp((s) => s.state);
  const [box, setBox] = useState<'install' | 'restore' | 'space' | null>(null);
  const count = changeCount(pack);
  const inGame = state?.pack?.id === packId && state.now === 'ours';

  return (
    <footer className="bottombar">
      <div className="pack-name">
        <PackName name={pack.name} />
        <MenuButton
          look="plain icon tiny" tip="Switch pack"
          items={() => [
            ...packs.filter((p) => p.id !== packId).slice(0, 8).map((p) => ({ label: p.name, run: () => void openPack(p.id) })),
            packs.length > 1 ? null : { label: 'No other packs yet', run: () => {}, off: true },
            { label: 'New pack', icon: <Plus size={14} />, run: () => void newPack() },
            { label: 'All packs', icon: <FolderOpen size={14} />, run: () => go('packs') },
          ]}
        ><ChevronDown size={14} /></MenuButton>
      </div>
      <span className="dim" style={{ flex: 'none' }}>{count ? plural(count, 'change') : 'No changes yet'}</span>
      <Space onOpen={() => setBox('space')} />
      <Meter />
      <span className="grow" />
      <GameLine />
      <Btn disabled={!state || state.now === 'original'} onClick={() => setBox('restore')} tip="Puts GTA's own sounds back in the game">Restore original</Btn>
      <Btn look="key big" disabled={!count} onClick={() => setBox('install')}>{inGame ? (state.pack!.stale ? 'Update in game' : 'Install again') : 'Install'}</Btn>
      {box === 'install' && <InstallDialog onClose={() => setBox(null)} />}
      {box === 'restore' && <RestoreDialog onClose={() => setBox(null)} />}
      {box === 'space' && <SpaceDialog onClose={() => setBox(null)} />}
    </footer>
  );
}

function PackName({ name }: { name: string }) {
  const [text, setText] = useState(name);
  useEffect(() => setText(name), [name]);
  const save = () => (text.trim() ? change((p) => void (p.name = text.trim())) : setText(name));
  return (
    <input
      className="field" value={text} maxLength={60} spellCheck={false} aria-label="Pack name"
      onChange={(e) => setText(e.target.value)} onBlur={save} onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
    />
  );
}

function GameLine() {
  const state = useApp((s) => s.state);
  const packId = useApp((s) => s.packId);
  if (!state) return null;
  const [lamp, text] = !state.originals && state.now === 'other'
    ? ['warn', 'The game has sounds from somewhere else']
    : state.now === 'original'
      ? ['', "The game has GTA's own sounds"]
      : state.now === 'other'
        ? ['warn', 'The game has another pack']
        : state.pack?.id !== packId
          ? ['good', `${state.pack?.name ?? 'Another pack'} is in the game`]
          : state.pack.stale
            ? ['warn', 'In the game, without your latest changes']
            : ['good', 'This pack is in the game'];
  return <span className="row dim cut"><i className={`lamp ${lamp}`} /><span className="cut">{text}</span></span>;
}

// ---- Room in the game's files ----

const NONE: FileUse[] = [];
/** Losing a little top end is hard to hear. Anything more is worth a warning. */
const tight = (f: FileUse) => !!f.squeezed && f.squeezed !== 'stored at 32 kHz';
/** How full a file is with the pack in. The game's own sounds already fill some completely. */
const share = (f: FileUse) => Math.min(f.used / f.limit, 1);

function Space({ onOpen }: { onOpen: () => void }) {
  const check = useApp((s) => s.check);
  const broken = useApp((s) => s.broken);
  if (broken) return (
    <button className="space broken" onClick={() => go('workbench', 'all')} data-tip={broken.message}><i className="lamp bad" />{broken.code === 'no_originals' ? 'No original sounds' : 'Something is missing'}</button>
  );
  if (!check?.files.length) return null;
  const full = check.files.some(tight);
  const fullest = Math.max(...check.files.map(share));
  return (
    <button className="space" onClick={onOpen} data-tip="The game only has so much room for sounds. Click for details.">
      <span className="small dim">{full ? 'Tight fit' : 'Fits in the game'}</span>
      <span className="bar" style={{ display: 'block' }}><i style={{ transform: `scaleX(${fullest})`, background: full ? 'var(--warn)' : undefined }} /></span>
    </button>
  );
}

function SpaceDialog({ onClose }: { onClose: () => void }) {
  const files = useApp((s) => s.check?.files ?? NONE);
  const game = useApp((s) => s.game);
  return (
    <Dialog onClose={onClose} label="Room in the game's files">
      <h2>Room in the game's files</h2>
      <p className="dim">The game loads each sound file into a space of a fixed size. When new sounds are too big for it, Soundsmith lowers their quality a little, then shortens them. Shorter sounds avoid that.</p>
      <ul className="notes" style={{ maxHeight: 340 }}>
        {[...files].sort((a, b) => share(b) - share(a)).map((f) => (
          <li key={f.file}>
            <div className="row"><span className="grow cut" style={{ color: 'var(--ink)' }}>{fileTitle(f.file, game)}</span><span>{megabytes(f.used)} of {megabytes(f.limit)}</span></div>
            <div className="bar" style={{ marginTop: 7, background: 'var(--deck)' }}><i style={{ transform: `scaleX(${share(f)})`, background: tight(f) ? 'var(--warn)' : undefined }} /></div>
            {f.squeezed && <div className="small" style={{ marginTop: 6 }}>New sounds {f.squeezed}.</div>}
          </li>
        ))}
      </ul>
      <div className="foot"><Btn look="key" onClick={onClose}>Close</Btn></div>
    </Dialog>
  );
}

// ---- Output meter ----

/** The level of what is playing, in the three colours. Idle when silent. */
function Meter() {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current!;
    const g = canvas.getContext('2d')!;
    const scale = devicePixelRatio || 1;
    canvas.width = canvas.clientWidth * scale;
    canvas.height = canvas.clientHeight * scale;
    const level = [0, 0, 0];
    let frame = 0;
    const data = new Uint8Array(1024);
    const draw = () => {
      let live = false;
      if (analyser) {
        analyser.getByteFrequencyData(data);
        const bin = analyser.context.sampleRate / analyser.fftSize;
        const edges = [30, 250, 2500, 16000].map((hz) => Math.round(hz / bin));
        for (let b = 0; b < 3; b++) {
          let top = 0;
          for (let i = edges[b]; i < edges[b + 1]; i++) top = Math.max(top, data[i]);
          level[b] = Math.max(top / 255, level[b] - 0.045);
          live ||= level[b] > 0;
        }
      }
      const { width: w, height: h } = canvas;
      g.clearRect(0, 0, w, h);
      const cells = 18;
      const gap = 1.5 * scale;
      const cw = (w - 10 * scale) / cells;
      const ch = (h - 10 * scale) / 3;
      ['#ff5c38', '#ffc04a', '#86dcf2'].forEach((colour, b) => {
        for (let i = 0; i < cells; i++) {
          g.fillStyle = i < level[b] * cells ? colour : '#26272b';
          g.fillRect(5 * scale + i * cw, 5 * scale + b * ch, cw - gap, ch - gap);
        }
      });
      frame = live ? requestAnimationFrame(draw) : 0;
    };
    draw();
    const wake = () => {
      if (!frame) frame = requestAnimationFrame(draw);
    };
    const off = watch(wake);
    return () => {
      off();
      cancelAnimationFrame(frame);
    };
  }, []);
  return <canvas ref={ref} className="meter" aria-hidden="true" />;
}

