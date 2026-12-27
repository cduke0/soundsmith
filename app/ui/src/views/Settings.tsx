import { ChevronLeft, FolderOpen, FolderPlus, FolderSearch, Play, Square, X } from 'lucide-react';
import { Fragment, useEffect, useRef, useState, type ReactNode } from 'react';
import type { FoundGame, Settings as Saved, Update } from '../lib/api';
import { call } from '../lib/call';
import { pickFolder } from '../lib/files';
import { plural } from '../lib/format';
import { playingId, setVolume, stop } from '../lib/player';
import { app, attempt, chooseGame, go, refreshLibrary, saveSettings, toast, useApp } from '../lib/store';
import { newsLines } from '../lib/update';
import { ask } from '../ui/ask';
import { Btn, Segmented, Slider, Switch } from '../ui/controls';
import { usePlaying } from '../ui/hooks';
import { ChooseOriginals } from './Originals';
import { DownloadButton, RestartButton } from './Update';
import { hearSound } from './workbench/actions';
import '../styles/settings.css';

export default function Settings() {
  const game = useApp((s) => s.game);
  useEffect(() => stop, []);
  return (
    <main className="page">
      <div className="settings">
        <header>
          {!game && <Btn look="plain" className="settings-back" onClick={() => go('workbench')}><ChevronLeft size={15} />Back</Btn>}
          <h1>Settings</h1>
        </header>
        <Game />
        <Library />
        <Sound />
        <Look />
        <Updates />
        <Shortcuts />
        <About />
      </div>
    </main>
  );
}

const Group = ({ title, children }: { title: string; children: ReactNode }) => (
  <section aria-label={title}><h2>{title}</h2><div className="panel">{children}</div></section>
);

