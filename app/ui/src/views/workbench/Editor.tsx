import { ArrowLeftRight, Check, ChevronDown, Ellipsis, Info, Layers, Play, Plus, Square, Trash2, VolumeX } from 'lucide-react';
import { useEffect, useMemo, useRef } from 'react';
import type { GunClass } from '../../lib/api';
import { call } from '../../lib/call';
import { dropLayer, isStacked, PLAIN, plainEdit, toSource, type Voice } from '../../lib/edit';
import { db, hz, list, plural, seconds, signed } from '../../lib/format';
import { originalOutline, outlineOf, useOutline } from '../../lib/outlines';
import { toSpec } from '../../lib/pack';
import { PLACES, placeName, setPlace, usePlace } from '../../lib/places';
import { play, stop } from '../../lib/player';
import { app, attempt, change, editVoices, entryOf, setEntry, soundName, useApp } from '../../lib/store';
import { canVary, className, firstGun, isSlot, members, reach, sharing, SLOTS, targetName, targetsIn, volumeOnly } from '../../lib/targets';
import type { Edit } from '../../lib/api';
import { Btn, Switch } from '../../ui/controls';
import { usePlayhead, usePlaying } from '../../ui/hooks';
import { Knob } from '../../ui/Knob';
import { MenuButton } from '../../ui/Menu';
import { TrimScreen } from '../../ui/TrimScreen';
import { Wave } from '../../ui/Wave';
import { hear, targetMenu } from './actions';
import { useEntry } from './TargetWave';
import { Tiles } from './Tiles';

// ---- Hearing it ----

let take = 0;
const HEAR = 'editor';

/** The sound alone, as it will be stored. */
export function hearVoice(target: string, voice: number) {
  const { pack, game } = app();
  const e = game && entryOf(pack, game, target);
  if (e?.type !== 'sounds') return hear(target, HEAR);
  const source = toSource(e.voices[voice] ?? e.voices[0]);
  return attempt(() => play(HEAR, () => call('render', { source }), JSON.stringify(source)));
}
/** With everything the game plays around it. */
export function hearInGame(target: string) {
  const { pack, game } = app();
  if (!game) return;
  const spec = toSpec(pack, game);
  const n = take++ % 4;
  const gun = isSlot(target) ? null : firstGun(game, target);
  const slot = members(game, target)[0];
  const { place } = usePlace.getState();
  return attempt(() => play(`${HEAR}:game`, () => (gun ? call('shot', { spec, gun: gun.id, place, take: n }) : call('event', { spec, slot, take: n })), `${JSON.stringify(spec)}|${target}|${gun ? place : ''}|${n}`));
}
export function hearOriginal(target: string) {
  const { game } = app();
  if (!game) return;
  const key = members(game, target)[0];
  return attempt(() => play(`${HEAR}:original`, () => call('original', { target: key, take: 0 }), `original:${key}:0`));
}

function Toggle({ id, children, run, tip, keys }: { id: string; children: React.ReactNode; run: () => void; tip: string; keys?: string }) {
  const on = usePlaying() === id;
  return <Btn look={on ? 'on' : undefined} tip={tip} keys={keys} onClick={() => (on ? stop() : run())}>{children}</Btn>;
}

/** Where the shot is heard from. Picking a place plays it there. */
function WhereHeard({ target }: { target: string }) {
  const place = usePlace((s) => s.place);
  return (
    <MenuButton
      tip="Where you hear the shot from"
      items={() => PLACES.map(([key, label]) => ({
        label, icon: key === place ? <Check size={14} /> : <i style={{ width: 14 }} />, run: () => { setPlace(key); void hearInGame(target); },
      }))}
    >{placeName(place)}<ChevronDown size={13} /></MenuButton>
  );
}

// ---- The page ----

