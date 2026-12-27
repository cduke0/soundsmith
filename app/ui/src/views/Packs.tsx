import { useEffect } from 'react';
import { openers, waiting } from '../lib/files';
import { stop } from '../lib/player';
import { Mine } from './packs/Mine';
import { openTheirs, Theirs } from './packs/Theirs';
import '../styles/workbench.css';
import '../styles/packs.css';

export default function Packs() {
  useEffect(() => {
    openers.pack = (path) => void openTheirs(path);
    if (waiting.pack) void openTheirs(waiting.pack);
    delete waiting.pack;
    return () => {
      delete openers.pack;
      stop();
    };
  }, []);
  return (
    <main className="packs">
      <Mine />
      <Theirs />
    </main>
  );
}
