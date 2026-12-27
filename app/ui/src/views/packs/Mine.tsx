import { Copy, Download, Ellipsis, FolderInput, PencilLine, Plus, Share, Trash2 } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import type { PackInfo, Spec } from '../../lib/api';
import { call } from '../../lib/call';
import { importPack, pickFiles, pickSave } from '../../lib/files';
import { ago } from '../../lib/format';
import { toSpec } from '../../lib/pack';
import { app, attempt, change, go, newPack, openPack, refreshPacks, refreshState, saveNow, toast, useApp } from '../../lib/store';
import { ask, askText } from '../../ui/ask';
import { Btn } from '../../ui/controls';
import { Menu, MenuButton, type MenuItem } from '../../ui/Menu';
import { Pads, readPack, useSpecs } from './Pads';
import { Working } from './Working';

const SHARED = { name: 'Soundsmith files', extensions: ['soundpack', 'json'] };

// ---- What can be done with a pack ----

async function open(id: string) {
  if (id !== app().packId) await openPack(id);
  if (app().packId === id) go('workbench', 'all');
}

async function rename(pack: PackInfo) {
  const { id, name } = pack;
  const to = await askText('Rename the pack', name);
  if (!to || to === name) return;
  if (id === app().packId) return change((p) => void (p.name = to));
  await attempt(async () => {
    const spec = await readPack(pack);
    await call('save_pack', { id, spec: { ...spec, name: to } });
    await refreshPacks();
  });
}

async function duplicate({ id }: PackInfo) {
  if (id === app().packId && app().saving && !(await saveNow())) return;
  await attempt(async () => {
    const made = await call('duplicate_pack', { id });
    await refreshPacks();
    toast(`${made.name} is ready`, { action: { label: 'Open', run: () => void open(made.id) } });
  });
}

async function remove({ id, name }: PackInfo) {
  const { packs, packId } = app();
  const next = packs.find((p) => p.id !== id);
  if (!next) return;
  const inGame = app().state?.pack?.id === id ? ' It stays in the game until you restore the original sounds.' : '';
  const after = id === packId ? ` ${next.name} opens instead.` : '';
  if (!(await ask(`Delete ${name}?`, `Sounds in your library stay.${after}${inGame}`, 'Delete', true))) return;
  if (id === app().packId) {
    await openPack(next.id);
    // Without another pack to show, this one has to stay.
    if (app().packId === id) return;
  }
  await attempt(async () => {
    await call('delete_pack', { id });
    await refreshPacks();
    void refreshState();
    toast(`${name} is deleted`);
  });
}

async function share({ id, name }: PackInfo) {
  const path = await pickSave(name, { name: 'Soundsmith file', extensions: ['soundpack'] });
  if (!path) return;
  if (id === app().packId && !(await saveNow())) return;
  await attempt(async () => {
    await call('export_pack', { id, path });
    toast('Saved. Anyone with Soundsmith can open it.');
  });
}

async function importOne() {
  const [path] = await pickFiles(SHARED);
  if (path) await importPack(path);
}

async function makeNew() {
  const name = await askText('Name the new pack', 'New pack', 'Make it');
  if (name) await newPack(name);
}

// ---- The list ----

export function Mine() {
  const packs = useApp((s) => s.packs);
  const packId = useApp((s) => s.packId);
  const specs = useSpecs();
  const [menu, setMenu] = useState<{ pack: PackInfo; x: number; y: number } | null>(null);
  const [writing, setWriting] = useState<{ pack: PackInfo; path: string } | null>(null);
  useEffect(() => void refreshPacks(), []);

  const items = (p: PackInfo): MenuItem[] => [
    { label: 'Rename', icon: <PencilLine size={14} />, run: () => void rename(p) },
    { label: 'Duplicate', icon: <Copy size={14} />, run: () => void duplicate(p) },
    null,
    { label: 'Share as a .soundpack', icon: <Share size={14} />, off: !p.changes, run: () => void share(p) },
    {
      label: 'Export for people without the app', icon: <Download size={14} />, off: !p.changes,
      run: async () => {
        const path = await pickSave(p.name, { name: 'Zip file', extensions: ['zip'] });
        if (path) setWriting({ pack: p, path });
      },
    },
    null,
    { label: packs.length > 1 ? 'Delete' : 'Delete (it is your only pack)', icon: <Trash2 size={14} />, bad: packs.length > 1, off: packs.length < 2, run: () => void remove(p) },
  ];

  return (
    <section className="packs-mine" aria-label="Your packs">
      <header className="row">
        <h1 className="grow">Your packs</h1>
        <Btn tip="Opens a .soundpack file someone sent you" onClick={() => void importOne()}><FolderInput size={14} />Import</Btn>
        <Btn onClick={() => void makeNew()}><Plus size={15} />New pack</Btn>
      </header>
      <ul className="packs-list">
        {packs.map((p) => (
          <Card
            key={p.id} pack={p} spec={specs[p.id]} on={p.id === packId} items={() => items(p)}
            onMenu={(e) => { e.preventDefault(); setMenu({ pack: p, x: e.clientX, y: e.clientY }); }}
          />
        ))}
      </ul>
      {menu && <Menu items={items(menu.pack)} at={menu} onClose={() => setMenu(null)} />}
      {writing && (
        <Working
          title={`Making the game files of ${writing.pack.name}`} done={`${writing.pack.name} is exported`}
          about="The zip has the finished game files, and a note that explains how to put them in by hand."
          work={async () => {
            if (writing.pack.id === app().packId && !(await saveNow())) throw new Error('Your last changes could not be saved, so nothing was written.');
            await call('export_files', { id: writing.pack.id, path: writing.path });
          }}
          onClose={() => setWriting(null)}
        />
      )}
    </section>
  );
}

function Card({ pack, spec, on, items, onMenu }: { pack: PackInfo; spec?: Spec; on: boolean; items: () => MenuItem[]; onMenu: (e: React.MouseEvent) => void }) {
  const state = useApp((s) => s.state);
  const inGame = state?.now === 'ours' && state.pack?.id === pack.id;
  return (
    <li className={`panel pack-card ${on ? 'on' : ''}`} onContextMenu={onMenu} onDoubleClick={(e) => !(e.target as Element).closest('button') && void open(pack.id)}>
      <div className="row">
        <div className="grow">
          <h2 className="cut" title={pack.name}>{pack.name}</h2>
          <p className="small dim">{pack.changes ? `Edited ${ago(pack.modified)}` : 'No changes yet'}</p>
        </div>
        {on ? <span className="small pack-now">Open now</span> : <Btn onClick={() => void open(pack.id)}>Open</Btn>}
        <MenuButton look="plain icon" tip={`More for ${pack.name}`} items={items}><Ellipsis size={16} /></MenuButton>
      </div>
      {on ? <OpenPads id={pack.id} /> : spec && <Pads id={pack.id} spec={spec} />}
      {inGame && (
        <p className="row small dim"><i className={`lamp ${state.pack!.stale ? 'warn' : 'good'}`} />{state.pack!.stale ? 'In the game, without your latest changes' : 'In the game'}</p>
      )}
    </li>
  );
}

/** The open pack can have changes that are not on disk yet. */
function OpenPads({ id }: { id: string }) {
  const pack = useApp((s) => s.pack);
  const game = useApp((s) => s.game);
  const spec = useMemo(() => toSpec(pack, game), [pack, game]);
  return <Pads id={id} spec={spec} />;
}