export function Editor({ target }: { target: string }) {
  const game = useApp((s) => s.game)!;
  const voiceIndex = useApp((s) => s.voice);
  const { entry, mixed } = useEntry(target);
  const playing = usePlaying();
  const slot = SLOTS[target];
  const isClass = target.startsWith('class:');
  const fader = volumeOnly(target, game);
  const sounds = entry?.type === 'sounds' ? entry : null;
  const guns = target.startsWith('group:') ? sharing(game, target.slice(6)) : [];

  const about = slot?.about
    ?? (isClass
      ? `One sound for all of them, ${plural(targetsIn(game, target.slice(6) as GunClass).length, 'separate sound')} in the game.`
      : target === 'reload'
        ? 'One sound for the moment the magazine or shell goes in, on every gun.'
        : target === 'reload/shotguns/action'
          ? "Mostly other players' shotguns. The pump of your own is part of their shot, so a new shot replaces it."
        : target.startsWith('reload/')
          ? `Used by ${list(game.reloads.find((r) => r.slot === target)?.guns ?? [], 5)}.`
          : guns.length > 1
            ? 'They share one sound, so they always change together.'
            : '');

  return (
    <div className="editor" data-drop={target}>
      <header className="editor-head">
        <div className="grow">
          <h1>{targetName(target, game)}</h1>
          {about && <p className="dim">{about}</p>}
        </div>
        <div className="row">
          <Btn look="big" tip={sounds ? 'The new sound by itself' : "GTA's own sound"} keys="Space" disabled={entry?.type === 'mute'} onClick={() => (playing === HEAR ? stop() : void hearVoice(target, voiceIndex))}>
            {playing === HEAR ? <Square size={13} fill="currentColor" /> : <Play size={15} fill="currentColor" />}Play
          </Btn>
          {!isClass && target !== 'reload' && <Toggle id={`${HEAR}:game`} run={() => void hearInGame(target)} tip="With the layers the game plays around it" keys="G">In game</Toggle>}
          {!isClass && !isSlot(target) && <WhereHeard target={target} />}
          {(entry || mixed) && <Toggle id={`${HEAR}:original`} run={() => void hearOriginal(target)} tip="GTA's own sound, to compare" keys="O">Original</Toggle>}
          <MenuButton look="icon" tip="More" items={() => targetMenu(target, voiceIndex)}><Ellipsis size={16} /></MenuButton>
        </div>
      </header>

      {sounds ? <Sound target={target} voices={sounds.voices} /> : <Unset target={target} fader={fader} />}
      {sounds && !isSlot(target) && <CleanShot target={target} on={sounds.clean} />}
      <Reach target={target} />

      {isClass && <Inside title={className(target.slice(6) as GunClass)} targets={targetsIn(game, target.slice(6) as GunClass)} inClass={target.slice(6) as GunClass} />}
      {target === 'reload' && <Inside title="One step at a time" targets={game.reloads.map((r) => r.slot)} />}
    </div>
  );
}

const Inside = ({ title, targets, inClass }: { title: string; targets: string[]; inClass?: GunClass }) => (
  <section className="within"><h2>{title}</h2><Tiles targets={targets} inClass={inClass} /></section>
);

// ---- Nothing picked yet ----

function Unset({ target, fader }: { target: string; fader: boolean }) {
  const game = useApp((s) => s.game)!;
  const { entry, mixed } = useEntry(target);
  const first = members(game, target)[0];
  const { outline } = useOutline(`own:${first}`, () => originalOutline(first, 600));
  const muted = entry?.type === 'mute';
  const gain = entry?.type === 'gain' ? entry.db : 0;
  return (
    <>
      <div className="screen unset">
        <Wave outline={muted ? null : outline} ghost gain={Math.pow(10, gain / 20)} />
        <div className="screen-note">
          {muted ? <><VolumeX size={18} /><strong>Silent</strong></> : mixed ? (
            <><strong>These have different sounds</strong><span>Picking one here puts it on all of them.</span></>
          ) : (
            <><strong>{gain ? `GTA's own sound, ${db(gain)}` : "GTA's own sound"}</strong>{!fader && <span>Double-click a sound on the right, or drop a file here.</span>}</>
          )}
        </div>
      </div>
      <div className="row panel strip">
        {isSlot(target) && !muted && target !== 'reload' && (
          <Knob name="Volume" value={gain} min={-30} max={24} step={1} show={db} onChange={(v) => setEntry(target, v ? { type: 'gain', db: v } : null, 'level')} hint="Makes the game's own sound louder or quieter" />
        )}
        <span className="grow" />
        {muted ? <Btn onClick={() => setEntry(target, null)}>Turn it back on</Btn> : <Btn onClick={() => setEntry(target, { type: 'mute' })}><VolumeX size={14} />Silence it</Btn>}
      </div>
    </>
  );
}

// ---- Shaping a sound ----

const percent = (v: number) => `${Math.round(v * 100)}%`;
const LEVEL = -14;
const HIGHEST = 20000;

