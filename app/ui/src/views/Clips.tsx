import { ChevronDown, Download, Film, Link, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { openers, saveWav, waiting } from '../lib/files';
import { fileName } from '../lib/format';
import { singleKey } from '../lib/page';
import { Btn } from '../ui/controls';
import { MenuButton } from '../ui/Menu';
import { CutPanel } from './clips/CutPanel';
import { togglePlay, useMedia } from './clips/media';
import { Moments } from './clips/Moments';
import { Picture } from './clips/Picture';
import { LinkDialog, pickClip, Start, useCanFetch } from './clips/Start';
import { closeClip, openClip, quiet, saveCut, step, toggleCut, toggleTick, useClip } from './clips/state';
import { CutScreen, Overview, Transport } from './clips/Timeline';
import '../styles/workbench.css';
import '../styles/clips.css';

const wholeSeconds = (s: number) => `${Math.floor(Math.round(s) / 60)}:${String(Math.round(s) % 60).padStart(2, '0')}`;

const STEP: Record<string, number> = { arrowdown: 1, arrowright: 1, j: 1, arrowup: -1, arrowleft: -1, k: -1 };

function keys(e: KeyboardEvent) {
  if (!singleKey(e)) return;
  // While another clip is read, the last one is still there but not on screen.
  const { clip, opening } = useClip.getState();
  if (!clip || opening) return;
  const el = e.target as HTMLElement;
  const key = e.key.toLowerCase();
  if (key === ' ') {
    // Someone moving with Tab expects Space to press what they are on.
    if (el.matches?.('button:focus-visible, .tick:focus-visible, [role=slider]:focus-visible')) return;
    toggleCut();
  } else if (key.startsWith('arrow') && el.matches?.('input, [role=slider]')) return;
  else if (key in STEP) step(STEP[key], e.shiftKey);
  else if (key === 'x') {
    const { at } = useClip.getState();
    if (at != null) toggleTick(at);
  } else if (key === 's') void saveCut();
  else if (key === 'u') document.querySelector<HTMLElement>('.clip-use .btn')?.click();
  else if (key === 'p') togglePlay();
  else return;
  e.preventDefault();
}

export default function Clips() {
  const clip = useClip((s) => s.clip);
  useEffect(() => {
    openers.clip = (path) => void openClip(path);
    if (waiting.clip) void openClip(waiting.clip);
    delete waiting.clip;
    addEventListener('keydown', keys);
    return () => {
      delete openers.clip;
      removeEventListener('keydown', keys);
      quiet();
    };
  }, []);
  const opening = useClip((s) => !!s.opening);
  return clip && !opening ? <Cutter key={clip.file} /> : <Start />;
}

function Cutter() {
  const { file, title, seconds } = useClip((s) => s.clip!);
  const picture = useMedia((s) => s.picture);
  const canFetch = useCanFetch();
  const [linking, setLinking] = useState(false);
  return (
    <main className="clips">
      <div className="clip-main">
        <header className="row clip-head">
          <h1 className="cut" title={fileName(file)}>{title}</h1>
          <span className="dim grow">{wholeSeconds(seconds)}</span>
          <Btn look="plain icon" tip="Export the sound of the whole clip as WAV" onClick={() => void saveWav(title, file)}><Download size={15} /></Btn>
          <MenuButton
            items={() => [
              { label: 'Choose a file', icon: <Film size={14} />, run: () => void pickClip() },
              ...(canFetch ? [{ label: 'Open a link', icon: <Link size={14} />, run: () => setLinking(true) }] : []),
              null,
              { label: 'Close this clip', icon: <X size={14} />, run: closeClip },
            ]}
          >Another clip<ChevronDown size={14} /></MenuButton>
          {linking && <LinkDialog onClose={() => setLinking(false)} />}
        </header>
        <div className={`clip-top ${picture ? '' : 'no-picture'}`}>
          <Picture file={file} />
          <CutPanel />
        </div>
        <Transport />
        <Overview />
        <CutScreen />
      </div>
      <Moments />
    </main>
  );
}
