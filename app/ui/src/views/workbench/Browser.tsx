import { Download, FolderPlus, Heart, Play, Plus, Upload } from 'lucide-react';
import { memo, useEffect, useMemo, useRef, useState } from 'react';
import type { Item, Kind, Source, Tag } from '../../lib/api';
import { call, type CallError } from '../../lib/call';
import { dragSound } from '../../lib/drag';
import { toVoice } from '../../lib/edit';
import { addSounds, pickFiles, pickFolder, saveItem, SOUNDS } from '../../lib/files';
import { plural, seconds, stem } from '../../lib/format';
import { outlineOf, useOutline } from '../../lib/outlines';
import { ROW, shelfFor, shelfName, shelve, starts, type Line } from '../../lib/shelves';
import { app, attempt, editVoices, entryOf, favourite, kindName, loadGameSounds, refreshLibrary, refreshPacks, saveSettings, toast, useApp, useSounds, follow, usesAny } from '../../lib/store';
import { canVary, fileTitle, members, targetKind, targetName, volumeOnly } from '../../lib/targets';
import { ask, askText, askWhich } from '../../ui/ask';
import { Btn, Chip, SearchField, Segmented } from '../../ui/controls';
import { usePlaying } from '../../ui/hooks';
import { Menu, MenuButton, type MenuItem } from '../../ui/Menu';
import { Wave } from '../../ui/Wave';
import { ChooseOriginals } from '../Originals';
import { hearSound } from './actions';
import { picking } from './Editor';

type From = 'popular' | 'builtin' | 'mine' | 'game' | 'favourite';
const FROM: [From, React.ReactNode, string][] = [
  ['popular', 'Popular', 'Sounds out of packs people already use'],
  ['builtin', 'Built-in', 'Sounds made by the app itself'],
  ['mine', 'Mine', 'Your own files, cuts and saved sounds'],
  ['game', 'Game', "Every sound in your own copy of GTA V"],
  ['favourite', <Heart key="f" size={14} aria-label="Favourites" />, 'Favourites'],
];
const TAGS: [Tag, string, string][] = [
  ['clicky', 'Clicky', 'A sharp click with little after it'], ['boomy', 'Boomy', 'Mostly low'], ['crisp', 'Crisp', 'Mostly high'],
  ['tonal', 'Ringing', 'Has a clear pitch, like a bell'], ['short', 'Short', 'Under a quarter of a second'], ['long', 'Long', 'Over a second'],
];
const KINDS: Kind[] = ['guns', 'headshots', 'hits', 'ragdoll', 'footsteps', 'reloads', 'other'];
/** Folders on this PC are shown with the player's own sounds. */
const tabOf = (i: Item): From => (i.source === 'folder' ? 'mine' : i.source);
/** How far around what is on screen the list is drawn too. */
const EXTRA = 6 * ROW;