function Sound({ target, voices }: { target: string; voices: Voice[] }) {
  const voiceIndex = Math.min(useApp((s) => s.voice), voices.length - 1);
  const voice = voices[voiceIndex];
  const stacked = isStacked(voice);
  const layerIndex = Math.max(stacked ? -1 : 0, Math.min(useApp((s) => s.layer), voice.layers.length - 1));
  const layer = layerIndex < 0 ? null : voice.layers[layerIndex];
  const edit = layer ? layer.edit : voice.edit;
  const autoPlay = useApp((s) => s.settings.auto_play);
  const source = useMemo(() => toSource(voice), [voice]);
  const key = JSON.stringify(source);
  const { outline: result } = useOutline(key, () => outlineOf(source, 500), 90);
  const share = usePlayhead(HEAR);

  const set = (part: Partial<Edit>, join: string) =>
    editVoices(target, (all) => {
      const v = all[voiceIndex];
      if (v) Object.assign(layerIndex < 0 ? v.edit : v.layers[layerIndex].edit, part);
    }, `${voiceIndex}|${layerIndex}|${join}`);

  // Hear each change shortly after the hand stops moving.
  const last = useRef(key);
  useEffect(() => {
    if (last.current === key) return;
    last.current = key;
    if (!autoPlay) return;
    const timer = setTimeout(() => void hearVoice(target, voiceIndex), 260);
    return () => clearTimeout(timer);
  }, [key, autoPlay, target, voiceIndex]);

  const start = edit.start;
  // Pitch changes speed too, so the playhead has to run at the same rate.
  const head = share != null && layer && !stacked && result ? start + share * result.seconds * Math.pow(2, edit.pitch / 12) : null;

  return (
    <>
      {canVary(target) && <Variations target={target} voices={voices} at={voiceIndex} />}
      {stacked && <Lanes target={target} voice={voice} voiceIndex={voiceIndex} at={layerIndex} seconds={result?.seconds ?? 0} />}
      {layer ? (
        <TrimScreen file={layer.file} cut={edit} onCut={set} head={head} reverse={edit.reverse} />
      ) : (
        <div className="screen trim"><Wave outline={result} /></div>
      )}
      <div className="result">
        <span className="small dim cut" title={layer ? soundName(layer.file) : ''}>{layer ? soundName(layer.file) : 'All layers together'}</span>
        <span className="result-wave"><Wave outline={result} bars />{share != null && <i className="playhead" style={{ left: `${share * 100}%` }} />}</span>
        <span className="small dim">{result ? seconds(result.seconds) : ''}</span>
        {!stacked && <Btn look="tiny" onClick={() => addLayer(target, voiceIndex)} tip="Stack another sound with this one"><Layers size={13} />Add layer</Btn>}
      </div>

      <div className="panel knobs">
        <fieldset>
          <legend>Level</legend>
          <Knob name="Volume" value={edit.volume_db} min={-24} max={18} step={0.5} show={db} onChange={(v) => set({ volume_db: v }, 'volume')} />
          <Knob name="Punch" value={edit.punch} min={-1} max={1} step={0.05} show={percent} hint="Up sharpens the first instant of the sound. Down softens it." onChange={(v) => set({ punch: v }, 'punch')} />
          <Knob name="Drive" value={edit.drive} min={0} max={1} step={0.02} show={percent} hint="Thickens the sound, like turning up a small speaker" onChange={(v) => set({ drive: v }, 'drive')} />
        </fieldset>
        <fieldset>
          <legend>Tone</legend>
          <Knob name="Low cut" value={edit.low_cut} min={0} max={1000} step={5} curve={2} show={(v) => (v ? hz(v) : 'Off')} hint="Removes rumble below this point" onChange={(v) => set({ low_cut: v }, 'low_cut')} />
          <Knob name="Bass" value={edit.bass_db} min={-18} max={18} step={0.5} show={db} onChange={(v) => set({ bass_db: v }, 'bass')} />
          <Knob name="Middle" value={edit.mid_db} min={-18} max={18} step={0.5} show={db} onChange={(v) => set({ mid_db: v }, 'mid')} />
          <Knob name="Treble" value={edit.treble_db} min={-18} max={18} step={0.5} show={db} onChange={(v) => set({ treble_db: v }, 'treble')} />
          <Knob name="High cut" value={edit.high_cut || HIGHEST} min={500} max={HIGHEST} rest={HIGHEST} step={50} curve={2.4} show={(v) => (v >= HIGHEST ? 'Off' : hz(v))} hint="Removes hiss above this point" onChange={(v) => set({ high_cut: v >= HIGHEST ? 0 : v }, 'high_cut')} />
        </fieldset>
        <fieldset>
          <legend>Shape</legend>
          <Knob name="Pitch" value={edit.pitch} min={-12} max={12} step={0.5} show={(v) => signed(v, 1)} hint="In semitones. Higher is also shorter." onChange={(v) => set({ pitch: v }, 'pitch')} />
          <Knob name="Room" value={edit.room} min={0} max={1} step={0.02} show={percent} hint="Adds the sound of a space around it" onChange={(v) => set({ room: v }, 'room')} />
          <Knob name="Clean" value={edit.clean} min={0} max={1} step={0.05} show={percent} hint="Takes out steady background noise, for sounds cut from videos" onChange={(v) => set({ clean: v }, 'clean')} />
        </fieldset>
        <div className="knob-side">
          <Btn look={edit.reverse ? 'tiny on' : 'tiny'} aria-pressed={edit.reverse} tip="Plays it backwards" onClick={() => set({ reverse: !edit.reverse }, 'reverse')}><ArrowLeftRight size={13} />Reverse</Btn>
          <Btn look={edit.loudness_db != null ? 'tiny on' : 'tiny'} aria-pressed={edit.loudness_db != null} tip="Brings the sound to the same loudness as every other sound with this on" onClick={() => set({ loudness_db: edit.loudness_db == null ? LEVEL : null }, 'match')}>Match loudness</Btn>
          <Btn look="tiny plain" disabled={JSON.stringify(edit) === JSON.stringify(PLAIN)} onClick={() => set(plainEdit(), 'reset')}>Reset all</Btn>
        </div>
      </div>
    </>
  );
}

