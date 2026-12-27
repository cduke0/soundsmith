import { ChevronRight, FolderSearch } from 'lucide-react';
import { useEffect, useState } from 'react';
import type { FoundGame } from '../lib/api';
import { call } from '../lib/call';
import { pickFolder } from '../lib/files';
import { attempt, chooseGame, useApp } from '../lib/store';
import { Btn } from '../ui/controls';

const LAUNCHER: Record<FoundGame['launcher'], string> = {
  steam: 'Steam', epic: 'Epic Games', rockstar: 'Rockstar Games', fivem: 'The copy FiveM uses', other: 'Found on this PC',
};

/** Shown until the app knows where the game is. */
export function Welcome() {
  const problem = useApp((s) => s.problem);
  const chosen = useApp((s) => s.settings.game);
  const [found, setFound] = useState<FoundGame[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  useEffect(() => {
    call('find_games').then(setFound, () => setFound([]));
  }, []);

  async function use(folder: string | null) {
    if (!folder) return;
    setBusy(folder);
    await attempt(() => chooseGame(folder));
    setBusy(null);
  }

  return (
    <main className="welcome">
      <h1>Where is GTA V?</h1>
      <p className="dim">
        Soundsmith reads the sounds from your own copy of the game, and keeps a safe copy of the original files before it changes anything.
      </p>
      {chosen && problem && <p style={{ color: 'var(--bad)' }}>{problem}</p>}
      <div className="found">
        {found?.map((g) => (
          <button key={g.folder} disabled={!!busy} onClick={() => use(g.folder)}>
            <span className="grow">
              <h3>{LAUNCHER[g.launcher]}</h3>
              <span className="small dim cut" style={{ display: 'block' }} title={g.folder}>{g.folder}</span>
            </span>
            {busy === g.folder ? <span className="dim">Reading…</span> : <ChevronRight size={16} />}
          </button>
        ))}
        {!found && <p className="faint">Looking for it…</p>}
        {found?.length === 0 && <p className="dim">It was not found by itself. Choose the folder that has GTA5.exe in it.</p>}
      </div>
      <div><Btn disabled={!!busy} onClick={async () => use(await pickFolder('Choose your GTA V folder'))}><FolderSearch size={15} />Choose the folder</Btn></div>
      <p className="small faint">Works with GTA V Legacy, which is what FiveM uses. The Enhanced version is not supported.</p>
    </main>
  );
}
