// Every command the backend answers, and the shape of what it sends back.
// `crates/studio` implements exactly this list.

/** What a sound is for. */
export type Kind = 'guns' | 'headshots' | 'hits' | 'ragdoll' | 'footsteps' | 'reloads' | 'other';
export type GunClass = 'pistols' | 'smgs' | 'rifles' | 'shotguns' | 'snipers' | 'machine_guns' | 'heavy';
export type Tag = 'clicky' | 'boomy' | 'crisp' | 'tonal' | 'short' | 'long';

/**
 * Names one sound: a path, `builtin:guns/Name`, `builtin:footsteps/Name/2`,
 * `popular:guns/Name`,
 * `forge:{recipe json}`, `game:resident/weapons/108FBF4A`, `my:guns/Name.wav`,
 * or `pack:<token>/<n>` for a sound in a pack opened with `inspect_pack`.
 */
export type SoundId = string;

// ---- Packs ----

export interface Edit {
  start: number;
  end: number | null;
  pitch: number;
  bass_db: number;
  mid_db: number;
  treble_db: number;
  low_cut: number;
  high_cut: number;
  punch: number;
  drive: number;
  room: number;
  clean: number;
  reverse: boolean;
  fade_in: number;
  fade_out: number;
  volume_db: number;
  loudness_db: number | null;
}

export interface Layer {
  file: SoundId;
  edit?: Partial<Edit>;
  at?: number;
}

export type Source = SoundId | { file: SoundId; edit?: Partial<Edit> } | { layers: Layer[]; edit?: Partial<Edit> };

/** One change in a pack file. Exactly one of `gun`, `class` and `slot`. */
export interface Change {
  gun?: string;
  class?: GunClass;
  slot?: string;
  only?: string[];
  sounds?: Source[];
  mute?: boolean;
  gain_db?: number;
  clean_shot?: boolean;
}

export interface Spec {
  name: string;
  changes: Change[];
}

export interface PackInfo {
  id: string;
  name: string;
  /** How many changes it has. */
  changes: number;
  /** Milliseconds since 1970. */
  modified: number;
  installed: boolean;
}

// ---- The game ----

export interface GunInfo {
  id: string;
  name: string;
  class: GunClass;
  editable: 'yes' | 'shared_only' | 'dlc' | 'no_sound';
  /** Ids of guns that play this very shot, so they always change with it. */
  same: string[];
  /** Ids of guns that share a layer, so they change a little. */
  partly: string[];
  seconds_between_shots: number;
  /** From one start of its sound to the next while the trigger is held. The game keeps this apart from the bullets. Null: one sound for every bullet. */
  seconds_between_sounds: number | null;
  seconds_between_suppressed: number | null;
  clip_size: number;
  /** Game files its shot is in, like `weapons_player/ptl_pistol`. */
  files: string[];
}

export interface ReloadInfo {
  slot: string;
  class: GunClass;
  part: 'mag_out' | 'mag_in' | 'action';
  guns: string[];
  linked: string[];
}

export interface OthersInfo {
  slot: string;
  class: GunClass;
  linked: string[];
}

/** `effect/body_hits`, `effect/echo` and so on. */
export interface EffectInfo {
  slot: string;
  /** False when it can only be turned up, down or off. */
  replaceable: boolean;
}

/** A whole game file with one volume, such as `RESIDENT/explosions`, or `PAIN`. */
export interface MixInfo {
  slot: string;
  sounds: number;
}

export interface Game {
  folder: string;
  guns: GunInfo[];
  reloads: ReloadInfo[];
  others: OthersInfo[];
  effects: EffectInfo[];
  mix: MixInfo[];
}

export interface GameState {
  /** What the game folder has: its own sounds, a pack from this app, or something else. */
  now: 'original' | 'ours' | 'other';
  /** The pack that is in, when it is ours. */
  pack: { id: string; name: string; when: number; /** The pack was edited since. */ stale: boolean } | null;
  /** Whether there is a safe copy of the original files. */
  originals: boolean;
  /** `GTA V`, `FiveM`: what has to be closed before installing. */
  running: string[];
}

export interface FoundGame {
  folder: string;
  launcher: 'steam' | 'epic' | 'rockstar' | 'fivem' | 'other';
}

export interface Settings {
  game: string | null;
  /** Folders the player added to the library. They are only read. */
  folders: string[];
  theme: 'dark' | 'light' | 'system';
  /** Playback volume in the app, 0 to 1. */
  volume: number;
  /** Play a sound as soon as it is selected in the library. */
  auto_play: boolean;
  /** Look for new versions of the app and put them in. */
  auto_update: boolean;
  last_pack: string | null;
}

export interface Start {
  version: string;
  settings: Settings;
  /** Where the app keeps packs, sounds and the backup. */
  data_folder: string;
  game: Game | null;
  /** Why the game could not be opened. */
  problem: string | null;
  packs: PackInfo[];
  /** The pack to show. There is always one. */
  open: { id: string; spec: Spec };
}