function addLayer(target: string, voice: number) {
  useApp.setState({ voice });
  picking.next = 'layer';
  document.querySelector<HTMLElement>('.browser input[type=search]')?.focus();
  useApp.setState((s) => ({ target, toasts: s.toasts }));
  window.dispatchEvent(new Event('picking'));
}
/** What the next pick in the library is for. */
export const picking: { next: 'sound' | 'layer' | 'variation' } = { next: 'sound' };

function Variations({ target, voices, at }: { target: string; voices: Voice[]; at: number }) {
  if (voices.length < 2) return (
    <div className="row small dim">
      <span>One sound, every time.</span>
      <Btn look="tiny" tip="The game picks one at random each time" onClick={() => { picking.next = 'variation'; window.dispatchEvent(new Event('picking')); }}><Plus size={13} />Add a variation</Btn>
    </div>
  );
  return (
    <div
      className="row wrap" role="group" aria-label="Variations"
      onKeyDown={(e) => {
        const by = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
        if (!by || !(e.target as Element).matches('.chip')) return;
        e.preventDefault();
        const next = (at + by + voices.length) % voices.length;
        useApp.setState({ voice: next, layer: 0 });
        e.currentTarget.querySelectorAll<HTMLElement>('.chip')[next]?.focus();
      }}
    >
      {voices.map((v, i) => (
        <button key={i} type="button" className="chip" tabIndex={i === at ? 0 : -1} aria-label={`Variation ${i + 1}`} aria-pressed={i === at} title={v.layers.map((l) => soundName(l.file)).join(' + ')} onClick={() => useApp.setState({ voice: i, layer: 0 })}>{i + 1}</button>
      ))}
      <Btn look="tiny plain icon" tip="Add a variation" onClick={() => { picking.next = 'variation'; window.dispatchEvent(new Event('picking')); }}><Plus size={14} /></Btn>
      <Btn look="tiny plain" onClick={() => { editVoices(target, (all) => void all.splice(at, 1)); useApp.setState({ voice: Math.max(0, at - 1), layer: 0 }); }}>Remove {at + 1}</Btn>
      <span className="small faint">The game picks one at random each time.</span>
    </div>
  );
}