export function Browser() {
  const target = useApp((s) => s.target);
  const game = useApp((s) => s.game);
  const library = useApp((s) => s.library);
  const gameSounds = useApp((s) => s.gameSounds);
  const gameSoundsError = useApp((s) => s.gameSoundsError);
  const autoPlay = useApp((s) => s.settings.auto_play);
  const [from, setFrom] = useState<From>('popular');
  const editable = target !== 'all' && target !== 'mixer' && !volumeOnly(target, game);
  const own = editable ? targetKind(target) : null;
  const [kind, setKind] = useState<Kind | 'any'>('any');
  const [tags, setTags] = useState<Tag[]>([]);
  const [search, setSearch] = useState('');
  const [chosen, setChosen] = useState<string | null>(null);
  const [purpose, setPurpose] = useState(picking.next);
  const [top, setTop] = useState(0);
  const [height, setHeight] = useState(600);
  const [menu, setMenu] = useState<{ item: Item; x: number; y: number; up?: number } | null>(null);
  const box = useRef<HTMLDivElement>(null);

  // The list follows what is being edited, until another kind is chosen by hand.
  useEffect(() => {
    if (own) setKind(own);
    picking.next = 'sound';
    setPurpose('sound');
  }, [own, target]);
  useEffect(() => {
    const look = () => setPurpose(picking.next);
    addEventListener('picking', look);
    return () => removeEventListener('picking', look);
  }, []);
  useEffect(() => {
    if (from === 'game' || from === 'favourite') void loadGameSounds();
  }, [from]);
  useEffect(() => {
    const el = box.current!;
    const look = new ResizeObserver(() => setHeight(el.clientHeight));
    look.observe(el);
    return () => look.disconnect();
  }, []);

  const shelf = shelfFor(target, game);
  const { items, lines, tops, any } = useMemo(() => {
    const words = search.toLowerCase().split(/\s+/).filter(Boolean);
    const all = from === 'game' ? (gameSounds ?? []) : from === 'favourite' ? [...library, ...(gameSounds ?? [])].filter((i) => i.favourite) : library.filter((i) => tabOf(i) === from);
    const items = all.filter((i) => (kind === 'any' || i.kind === kind) && tags.every((t) => i.traits?.tags.includes(t)) && words.every((w) => `${i.name} ${i.from} ${shelfName(i.group)}`.toLowerCase().includes(w)));
    const lines: Line[] = (from === 'popular' || from === 'builtin') && (kind === 'guns' || kind === 'reloads') ? shelve(items, shelf) : items;
    return { items: lines.filter((l) => typeof l !== 'string'), lines, tops: starts(lines), any: all.length > 0 };
  }, [library, gameSounds, from, kind, tags, search, shelf]);
  useEffect(() => {
    box.current!.scrollTop = 0;
    setTop(0);
  }, [from, kind, tags, search, shelf]);

  function use(item: Item, as = purpose) {
    if (!editable) return toast('Pick a gun or a sound on the left first.', { bad: true });
    const s = app();
    const e = entryOf(s.pack, s.game!, target);
    if (as !== 'sound' && e?.type === 'sounds') {
      if (as === 'variation') {
        const at = e.voices.length;
        editVoices(target, (v) => void v.push(...item.sounds.map(toVoice)));
        useApp.setState({ voice: at, layer: 0 });
      } else {
        const v = Math.min(s.voice, e.voices.length - 1);
        const at = e.voices[v].layers.length;
        if (at >= 6) return toast('Six layers is the most a sound can have.', { bad: true });
        editVoices(target, (all) => void all[v]?.layers.push(toVoice(item.sounds[0]).layers[0]));
        useApp.setState({ layer: at });
      }
    } else useSounds(target, item.sounds);
    picking.next = 'sound';
    setPurpose('sound');
  }
  const hear = (item: Item) => void hearSound(item.sounds[Math.floor(Math.random() * item.sounds.length)]);
  function choose(item: Item, aloud = autoPlay) {
    setChosen(item.id);
    if (aloud) hear(item);
  }
  function step(by: number) {
    const i = items.findIndex((x) => x.id === chosen);
    const next = items[Math.max(0, Math.min(items.length - 1, i + by))];
    if (!next) return;
    choose(next);
    bringUp(next);
  }
  /** Scrolls to a sound if it is out of sight. Gives how far below the top of the list it is then. */
  function bringUp(item: Item): number {
    const line = lines.indexOf(item);
    const at = tops[line];
    const el = box.current!;
    // The first one of a shelf brings its heading along.
    if (at < el.scrollTop) el.scrollTop = typeof lines[line - 1] === 'string' ? tops[line - 1] : at;
    else if (at + ROW > el.scrollTop + el.clientHeight) el.scrollTop = at + ROW - el.clientHeight;
    return at - el.scrollTop;
  }
  /** The menu of a right click, without a mouse. */
  function openMenu(item: Item) {
    const r = box.current!.getBoundingClientRect();
    const y = r.top + bringUp(item);
    setMenu({ item, x: r.left + 16, y: y + ROW, up: y });
  }
  const shown = lines.map((line, i) => ({ line, y: tops[i] })).filter(({ y }) => y > top - EXTRA && y < top + height + EXTRA);
  const has = useApp((s) => !!s.game && editable && entryOf(s.pack, s.game, target)?.type === 'sounds');

  return (
    <aside className="panel browser" aria-label="Library">
      <div className="browser-top">
        <Segmented full label="Where from" value={from} options={FROM} onChange={setFrom} />
        <div className="row">
          <SearchField value={search} onChange={setSearch} placeholder={`Search ${plural(items.length, 'sound')}`} />
          <select className="field" value={kind} aria-label="Kind" onChange={(e) => setKind(e.target.value as Kind | 'any')}>
            <option value="any">All kinds</option>
            {KINDS.map((k) => <option key={k} value={k}>{kindName[k]}</option>)}
          </select>
        </div>
        {from !== 'game' && (
          <div className="row wrap" style={{ gap: 5 }}>
            {TAGS.map(([t, name, tip]) => <Chip key={t} on={tags.includes(t)} tip={tip} onClick={() => setTags(tags.includes(t) ? tags.filter((x) => x !== t) : [...tags, t])}>{name}</Chip>)}
          </div>
        )}
        {purpose !== 'sound' && (
          <div className="row purpose">
            <span className="grow">{purpose === 'layer' ? 'Pick a sound to stack on top' : 'Pick a sound to add as a variation'}</span>
            <Btn look="tiny" onClick={() => { picking.next = 'sound'; setPurpose('sound'); }}>Cancel</Btn>
          </div>
        )}
      </div>
      <div
        ref={box} className="browser-list" role="listbox" aria-label="Sounds" tabIndex={0} aria-activedescendant={chosen && shown.some(({ line }) => typeof line !== 'string' && line.id === chosen) ? `sound-${chosen}` : undefined}
        onScroll={(e) => setTop(e.currentTarget.scrollTop)}
        onKeyDown={(e) => {
          const item = items.find((i) => i.id === chosen);
          if (e.key === 'ArrowDown') step(1);
          else if (e.key === 'ArrowUp') step(-1);
          else if (e.key === 'PageDown') step(8);
          else if (e.key === 'PageUp') step(-8);
          else if (e.key === 'Enter' && item) use(item);
          else if (e.key === ' ' && item && e.currentTarget.matches(':focus-visible')) {
            e.stopPropagation();
            hear(item);
          } else if (e.key.toLowerCase() === 'f' && !e.ctrlKey && item) void favourite(item);
          else if (e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey)) item && openMenu(item);
          else return;
          e.preventDefault();
        }}
      >
        <div style={{ height: tops[lines.length], position: 'relative' }}>
          {shown.map(({ line: item, y }) => typeof item === 'string' ? (
            <h2 key={item} role="presentation" className="shelf" style={{ transform: `translateY(${y}px)` }}>{item}</h2>
          ) : (
            <Row
              key={item.id} item={item} y={y} on={item.id === chosen} canUse={editable} verb={purpose === 'sound' ? 'Use' : 'Add'}
              onChoose={(aloud) => choose(item, autoPlay || aloud)} onUse={() => use(item)}
              onDropOn={(on, sources) => (on === target && purpose !== 'sound' ? use(item) : useSounds(on, sources))} onMenu={(e) => { e.preventDefault(); setChosen(item.id); setMenu({ item, x: e.clientX, y: e.clientY }); }}
            />
          ))}
        </div>
        {gameSoundsError && (from === 'game' || from === 'favourite') ? <NotListed error={gameSoundsError} />
          : !items.length && <Empty from={from} filtered={any} loading={from === 'game' && !gameSounds} onAll={() => { setSearch(''); setTags([]); setKind('any'); }} />}
      </div>
      <div className="browser-foot row">
        <AddButton kind={own ?? (kind === 'any' ? 'other' : kind)} target={editable ? target : null} />
        <span className="grow" />
        <Btn look={autoPlay ? 'tiny on' : 'tiny plain'} aria-pressed={autoPlay} tip="Plays sounds as you click through them and as you shape them" onClick={() => void saveSettings({ auto_play: !autoPlay })}>Play as I go</Btn>
      </div>
      {menu && <Menu at={menu} onClose={() => setMenu(null)} items={itemMenu(menu.item, target, editable, has, use, hear)} />}
    </aside>
  );
}

