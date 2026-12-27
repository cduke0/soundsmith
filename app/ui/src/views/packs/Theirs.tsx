import { ChevronDown, FileArchive, FolderSearch, LoaderCircle, Play, Square, TriangleAlert, Volume2, VolumeX, X } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { create } from 'zustand';
import type { Kind, OpenedGroup, OpenedPack, Progress } from '../../lib/api';
import { call } from '../../lib/call';
import { pickFiles, pickFolder } from '../../lib/files';
import { db, fileName, plural, seconds } from '../../lib/format';
import { outlineOf, useOutline } from '../../lib/outlines';
import { fromSpec, put } from '../../lib/pack';
import { play, stop } from '../../lib/player';
import { app, attempt, change, go, openPack, refreshLibrary, refreshPacks, samePack, toast, toastChange, useApp } from '../../lib/store';
import { Btn } from '../../ui/controls';
import { usePlaying } from '../../ui/hooks';
import { MenuButton } from '../../ui/Menu';
import { Wave } from '../../ui/Wave';
import { Tick } from '../clips/Tick';
import { Working } from './Working';

// ---- The opened pack ----

/** Kept outside the page, so going to the workbench and back loses nothing. */
export const useTheirs = create<{ opened: OpenedPack | null; opening: string | null; ticked: ReadonlySet<string> }>(() => ({ opened: null, opening: null, ticked: new Set() }));
const set = useTheirs.setState;

export async function openTheirs(path: string) {
  if (useTheirs.getState().opening) return toast('Still opening the last pack.', { bad: true });
  stop();
  set({ opened: null, opening: fileName(path), ticked: new Set() });
  const opened = await attempt(() => call('inspect_pack', { path }));
  set({ opened: opened ?? null, opening: null });
}
const close = () => {
  stop();
  set({ opened: null, ticked: new Set() });
};

async function chooseFile() {
  const [path] = await pickFiles({ name: 'Sound packs', extensions: ['zip', 'rpf'] });
  if (path) await openTheirs(path);
}
async function chooseFolder() {
  const path = await pickFolder('Choose the folder of a sound pack');
  if (path) await openTheirs(path);
}

const SECTIONS: [string, Kind[]][] = [
  ['Guns', ['guns']], ['Fights', ['headshots', 'hits', 'ragdoll']], ['Footsteps', ['footsteps']], ['Reloads', ['reloads']], ['Other', ['other']],
];

// ---- The page ----

export function Theirs() {
  const opened = useTheirs((s) => s.opened);
  const opening = useTheirs((s) => s.opening);
  if (opening) return <Opening name={opening} />;
  return opened ? <Inside key={opened.token} pack={opened} /> : <None />;
}

function None() {
  return (
    <section className="panel packs-none" aria-label="Someone else's pack">
      <FileArchive size={26} strokeWidth={1.5} />
      <h2>Someone else's pack</h2>
      <p className="dim">Drop a pack you downloaded here to hear what is in it. Take the sounds you like, change the whole thing, or install it as it is.</p>
      <div className="row">
        <Btn look="key" onClick={() => void chooseFile()}><FileArchive size={14} />Choose a file</Btn>
        <Btn onClick={() => void chooseFolder()}><FolderSearch size={14} />Choose a folder</Btn>
      </div>
      <p className="small faint">Unzip .rar and .7z files first, then choose the folder.</p>
    </section>
  );
}

function Opening({ name }: { name: string }) {
  const [progress, setProgress] = useState<Progress>({ text: null, done: 0 });
  useEffect(() => {
    const poll = setInterval(() => void call('progress').then(setProgress, () => {}), 200);
    return () => clearInterval(poll);
  }, []);
  return (
    <section className="panel packs-none" aria-label="Someone else's pack" aria-busy="true">
      <LoaderCircle size={26} strokeWidth={1.5} className="spin" />
      <h2 className="cut">Opening {name}</h2>
      <p className="dim">Comparing it with your own game to find what it changes.</p>
      <div className="bar"><i style={{ transform: `scaleX(${progress.done})` }} /></div>
    </section>
  );
}