/** One setting: what it is on the left, what you can do with it on the right. */
const Line = ({ title, about, children }: { title: ReactNode; about?: ReactNode; children?: ReactNode }) => (
  <div className="line">
    <div className="grow">
      <h3>{title}</h3>
      {about && <p className="small dim">{about}</p>}
    </div>
    {children && <div className="row">{children}</div>}
  </div>
);
const Path = ({ children }: { children: string }) => <span className="path" title={children}>{children.replace(/\//g, '\\')}</span>;

// ---- The game ----

const LAUNCHER: Record<FoundGame['launcher'], string> = {
  steam: 'Steam', epic: 'Epic Games', rockstar: 'Rockstar Games', fivem: 'The copy FiveM uses', other: 'Another copy',
};
const sameFolder = (a: string, b: string | null | undefined) => {
  const plain = (p: string) => p.replace(/[\\/]+/g, '/').replace(/\/$/, '').toLowerCase();
  return !!b && plain(a) === plain(b);
};

function Game() {
  const game = useApp((s) => s.game);
  const problem = useApp((s) => s.problem);
  const [found, setFound] = useState<FoundGame[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  useEffect(() => {
    call('find_games').then(setFound, () => setFound([]));
  }, []);

  async function use(folder: string | null) {
    if (!folder || sameFolder(folder, game?.folder)) return;
    setBusy(folder);
    await attempt(async () => {
      if (await chooseGame(folder)) toast('Soundsmith uses this game now');
    });
    setBusy(null);
  }

  const others = found?.filter((g) => !sameFolder(g.folder, game?.folder)) ?? [];
  const mine = found?.find((g) => sameFolder(g.folder, game?.folder));
  return (
    <Group title="Game">
      <Line
        title={game ? (mine ? `GTA V from ${mine.launcher === 'fivem' ? 'FiveM' : LAUNCHER[mine.launcher]}` : 'GTA V') : 'No game yet'}
        about={game ? <Path>{game.folder}</Path> : (problem ?? 'Choose the folder that has GTA5.exe in it.')}
      >
        {game && <Btn onClick={() => attempt(() => call('reveal', { what: 'game' }))}><FolderOpen size={14} />Open</Btn>}
        <Btn look={game ? undefined : 'key'} disabled={!!busy} onClick={async () => use(await pickFolder('Choose your GTA V folder'))}>
          <FolderSearch size={14} />{busy && !others.some((g) => g.folder === busy) ? 'Reading…' : game ? 'Change' : 'Choose folder'}
        </Btn>
      </Line>
      {!found && <Line title={<span className="faint">Looking for other copies…</span>} />}
      {others.map((g) => (
        <Line key={g.folder} title={LAUNCHER[g.launcher]} about={<Path>{g.folder}</Path>}>
          <Btn disabled={!!busy} onClick={() => use(g.folder)}>{busy === g.folder ? 'Reading…' : 'Use this one'}</Btn>
        </Line>
      ))}
      {game && <Originals />}
    </Group>
  );
}

/** The copy that Restore original needs. The app makes it by itself, unless the game was changed before. */
function Originals() {
  const state = useApp((s) => s.state);
  if (!state) return null;
  const [lamp, title, about] = state.originals
    ? ['good', 'The original sounds are safe', 'Soundsmith keeps a copy of them, so you can always go back.']
    : state.now === 'original'
      ? ['', 'Keeping a copy of the original sounds', 'This takes a moment, and only happens once.']
      : ['warn', 'There is no copy of the original sounds', 'Something else changed the game\'s sounds, and Soundsmith has no originals for this version of the game. Verify the game files in your launcher, or choose a folder that still has the originals. Until then you cannot install a pack.'];

  return (
    <Line title={<span className="row"><i className={`lamp ${lamp}`} />{title}</span>} about={about}>
      {lamp === 'warn' && <ChooseOriginals />}
    </Line>
  );
}

// ---- The library ----

function Library() {
  const folders = useApp((s) => s.settings.folders);
  const library = useApp((s) => s.library);
  const dataFolder = useApp((s) => s.dataFolder);
  const inside = (folder: string) => library.filter((i) => i.source === 'folder' && i.id.toLowerCase().startsWith(folder.toLowerCase())).length;

  const update = (work: () => Promise<Saved>) =>
    attempt(async () => {
      useApp.setState({ settings: await work() });
      await refreshLibrary();
    });
  async function add() {
    const folder = await pickFolder('Choose a folder with sounds');
    if (folder) await update(() => call('add_folder', { folder }));
  }
  async function remove(folder: string) {
    if (await ask('Stop showing this folder?', 'Its sounds leave the library. The files stay where they are, and packs that use them keep working.', 'Stop showing it')) await update(() => call('remove_folder', { folder }));
  }
  return (
    <Group title="Library">
      <Line title="Folders with your own sounds" about="Their sounds show up under Mine. Soundsmith only reads them.">
        <Btn onClick={add}><FolderPlus size={14} />Add folder</Btn>
      </Line>
      {folders.map((f) => (
        <Line key={f} title={<Path>{f}</Path>} about={plural(inside(f), 'sound')}>
          <Btn look="plain icon" tip="Stop showing this folder" onClick={() => remove(f)}><X size={15} /></Btn>
        </Line>
      ))}
      <Line title="Your packs and saved sounds" about={<Path>{dataFolder}</Path>}>
        <Btn onClick={() => attempt(() => call('reveal', { what: 'data' }))}><FolderOpen size={14} />Open</Btn>
      </Line>
    </Group>
  );
}

// ---- Sound and look ----

const percent = (v: number) => `${Math.round(v * 100)}%`;

function Sound() {
  const volume = useApp((s) => s.settings.volume);
  const autoPlay = useApp((s) => s.settings.auto_play);
  const sample = useApp((s) => s.library.find((i) => i.kind === 'guns' && i.source === 'builtin') ?? s.library[0]);
  const playing = usePlaying() === `target:${sample?.sounds[0]}`;
  const later = useRef<ReturnType<typeof setTimeout>>(undefined);
  function set(v: number) {
    // Heard at once, written down when the hand rests.
    setVolume(v);
    useApp.setState((s) => ({ settings: { ...s.settings, volume: v } }));
    clearTimeout(later.current);
    later.current = setTimeout(() => void saveSettings({ volume: app().settings.volume }), 300);
  }
  return (
    <Group title="Sound">
      <Line title="Volume" about="Only in this app, not in the game.">
        <div className="volume"><Slider label="Volume" min={0} max={1} step={0.01} value={volume} show={percent} onChange={set} /></div>
        <span className="volume-read">{percent(volume)}</span>
        <Btn look="icon" tip={playing ? 'Stop' : 'Play a sound'} disabled={!sample} onClick={() => (playingId() ? stop() : void hearSound(sample.sounds[0]))}>
          {playing ? <Square size={11} fill="currentColor" /> : <Play size={13} fill="currentColor" />}
        </Btn>
      </Line>
      <div className="line">
        <Switch on={autoPlay} onChange={(on) => void saveSettings({ auto_play: on })} label="Play as I go" about="Plays sounds as you click through them and as you shape them." />
      </div>
    </Group>
  );
}

const THEMES: [Saved['theme'], string][] = [['dark', 'Dark'], ['light', 'Light'], ['system', 'Match Windows']];

function Look() {
  const theme = useApp((s) => s.settings.theme);
  return (
    <Group title="Look">
      <Line title="Theme"><Segmented label="Theme" value={theme} options={THEMES} onChange={(t) => void saveSettings({ theme: t })} /></Line>
    </Group>
  );
}

// ---- Updates ----

function standing({ doing, done, found, installed }: Update, auto: boolean): string | null {
  if (doing === 'loading') return `Downloading version ${found?.version}: ${percent(done)}`;
  if (doing) return 'Looking for a new version…';
  if (!found) return null;
  if (found.ready) return `Version ${found.version} is ready. ${auto ? 'It goes in when Soundsmith restarts.' : 'It only goes in when you press the button.'}`;
  if (installed) return `Version ${found.version} is out, but it is not downloaded yet.`;
  return `Version ${found.version} is out. This copy did not come from the installer, so it cannot update itself.`;
}

function Updates() {
  const version = useApp((s) => s.version);
  const auto = useApp((s) => s.settings.auto_update);
  const update = useApp((s) => s.update);
  /** What came of the last press of the button. */
  const [said, setSaid] = useState<string | null>(null);
  const found = update?.found;

  async function check() {
    setSaid(null);
    await call('check_update').then((u) => setSaid(u.found ? null : 'This is the newest version.'), (e: Error) => setSaid(e.message));
  }
  const now = update && ((!update.doing && said) || standing(update, auto));
  return (
    <Group title="Updates">
      <Line title={`Soundsmith ${version}`} about={now && <span role="status">{now}</span>}>
        {found?.ready && <RestartButton>Restart to update</RestartButton>}
        {found && !update.installed && <DownloadButton>Open the download page</DownloadButton>}
        {update && <Btn disabled={!!update.doing} onClick={check}>Check now</Btn>}
      </Line>
      <div className="line">
        <Switch
          on={auto} label="Update by itself"
          about="Looks on GitHub a few times a day and downloads a new version when there is one. It sends nothing about you or your PC."
          onChange={(on) => {
            void saveSettings({ auto_update: on });
            if (on && update) void check();
          }}
        />
      </div>
      {found && <News version={found.version} notes={found.notes} />}
    </Group>
  );
}

function News({ version, notes }: { version: string; notes: string }) {
  const lines = newsLines(notes);
  if (!lines.length) return null;
  return (
    <div className="line news">
      <h3>New in {version}</h3>
      <div>{lines.map((l, i) => (l.kind === 'title' ? <h4 key={i}>{l.text}</h4> : <p key={i} className={l.kind}>{l.text}</p>))}</div>
    </div>
  );
}

// ---- Shortcuts ----

/** Keys that are pressed together are in one text. Different keys for one thing are apart. */
const KEYS: [string, [string, ...string[]][]][] = [
  ['Everywhere', [['Go to a page', 'Ctrl 1', 'to', 'Ctrl 5'], ['Settings', 'Ctrl ,'], ['Undo', 'Ctrl Z'], ['Redo', 'Ctrl Y'], ['Stop the sound', 'Esc']]],
  ['Workbench', [['Play', 'Space'], ['Hear it in the game', 'G'], ["GTA's own sound", 'O']]],
  ['Library', [['Move through sounds', '↑', '↓'], ['Use the sound', 'Enter'], ['Favourite', 'F'], ['More for the sound', 'Shift F10']]],
  ['Range', [['Fire', 'Space'], ['Aim', 'A'], ['Next gun', '↑', '↓'], ['Reload', 'R'], ['Headshot', 'H'], ['Body hit', 'B'], ['Footstep', 'F'], ['Their gun', 'E'], ['Body falls', 'D'], ["Your pack or GTA's own", 'C']]],
  ['Clips', [['Play the cut', 'Space'], ['Play the clip', 'P'], ['Next moment', 'J'], ['Last moment', 'K'], ['Tick it', 'X'], ['Save the cut', 'S'], ['Use it on a gun', 'U']]],
  ['Forge', [['Play', 'Space'], ['Surprise me', 'R'], ['New take', 'T'], ['Hear a mutation', '1', 'to', '8'], ['Keep it', 'Enter'], ['Eight others', 'M']]],
];

const Shortcuts = () => (
  <Group title="Keyboard shortcuts">
    <div className="shortcuts">
      {KEYS.map(([title, keys]) => (
        <div key={title}>
          <h3>{title}</h3>
          <dl>
            {keys.map(([what, ...press]) => (
              <Fragment key={what}>
                <dt>{what}</dt>
                <dd>{press.map((k, i) => (k === 'to' ? <span key={i} className="faint">to</span> : <kbd key={i}>{k}</kbd>))}</dd>
              </Fragment>
            ))}
          </dl>
        </div>
      ))}
    </div>
  </Group>
);

// ---- About ----

const LICENCES: [string, string][] = [
  ['Soundsmith', 'MIT'], ['Archivo, the typeface', 'SIL Open Font License 1.1'], ['Lucide, the icons', 'ISC'], ['React and zustand', 'MIT'],
  ['Tauri', 'MIT or Apache 2.0'], ['Symphonia, which reads sound files', 'MPL 2.0'], ['rpf-archive', 'Unlicense'],
];

function About() {
  const version = useApp((s) => s.version);
  return (
    <Group title="About">
      <div className="line about">
        <h3>Soundsmith {version}</h3>
        <p className="dim">Free and open source. Anyone may use it, read how it works and change it. The built-in sounds are made by the app itself, so packs with them are yours to share. The popular sounds come out of packs that other people made and still belong to them. The project page says who.</p>
        <p className="dim">Servers have their own rules about sound packs, so read them before you play. Some only let you in with unchanged game files, which they call pure mode. Restore original gets you back in.</p>
        <p className="dim">Soundsmith is not made by, or connected to, Rockstar Games, Take-Two Interactive or Cfx.re.</p>
        <details>
          <summary>Licences</summary>
          <dl>{LICENCES.map(([what, licence]) => <Fragment key={what}><dt>{what}</dt><dd>{licence}</dd></Fragment>)}</dl>
        </details>
      </div>
    </Group>
  );
}