const Row = memo(function Row({ item, y, on, canUse, verb, onChoose, onUse, onDropOn, onMenu }: {
  item: Item; y: number; on: boolean; canUse: boolean; verb: string; onChoose: (aloud: boolean) => void; onUse: () => void; onDropOn: (target: string, sources: Source[]) => void; onMenu: (e: React.MouseEvent) => void;
}) {
  const { outline, error } = useOutline(item.sounds[0], () => outlineOf(item.sounds[0], 40), 40);
  const now = usePlaying();
  const playing = item.sounds.some((s) => `target:${s}` === now);
  // The name of a popular sound starts with its pack.
  const from = item.source === 'game' ? fileTitle(item.from, app().game) : item.source === 'popular' ? '' : item.from;
  const length = item.sounds.length > 1 ? `${item.sounds.length} takes` : outline ? seconds(outline.seconds) : '';
  return (
    <div
      id={`sound-${item.id}`} role="option" aria-selected={on} className={`sound-row ${on ? 'on' : ''} ${playing ? 'playing' : ''}`} style={{ transform: `translateY(${y}px)` }}
      onClick={(e) => onChoose(!!(e.target as Element).closest('.sound-wave'))} onDoubleClick={onUse} onContextMenu={onMenu} onPointerDown={(e) => dragSound(e, item.name, () => item.sounds, onDropOn)}
    >
      <span className="sound-wave" title="Play"><Wave outline={outline} bars /></span>
      <span className="grow">
        <span className="cut sound-name" title={item.name}>{item.name}</span>
        <span className="small faint cut" style={{ display: 'block' }} title={from}>{error ? 'Cannot be read' : [length, from].filter(Boolean).join(', ')}</span>
      </span>
      <span className="sound-do">
        <button type="button" className={`heart ${item.favourite ? 'on' : ''}`} tabIndex={-1} aria-label={item.favourite ? 'Remove from favourites' : 'Add to favourites'} onClick={(e) => { e.stopPropagation(); void favourite(item); }}>
          <Heart size={14} fill={item.favourite ? 'currentColor' : 'none'} />
        </button>
        {canUse && <Btn look={on ? 'key tiny' : 'tiny'} tabIndex={-1} onClick={(e) => { e.stopPropagation(); onUse(); }}>{verb}</Btn>}
      </span>
    </div>
  );
});