function Inside({ pack }: { pack: OpenedPack }) {
  const { token, name, groups, problems, installable } = pack;
  const ticked = useTheirs((s) => s.ticked);
  const mine = useApp((s) => s.pack.name);
  const [busy, setBusy] = useState<string | null>(null);
  const [installing, setInstalling] = useState(false);
  const chosen = groups.filter((g) => ticked.has(g.target));
  const some = chosen.length > 0;
  const sounds = (some ? chosen : groups).flatMap((g) => g.sounds);
  const sections = useMemo(
    () => SECTIONS.map(([title, kinds]) => ({ title, groups: groups.filter((g) => kinds.includes(g.kind)) })).filter((s) => s.groups.length),
    [groups],
  );
  const targets = [...new Set(chosen.map((g) => g.target))];

  async function run(what: string, work: () => Promise<void>) {
    setBusy(what);
    await attempt(work);
    setBusy(null);
  }
  const adopt = () => run('adopt', async () => {
    const made = await call('adopt_pack', { token, targets: some ? targets : null, name });
    await Promise.all([refreshPacks(), refreshLibrary()]);
    await openPack(made.id);
    go('workbench', 'all');
    toast(`${made.name} is yours to change now`);
  });
  const take = () => run('take', async () => {
    const still = samePack();
    const changes = await call('take_changes', { token, targets });
    await refreshLibrary();
    if (!still()) return;
    const from = fromSpec({ name: '', changes }, app().game);
    const changed = change((p) => {
      Object.entries(from.set).forEach(([key, entry]) => put(p, key, entry));
      p.extra.push(...from.extra);
    });
    set({ ticked: new Set() });
    toastChange(`${plural(chosen.length, 'change')} added to ${app().pack.name}`, changed);
  });
  const save = () => run('save', async () => {
    const folder = await pickFolder('Choose where to save the sounds');
    if (!folder) return;
    const saved = await call('save_opened', { token, sounds: sounds.map((s) => s.id), folder });
    toast(`${plural(saved, 'sound')} saved`);
  });
  const Spin = ({ of, children }: { of: string; children: React.ReactNode }) => (busy === of ? <LoaderCircle size={14} className="spin" /> : <>{children}</>);

  return (
    <section className="packs-theirs" aria-label={name}>
      <header className="row packs-head">
        <div className="grow">
          <h1 className="cut" title={name}>{name}</h1>
          <p className="dim">{groups.length ? `${plural(groups.length, 'change')}, ${plural(groups.reduce((n, g) => n + g.sounds.length, 0), 'sound')}` : 'No sounds were found in it'}</p>
        </div>
        <MenuButton
          items={() => [
            { label: 'Choose a file', icon: <FileArchive size={14} />, run: () => void chooseFile() },
            { label: 'Choose a folder', icon: <FolderSearch size={14} />, run: () => void chooseFolder() },
          ]}
        >Another pack<ChevronDown size={14} /></MenuButton>
        <Btn look="plain icon" tip="Close this pack" onClick={close}><X size={16} /></Btn>
      </header>

      {groups.length > 0 && (
        <div className="panel packs-do">
          <label className="row grow packs-all">
            <Tick
              checked={chosen.length === groups.length} some={some && chosen.length < groups.length} aria-label="Tick all"
              onChange={() => set({ ticked: new Set(chosen.length === groups.length ? [] : groups.map((g) => g.target)) })}
            />
            <span className="cut">{some ? `${chosen.length} of ${groups.length} ticked` : 'Tick what you want, or take the whole pack'}</span>
          </label>
          <Btn disabled={!!busy || !sounds.length} tip="Saves them as ordinary sound files in a folder you choose" onClick={() => void save()}><Spin of="save">{null}</Spin>{some ? `Save ${plural(sounds.length, 'WAV file')}` : 'Save as WAV files'}</Btn>
          {some ? (
            <>
              <Btn disabled={!!busy} tip="Makes a new pack with only these" onClick={() => void adopt()}><Spin of="adopt">{null}</Spin>New pack from these</Btn>
              <Btn look="key" className="packs-take" disabled={!!busy} tip="Replaces what your pack has in the same places" onClick={() => void take()}><Spin of="take">{null}</Spin><span className="cut">Add to {mine}</span></Btn>
            </>
          ) : (
            <>
              {installable && <Btn disabled={!!busy} tip="Puts the pack in the game without changing anything" onClick={() => setInstalling(true)}>Install as it is</Btn>}
              <Btn look="key" disabled={!!busy} tip="Makes it one of your packs, with every sound ready to change" onClick={() => void adopt()}><Spin of="adopt">{null}</Spin>Make it editable</Btn>
            </>
          )}
        </div>
      )}

      <div className="packs-inside">
        {problems.length > 0 && (
          <ul className="info-list packs-problems">
            {problems.map((p, i) => <li key={i}><TriangleAlert size={14} /><span>{p}</span></li>)}
          </ul>
        )}
        {!groups.length && <p className="dim" style={{ maxWidth: '62ch' }}>It may be a pack for something other than sounds, or its sounds may be the same as in your game. Choose the folder or zip exactly as you downloaded it.</p>}
        {sections.map((s) => <Section key={s.title} {...s} />)}
      </div>
      {installing && (
        <Working
          needsGameClosed title={`Installing ${name}`} done={`${name} is in the game`}
          about="Start FiveM and join a server to hear it. Restore original puts GTA's own sounds back at any time."
          work={() => call('install_opened', { token })} onClose={() => setInstalling(false)}
        />
      )}
    </section>
  );
}

