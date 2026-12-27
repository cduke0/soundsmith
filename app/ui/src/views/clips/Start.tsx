import { Download, Film, LoaderCircle } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import type { Outline, Progress } from '../../lib/api';
import { call } from '../../lib/call';
import { CLIPS, pickFiles } from '../../lib/files';
import { Btn, Dialog } from '../../ui/controls';
import { Wave } from '../../ui/Wave';
import { fetchClip, openClip, useClip } from './state';

export async function pickClip() {
  const [file] = await pickFiles(CLIPS);
  if (file) await openClip(file);
}

/** They stay clear of the words in the middle. */
const SHOTS = [0.045, 0.115, 0.15, 0.185, 0.805, 0.84, 0.94];

/** A made-up recording for the idle screen: a few shots over a quiet room. */
function idle(): Outline {
  const slices = 220;
  const bands: number[] = [];
  let seed = 7;
  const random = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  for (let i = 0; i < slices; i++) {
    const t = i / slices;
    const since = t - (SHOTS.findLast((s) => s <= t) ?? -1);
    const shot = Math.exp(-since * 95);
    for (const tall of [1, 0.72, 0.45]) bands.push(0.025 + random() * 0.03 + shot * tall * (0.7 + random() * 0.3));
  }
  return { seconds: 60, bands };
}

/** Before a clip is open, and while one is being read. */
export function Start() {
  const opening = useClip((s) => s.opening);
  const picture = useMemo(idle, []);
  return (
    <main className="page clip-start">
      <div className="clip-start-in">
        <header>
          <h1>Cut sounds out of a clip</h1>
          <p className="dim">Open a gameplay video or a recording. Soundsmith finds the loud moments, and you keep the ones you like.</p>
        </header>
        <div className="screen clip-idle" aria-busy={!!opening}>
          <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"><path d={SHOTS.map((s) => `M${s * 100} 0V7`).join('')} /></svg>
          <div className="clip-idle-wave"><Wave outline={picture} ghost /></div>
          <div className="clip-idle-in">{opening ? <Reading {...opening} /> : (
            <>
              <strong>Drop a video here</strong>
              <Btn look="key big" onClick={() => void pickClip()}><Film size={16} />Choose a clip</Btn>
              <span className="small">MP4, MOV, MKV, WebM or a sound file, up to 30 minutes</span>
            </>
          )}</div>
        </div>
        <Link busy={!!opening} />
      </div>
    </main>
  );
}

function Reading({ name, link }: { name: string; link: boolean }) {
  const [progress, setProgress] = useState<Progress>({ text: null, done: 0 });
  useEffect(() => {
    if (!link) return;
    const poll = setInterval(() => void call('progress').then(setProgress, () => {}), 250);
    return () => clearInterval(poll);
  }, [link]);
  return (
    <>
      <LoaderCircle size={20} className="spin" />
      <strong className="cut">{link ? (progress.text ?? 'Asking for the video') : `Listening to ${name}`}</strong>
      {link && <span className="bar"><i style={{ transform: `scaleX(${progress.done})` }} /></span>}
      {link && <Btn onClick={() => void call('stop_fetch').catch(() => {})}>Stop</Btn>}
      <span className="small">{link ? 'Some sites give only the sound, so there may be no picture.' : 'Finding the loud moments. A long video takes a little while.'}</span>
    </>
  );
}

/** Null until it is known. */
export function useCanFetch(): boolean | null {
  const [can, setCan] = useState<boolean | null>(null);
  useEffect(() => {
    call('can_fetch').then(setCan, () => setCan(false));
  }, []);
  return can;
}

function Link({ busy }: { busy: boolean }) {
  const can = useCanFetch();
  const kept = useClip((s) => s.link);
  const [url, setUrl] = useState(kept);
  if (can === null) return <div className="clip-link" />;
  if (!can) return <p className="clip-link small faint">To open a link as well, put the free program yt-dlp on this PC.</p>;
  return (
    <form
      className="clip-link row"
      onSubmit={(e) => {
        e.preventDefault();
        if (url.trim()) void fetchClip(url.trim());
      }}
    >
      <label htmlFor="clip-url" className="dim">Or paste a link</label>
      <input id="clip-url" className="field grow" type="text" inputMode="url" value={url} placeholder="https://" spellCheck={false} disabled={busy} onChange={(e) => setUrl(e.target.value)} />
      <button type="submit" className="btn" disabled={busy || !url.trim()}><Download size={14} />Get the sound</button>
    </form>
  );
}

/** The same, for when another clip is already open. */
export function LinkDialog({ onClose }: { onClose: () => void }) {
  const [url, setUrl] = useState('');
  return (
    <Dialog onClose={onClose} label="Open a link">
      <form
        onSubmit={(e) => {
          e.preventDefault();
          onClose();
          void fetchClip(url.trim());
        }}
      >
        <h2>Open a link</h2>
        <p className="dim">This closes the clip that is open now. Cuts in your library stay.</p>
        <input className="field" style={{ width: '100%', marginTop: 14 }} type="text" inputMode="url" autoFocus value={url} placeholder="https://" spellCheck={false} aria-label="Link" onChange={(e) => setUrl(e.target.value)} />
        <div className="foot">
          <Btn onClick={onClose}>Cancel</Btn>
          <button type="submit" className="btn key" disabled={!url.trim()}>Get the sound</button>
        </div>
      </form>
    </Dialog>
  );
}