function Empty({ from, filtered, loading, onAll }: { from: From; filtered: boolean; loading: boolean; onAll: () => void }) {
  if (loading) return <p className="faint empty">Listing the game's sounds…</p>;
  return (
    <div className="empty stack">
      <p className="dim">
        {filtered ? 'Nothing here fits those filters.' : from === 'mine' ? 'Your own sounds show up here. Add files, cut them from a video in Clips, or make one in Forge.' : from === 'favourite' ? 'Click the heart on a sound to keep it here.' : 'There are no sounds here.'}
      </p>
      {filtered && <div><Btn look="tiny" onClick={onAll}>Clear filters</Btn></div>}
    </div>
  );
}

/** Without the originals there is something better to do than trying again. */
function NotListed({ error }: { error: CallError }) {
  return (
    <div className="empty stack" role="alert">
      <h3>The game's sounds could not be listed</h3>
      <p className="dim">{error.message}</p>
      <div className="row">
        <Btn look="tiny" onClick={() => void loadGameSounds()}>Try again</Btn>
        {error.code === 'no_originals' && <ChooseOriginals look="tiny" />}
      </div>
    </div>
  );
}

function AddButton({ kind, target }: { kind: Kind; target: string | null }) {
  return (
    <MenuButton
      look="tiny"
      items={() => [
        {
          label: `Add files as ${kindName[kind].toLowerCase()}`, icon: <Upload size={14} />,
          run: async () => {
            const files = await pickFiles(SOUNDS, true);
            if (!files.length) return;
            let set: string | null = null;
            if (files.length > 1 && (kind === 'footsteps' || kind === 'headshots')) {
              const together = await askWhich('Keep them together?', 'As one set, the game plays them in turn. Apart, each becomes its own sound.', 'Keep together', 'Keep apart');
              if (together === null) return;
              if (together && !(set = await askText('Name the set', stem(files[0]), 'Add'))) return;
            }
            await addSounds(files, kind, target, set);
          },
        },
        {
          label: 'Show a folder of sounds', icon: <FolderPlus size={14} />,
          run: async () => {
            const folder = await pickFolder('Choose a folder with sounds');
            if (!folder) return;
            await attempt(async () => {
              const settings = await call('add_folder', { folder });
              useApp.setState({ settings });
              await refreshLibrary();
              toast('Its sounds are under Mine');
            });
          },
        },
      ]}
    ><Plus size={13} />Add sounds</MenuButton>
  );
}

function itemMenu(item: Item, target: string, editable: boolean, has: boolean, use: (i: Item, as?: 'sound' | 'layer' | 'variation') => void, hear: (i: Item) => void): MenuItem[] {
  const { game } = app();
  const name = editable ? targetName(target, game) : '';
  const mine = item.source === 'mine';
  const on = has && members(game!, target).length > 0;
  return [
    { label: 'Play', icon: <Play size={14} />, run: () => hear(item) },
    { label: editable ? `Use on ${name}` : 'Use', off: !editable, run: () => use(item, 'sound') },
    { label: 'Stack as a layer', off: !on, run: () => use(item, 'layer') },
    ...(canVary(target) ? [{ label: 'Add as a variation', off: !on, run: () => use(item, 'variation') }] : []),
    null,
    { label: item.favourite ? 'Remove from favourites' : 'Add to favourites', icon: <Heart size={14} />, run: () => void favourite(item) },
    { label: 'Export as WAV', icon: <Download size={14} />, run: () => void saveItem(item) },
    { label: 'Show in Explorer', off: item.source !== 'mine' && item.source !== 'folder', run: () => void attempt(() => call('reveal', { what: item.id })) },
    ...(mine
      ? [
          null,
          {
            label: 'Rename',
            run: async () => {
              const to = await askText('Rename the sound', item.name);
              if (to && to !== item.name) await attempt(async () => {
                const now = await call('rename_item', { id: item.id, name: to });
                follow(item.sounds, now.sounds);
                await Promise.all([refreshLibrary(), refreshPacks()]);
              });
            },
          },
          {
            label: 'Delete', bad: true,
            run: async () => {
              if (usesAny(item.sounds)) return toast('The pack you have open uses this sound. Take it out of the pack first.');
              if (!(await ask(`Delete ${item.name}?`, 'The file is deleted from your library for good.', 'Delete', true))) return;
              await attempt(async () => {
                await call('delete_item', { id: item.id });
                await refreshLibrary();
                toast('Deleted');
              });
            },
          },
        ]
      : []),
  ];
}