function Lanes({ target, voice, voiceIndex, at, seconds: total }: { target: string; voice: Voice; voiceIndex: number; at: number; seconds: number }) {
  const length = Math.max(total, 0.05);
  return (
    <div className="lanes">
      {voice.layers.map((l, i) => (
        <Lane
          key={i} name={soundName(l.file)} layer={l} on={i === at} total={length} onSelect={() => useApp.setState({ layer: i })}
          onMove={(t) => editVoices(target, (all) => { const x = all[voiceIndex]?.layers[i]; if (x) x.at = t; }, `at${i}`)}
          onRemove={voice.layers.length > 1 ? () => {
            editVoices(target, (all) => all[voiceIndex] && dropLayer(all[voiceIndex], i));
            useApp.setState({ layer: 0 });
          } : undefined}
        />
      ))}
      <div className="row" style={{ padding: '2px 0 0' }}>
        <Btn look={at < 0 ? 'tiny on' : 'tiny'} aria-pressed={at < 0} tip="Shape all layers as one" onClick={() => useApp.setState({ layer: at < 0 ? 0 : -1 })}>Shape the whole</Btn>
        <Btn look="tiny" onClick={() => addLayer(target, voiceIndex)}><Plus size={13} />Add layer</Btn>
        <span className="small faint">Drag a layer sideways to delay it.</span>
      </div>
    </div>
  );
}

/** The longest delay of a layer, in seconds. */
const LATEST = 2;

function Lane({ name, layer, on, total, onSelect, onMove, onRemove }: {
  name: string; layer: Voice['layers'][number]; on: boolean; total: number; onSelect: () => void; onMove: (t: number) => void; onRemove?: () => void;
}) {
  const source = toSource({ layers: [{ ...layer, at: 0 }], edit: plainEdit() });
  const { outline } = useOutline(JSON.stringify(source), () => outlineOf(source, 160), 90);
  // `scale` stays as it was. The whole gets longer as a layer moves out, and the layer would run away from the hand.
  const drag = useRef<{ x: number; at: number; scale: number } | null>(null);
  const move = (t: number) => onMove(+Math.min(Math.max(0, t), LATEST).toFixed(3));
  const wide = outline ? (outline.seconds / total) * 100 : 0;
  return (
    <div className={`lane ${on ? 'on' : ''}`}>
      <button type="button" className="lane-name cut" aria-pressed={on} onClick={onSelect} title={name}>{name}</button>
      <div
        className="screen lane-screen" role="slider" tabIndex={0} aria-label={`Delay of ${name}`} aria-valuemin={0} aria-valuemax={LATEST} aria-valuenow={layer.at} aria-valuetext={seconds(layer.at)}
        onKeyDown={(e) => {
          const by = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
          if (by) move(layer.at + by * (e.shiftKey ? 0.05 : 0.005));
          else if (e.key === 'Home') move(0);
          else return;
          e.preventDefault();
        }}
        onPointerDown={(e) => {
          onSelect();
          drag.current = { x: e.clientX, at: layer.at, scale: total / e.currentTarget.clientWidth };
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          const d = drag.current;
          if (d && Math.abs(e.clientX - d.x) > 2) move(d.at + (e.clientX - d.x) * d.scale);
        }}
        onLostPointerCapture={() => (drag.current = null)}
      >
        <div style={{ position: 'absolute', inset: 0, left: `${(layer.at / total) * 100}%`, width: `${wide}%` }}><Wave outline={outline} ghost={!on} /></div>
        {layer.at > 0 && <span className="lane-at">+{seconds(layer.at)}</span>}
      </div>
      {onRemove && <Btn look="tiny plain icon" tip="Remove this layer" onClick={onRemove}><Trash2 size={13} /></Btn>}
    </div>
  );
}

// ---- What it does to other sounds ----

function CleanShot({ target, on }: { target: string; on: boolean }) {
  const game = useApp((s) => s.game)!;
  const set = (clean: boolean) => change((p) => {
    for (const k of members(game, target)) {
      const e = p.set[k];
      if (e?.type === 'sounds') e.clean = clean;
    }
  });
  return (
    <div className="panel strip">
      <Switch on={on} onChange={set} label="Only my sound" about="Silences the extra layers GTA plays under this shot. Nearly every gun shares them, so other guns get thinner too." />
    </div>
  );
}

function Reach({ target }: { target: string }) {
  const game = useApp((s) => s.game)!;
  const { same, partly } = useMemo(() => reach(game, target), [game, target]);
  if (!same.length && !partly.length) return null;
  return (
    <ul className="info-list">
      {same.length > 0 && <li><Info size={14} /><span>Also changes {list(same, 6)}.</span></li>}
      {partly.length > 0 && <li data-tip={partly.length > 5 ? partly.join(', ') : undefined}><Info size={14} /><span>Changes a little: {list(partly, 6)}. They share a layer with it.</span></li>}
    </ul>
  );
}
