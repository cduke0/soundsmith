import { useEffect } from 'react';
import { singleKey } from '../../lib/page';
import { playingId, stop } from '../../lib/player';
import { app, useApp } from '../../lib/store';
import { Browser } from './Browser';
import { Editor, hearInGame, hearOriginal, hearVoice } from './Editor';
import { Mixer } from './Mixer';
import { Overview } from './Overview';
import { Rack } from './Rack';
import '../../styles/workbench.css';

export function Workbench() {
  const target = useApp((s) => s.target);
  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      if (!singleKey(e)) return;
      const el = e.target as HTMLElement;
      const { target, voice } = app();
      if (target === 'all' || target === 'mixer') return;
      const key = e.key.toLowerCase();
      if (key === ' ') {
        // Someone moving with Tab expects Space to press the button they are on.
        if (el.matches?.('button:focus-visible, [role=slider]:focus-visible, input[type=checkbox]')) return;
        playingId() === 'editor' ? stop() : void hearVoice(target, voice);
      } else if (key === 'g') void hearInGame(target);
      else if (key === 'o') void hearOriginal(target);
      else return;
      e.preventDefault();
    };
    addEventListener('keydown', keys);
    return () => removeEventListener('keydown', keys);
  }, []);
  return (
    <main className="workbench">
      <Rack />
      <div className="bench" key={target}>
        {target === 'all' ? <Overview /> : target === 'mixer' ? <Mixer /> : <Editor target={target} />}
      </div>
      <Browser />
    </main>
  );
}