// ---- New versions of the app ----

export interface Update {
  /** Whether the installer put this copy here. It cannot replace any other. */
  installed: boolean;
  /** A version newer than this one. `notes` is what is new, `ready` means that it is downloaded. */
  found: { version: string; notes: string; ready: boolean } | null;
  doing: 'looking' | 'loading' | null;
  /** How much of it is downloaded, 0 to 1. */
  done: number;
}

// ---- The library ----

export interface Traits {
  seconds: number;
  loudness_db: number;
  brightness_hz: number;
  attack_ms: number;
  tonal: number;
  tags: Tag[];
}

export interface Item {
  id: string;
  name: string;
  kind: Kind;
  /** Popular and built-in guns and reload parts are sorted further, such as `shotguns`. */
  group: string | null;
  source: 'popular' | 'builtin' | 'mine' | 'folder' | 'game';
  /** The folder or pack it came from, or a short description of a built-in. */
  from: string;
  /** More than one for sets that play at random, such as footsteps. */
  sounds: SoundId[];
  /** Null until `analyse` has looked at it. */
  traits: Traits | null;
  favourite: boolean;
}

/** `bands` is flat: low, middle, high, low, middle, high... each 0 to 1. */
export interface Outline {
  seconds: number;
  bands: number[];
}

// ---- The forge ----

export interface ForgeParam {
  key: string;
  label: string;
  hint: string;
  default: number;
}
export interface ForgeModel {
  key: string;
  label: string;
  kind: Kind;
  params: ForgeParam[];
}
export interface Recipe {
  model: string;
  seed: number;
  values: Record<string, number>;
}
export interface Kit {
  name: string;
  about: string;
  /** Someone's well-known pack, and not one made of built-in sounds. */
  popular: boolean;
  /** Ready to put in a pack. */
  changes: Change[];
}

// ---- Building ----

export interface Note {
  /** `shared`: other guns change too. `size`: a sound was made smaller to fit. `info`: anything else. */
  kind: 'shared' | 'size' | 'info';
  text: string;
}
export interface FileUse {
  /** Like `resident/weapons`. */
  file: string;
  used: number;
  limit: number;
  /** What had to be done to the new sounds to fit, if anything. */
  squeezed: string | null;
}
export interface Check {
  files: FileUse[];
  notes: Note[];
}
export interface Progress {
  /** Null when nothing is running. */
  text: string | null;
  /** 0 to 1. */
  done: number;
}

export interface OpenedSound {
  id: SoundId;
  label: string;
  seconds: number;
}
export interface OpenedGroup {
  /** What it sits on: a gun id or a slot. */
  target: string;
  label: string;
  kind: Kind;
  /** The target was silenced, or its own sound made louder or quieter. */
  change: 'sounds' | 'mute' | 'gain';
  gain_db: number | null;
  sounds: OpenedSound[];
}
export interface OpenedPack {
  token: string;
  name: string;
  groups: OpenedGroup[];
  problems: string[];
  /** The files are complete and readable, so the pack can go in as it is. */
  installable: boolean;
}

export interface Moment {
  start: number;
  end: number;
  strength: number;
  /** A guess: a gunshot, a headshot ding, or something else. */
  kind: 'shot' | 'ding' | 'other';
}
export interface Clip {
  /** Also a SoundId, so `outline` and `render` work on it. */
  file: string;
  title: string;
  seconds: number;
  moments: Moment[];
}

export type Place = 'close' | 'far' | 'indoor' | 'suppressed';

/** Command name: [arguments, result]. `ArrayBuffer` results are WAV files. */
/** Its bone `own_bone` belongs on the gun's `bone`. */
export interface GunPart {
  model: string;
  bone: string;
  own_bone: string;
}
export interface GunLook {
  model: string;
  /** Things that sit on it, the magazine first. */
  parts: GunPart[];
  suppressor: GunPart | null;
  /** Clip dictionaries for the hands, the most fitting first. */
  hands: string[];
  tint: number;
}

/** Automatic guns have one sound for the first shot, others for later ones, and a last one when the trigger is let go. */
/** A whole shot with its echo, or the parts of held-down fire. */
export type ShotPart = 'shot' | 'first' | 'later' | 'end';

export interface Commands {
  start: [{}, Start];
  find_games: [{}, FoundGame[]];
  set_game: [{ folder: string }, Game];
  state: [{}, GameState];
  /** Takes the original files from a folder, for a game that was already changed. */
  use_originals: [{ folder: string }, null];
  save_settings: [{ settings: Settings }, null];

  library: [{}, Item[]];
  /** Every sound in the player's own game, named by what uses it. */
  game_sounds: [{}, Item[]];
  analyse: [{ sounds: SoundId[] }, Record<SoundId, Traits | null>];
  /** Copies files into the library. With `set`, they become one item with that name. */
  add_sounds: [{ kind: Kind; files: string[]; set: string | null }, Item[]];
  /** Saves a finished sound, edits included, as a WAV in the library. */
  save_sound: [{ kind: Kind; name: string; sources: Source[] }, Item];
  rename_item: [{ id: string; name: string }, Item];
  delete_item: [{ id: string }, null];
  set_favourite: [{ id: string; on: boolean }, null];
  add_folder: [{ folder: string }, Settings];
  remove_folder: [{ folder: string }, Settings];