function Section({ title, groups }: { title: string; groups: OpenedGroup[] }) {
  const ticked = useTheirs((s) => s.ticked);
  const on = groups.filter((g) => ticked.has(g.target)).length;
  const flip = () => {
    const next = new Set(ticked);
    groups.forEach((g) => (on === groups.length ? next.delete(g.target) : next.add(g.target)));
    set({ ticked: next });
  };
  return (
    <section>
      <label className="row packs-title"><Tick checked={on === groups.length} some={on > 0 && on < groups.length} onChange={flip} aria-label={`Tick all of ${title}`} /><h2>{title}</h2><span className="small faint">{groups.length}</span></label>
      <div className="tiles">{groups.map((g, i) => <Pad key={`${g.target}|${i}`} group={g} on={ticked.has(g.target)} />)}</div>
    </section>
  );
}

/** How many waveforms fit next to each other on a pad. */
const SIDE_BY_SIDE = 4;

/** One thing the pack changes. A click ticks it, and its button plays its sounds in turn. */
function Pad({ group, on }: { group: OpenedGroup; on: boolean }) {
  const { target, label, sounds, change: what, gain_db } = group;
  const next = useRef(0);
  const now = usePlaying();
  const playing = sounds.some((s) => s.id === now);
  const about = what === 'mute' ? 'Silent' : what === 'gain' ? `GTA's own, ${db(gain_db ?? 0)}` : sounds.length === 1 ? seconds(sounds[0].seconds) : `${sounds.length} variations`;
  const flip = () => {
    const ticked = new Set(useTheirs.getState().ticked);
    if (!ticked.delete(target)) ticked.add(target);
    set({ ticked });
  };
  function hear() {
    if (playing) return stop();
    const { id } = sounds[next.current++ % sounds.length];
    void attempt(() => play(id, () => call('render', { source: id })));
  }
  return (
    <div className={`tile packs-pad ${on ? 'on' : ''}`}>
      <button type="button" className="tile-main" role="checkbox" aria-checked={on} aria-label={`${label}, ${about}`} onClick={flip}>
        <span className="screen tile-screen">{what === 'mute' ? <VolumeX size={16} /> : what === 'gain' ? <Volume2 size={16} /> : sounds.slice(0, SIDE_BY_SIDE).map((s) => <Small key={s.id} id={s.id} />)}</span>
        <span className="tile-name" title={label}>{label}</span>
        <span className="small faint cut">{about}</span>
      </button>
      <span className="packs-tick"><Tick checked={on} readOnly tabIndex={-1} aria-hidden="true" /></span>
      {sounds.length > 0 && (
        <button type="button" className="tile-play" aria-label={playing ? 'Stop' : `Play ${label}`} onClick={hear}>
          {playing ? <Square size={11} fill="currentColor" /> : <Play size={13} fill="currentColor" />}
        </button>
      )}
    </div>
  );
}

function Small({ id }: { id: string }) {
  const { outline } = useOutline(id, () => outlineOf(id, 48));
  return <span className="packs-small"><Wave outline={outline} bars /></span>;
}