  /** The coloured waveform of a sound or a finished source. With `from` and `to`, of that part. */
  outline: [{ source: Source; slices: number; from?: number; to?: number }, Outline];
  render: [{ source: Source }, ArrayBuffer];
  /** Writes a finished source to a WAV file the player chose. */
  export_wav: [{ source: Source; path: string }, null];
  /** The takes of a set, as numbered files in a folder. Replaces nothing. */
  export_wavs: [{ sources: Source[]; name: string; folder: string }, number];

  /** What a gun or slot sounds like in the game with no pack. */
  original: [{ target: string; take: number }, ArrayBuffer];
  original_outline: [{ target: string; slices: number }, Outline];
  /** One shot exactly as the game would play it with this pack in, layers and all. `spec: null` is the unchanged game. */
  shot: [{ spec: Spec | null; gun: string; place: Place; take: number; part?: ShotPart; starts?: number }, ArrayBuffer];
  /** The same for a slot: `headshot`, `reload/rifles/mag_out`, `effect/body_hits`, `others/rifles`... */
  event: [{ spec: Spec | null; slot: string; take: number }, ArrayBuffer];

  /** What a gun looks like in the player's game. Models come in the format of crates/gta-models/src/wire.rs. */
  /** How far the first look through a game is. `text` is null when none is running. */
  models_progress: [{}, Progress];
  gun_look: [{ gun: string }, GunLook];
  model: [{ name: string; largest?: number }, ArrayBuffer];
  /** Many models at once. They share their textures. */
  scene: [{ names: string[]; largest?: number }, ArrayBuffer];
  /** Movements out of one of the game's clip dictionaries. */
  clips: [{ dictionary: string; names?: string[] }, ArrayBuffer];

  packs: [{}, PackInfo[]];
  open_pack: [{ id: string }, Spec];
  /** Looks into a pack without opening it. */
  read_pack: [{ id: string }, Spec];
  save_pack: [{ id: string; spec: Spec }, null];
  create_pack: [{ name: string; changes: Change[] }, PackInfo];
  duplicate_pack: [{ id: string }, PackInfo];
  delete_pack: [{ id: string }, null];
  /** A `.soundpack` file someone shared, or a `pack.json`. */
  import_pack: [{ path: string }, PackInfo];
  /** A `.soundpack` with every sound inside, to share or keep. */
  export_pack: [{ id: string; path: string }, null];
  /** A zip with the finished game files, for people without this app. */
  export_files: [{ id: string; path: string }, null];

  check: [{ spec: Spec }, Check];
  install: [{ id: string }, Note[]];
  /** The text says what could not go back, if there is something. */
  restore: [{}, string | null];
  progress: [{}, Progress];

  /** Opens someone's finished pack: a zip, a folder, or a single `.rpf`. */
  inspect_pack: [{ path: string }, OpenedPack];
  /** Turns an opened pack, or only some targets of it, into an editable pack. */
  adopt_pack: [{ token: string; targets: string[] | null; name: string }, PackInfo];
  /** The same changes, for adding to the open pack. Their sounds are saved in the library. */
  take_changes: [{ token: string; targets: string[] }, Change[]];
  /** Saves opened sounds as WAV files. */
  save_opened: [{ token: string; sounds: SoundId[]; folder: string }, number];
  /** Puts an opened pack in the game as it is. */
  install_opened: [{ token: string }, null];

  /** Reads the sound of a video or long recording and finds the loud moments. */
  open_clip: [{ file: string }, Clip];
  /** Whether `yt-dlp` is on this PC, which links need. */
  can_fetch: [{}, boolean];
  /** Downloads the sound of a link with the player's own `yt-dlp`, then opens it. */
  fetch_clip: [{ url: string }, Clip];
  /** Stops that download. `fetch_clip` then fails with the code `stopped`. */
  stop_fetch: [{}, null];

  forge_models: [{}, ForgeModel[]];
  forge_random: [{ model: string; seed: number }, Recipe];
  kits: [{}, Kit[]];

  /** Opens a folder in Explorer: `data`, `game`, or the folder of a library item. */
  reveal: [{ what: string }, null];
  /** Starts the app again as administrator, for games in protected folders. */
  restart_as_admin: [{}, null];

  // The window answers these itself. It sends an event called `update` whenever something changes.
  update: [{}, Update];
  /** Looks for a new version now, and downloads it. */
  check_update: [{}, Update];
  /** Ends the app, puts the downloaded version in and starts that. */
  install_update: [{}, Update];
  /** Opens the page with the newest version in the browser. */
  open_download: [{}, Update];
}
