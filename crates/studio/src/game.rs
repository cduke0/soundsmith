//! The player's game: its guns, its keys and its original sound files.

use crate::error::{coded, Code};
use crate::files::{self, read_json};
use crate::recent::lock;
use crate::Studio;
use anyhow::{anyhow, bail, ensure, Result};
use gta_archive::Keys;
use gun_map::{Class, Editable, GunMap, ReloadPart};
use pack_builder::audition::held;
use pack_builder::locate::{find_games, FoundGame};
use pack_builder::{backup, vanilla, Place, ARCHIVES, PAIN};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// `PAIN.rpf` has one volume for all of it.
const PAIN_SLOT: &str = "PAIN";

/// Copies the original files to a safe place, one caller at a time.
pub struct Keeper {
    backup: PathBuf,
    busy: Mutex<()>,
}

impl Keeper {
    pub fn new(backup: PathBuf) -> Self {
        Keeper { backup, busy: Mutex::new(()) }
    }

    /// Gives back the folder with the originals of this version of the game.
    pub fn keep(&self, game: &Path, names: &[&str]) -> Result<PathBuf> {
        let _busy = lock(&self.busy);
        backup::ensure_backup_of(game, &self.backup, names)
    }
}

pub struct Game {
    pub folder: PathBuf,
    /// Changes with every update of the game.
    pub version: String,
    pub map: Arc<GunMap>,
    keys: OnceLock<Result<Arc<Keys>, String>>,
}

impl Game {
    /// Reads the guns, from the last time when the game has not changed since.
    fn open(folder: &Path, cache: &Path) -> Result<Self> {
        let exe = folder.join("GTA5.exe");
        if !exe.is_file() {
            bail!(coded(Code::NoGame, format!("there is no GTA5.exe in {}", folder.display())));
        }
        let version = version(folder)?;
        let file = cache.join(format!("guns-{version}.json"));
        if let Ok(Some(map)) = read_json::<GunMap>(&file) {
            return Ok(Game { folder: folder.to_path_buf(), version, map: Arc::new(map), keys: OnceLock::new() });
        }
        let keys = read_keys(&exe).map_err(|e| anyhow!(e))?;
        let map = gun_map::scan(folder, &keys)?;
        // Older ones are for a game that is not there any more.
        let of_a_game = |p: &&PathBuf| ["guns-", "waves-"].iter().any(|n| files::file_name(p).starts_with(n));
        for old in files::list(cache).iter().filter(of_a_game) {
            let _ = std::fs::remove_file(old);
        }
        files::write_cache(&file, &map);
        Ok(Game { folder: folder.to_path_buf(), version, map: Arc::new(map), keys: Ok(keys).into() })
    }

    /// Waits for the keys if they are still being read.
    pub fn keys(&self) -> Result<Arc<Keys>> {
        let keys = self.keys.get_or_init(|| read_keys(&self.folder.join("GTA5.exe")));
        keys.clone().map_err(|e| anyhow!(e))
    }
}

fn read_keys(exe: &Path) -> Result<Arc<Keys>, String> {
    Keys::from_exe(exe).map(Arc::new).map_err(|e| format!("{e:#}"))
}

/// Changes with the game, and while developing also with the code that reads it.
fn version(folder: &Path) -> Result<String> {
    let game = gun_map::fingerprint(folder)?;
    let code =
        cfg!(debug_assertions).then(|| format!("-{:08x}", files::hash(files::program_stamp().as_bytes()) as u32));
    Ok(game + &code.unwrap_or_default())
}

/// The files inside `RESIDENT.rpf`, with how many of their sounds the game can
/// play, and the screams if this game has them.
fn mix(game: &Game) -> Vec<MixInfo> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for sound in game.map.used.iter() {
        if let Some(name) = sound.file.strip_prefix("resident/") {
            *counts.entry(name).or_default() += 1;
        }
    }
    let mut all: Vec<_> =
        counts.into_iter().map(|(name, sounds)| MixInfo { slot: format!("RESIDENT/{name}"), sounds }).collect();
    if vanilla::sfx_folder(&game.folder).join(PAIN).is_file() {
        let screams = game.map.used.iter().filter(|s| s.file.starts_with("pain/")).count();
        all.push(MixInfo { slot: PAIN_SLOT.into(), sounds: screams });
    }
    all
}

#[derive(Serialize)]
pub struct GunInfo {
    id: String,
    name: String,
    class: Class,
    editable: Editable,
    same: Vec<String>,
    partly: Vec<String>,
    seconds_between_shots: f32,
    /// Seconds from one start of its sound to the next while the trigger is
    /// held, without and with a suppressor. Nothing: one for every bullet.
    seconds_between_sounds: Option<f32>,
    seconds_between_suppressed: Option<f32>,
    clip_size: u32,
    /// Game files its shot is in, so the screens can name a file by its guns.
    files: BTreeSet<String>,
}

#[derive(Serialize)]
pub struct ReloadInfo {
    slot: String,
    class: Class,
    part: ReloadPart,
    guns: Vec<String>,
    linked: Vec<String>,
}

#[derive(Serialize)]
pub struct OthersInfo {
    slot: String,
    class: Class,
    linked: Vec<String>,
}

#[derive(Serialize)]
pub struct EffectInfo {
    slot: String,
    replaceable: bool,
}

#[derive(Serialize)]
pub struct MixInfo {
    slot: String,
    sounds: usize,
}

#[derive(Serialize)]
pub struct GameInfo {
    folder: PathBuf,
    guns: Vec<GunInfo>,
    reloads: Vec<ReloadInfo>,
    others: Vec<OthersInfo>,
    effects: Vec<EffectInfo>,
    mix: Vec<MixInfo>,
}

impl GameInfo {
    fn new(game: &Game) -> Self {
        let map = &game.map;
        let guns = map.guns.iter().map(|g| {
            let same: Vec<_> = map.same_shot(g).into_iter().map(|l| l.id.clone()).collect();
            GunInfo {
                id: g.id.clone(),
                name: g.name.clone(),
                class: g.class,
                editable: g.editable(),
                partly: map.linked(g).into_iter().map(|l| l.id.clone()).filter(|l| !same.contains(l)).collect(),
                same,
                seconds_between_shots: g.seconds_between_shots,
                seconds_between_sounds: held(g, Place::Close).map(|h| h.every),
                seconds_between_suppressed: held(g, Place::Suppressed).map(|h| h.every),
                clip_size: g.clip_size,
                files: g.shot_slots.iter().map(|s| s.file.clone()).collect(),
            }
        });
        let reloads = map.reloads.iter().map(|r| ReloadInfo {
            slot: r.slot(),
            class: r.class,
            part: r.part,
            guns: r.guns.clone(),
            linked: map.linked_reloads(r).into_iter().map(|l| l.slot()).collect(),
        });
        let others = map.others.iter().map(|o| OthersInfo {
            slot: o.slot(),
            class: o.class,
            linked: map.others.iter().filter(|l| o.linked.contains(&l.class)).map(|l| l.slot()).collect(),
        });
        let effects = map.effects.iter().map(|e| EffectInfo { slot: e.slot.clone(), replaceable: !e.play.is_empty() });
        GameInfo {
            folder: game.folder.clone(),
            guns: guns.collect(),
            reloads: reloads.collect(),
            others: others.collect(),
            effects: effects.collect(),
            mix: mix(game),
        }
    }
}

#[derive(Deserialize)]
pub struct Folder {
    folder: PathBuf,
}

fn no_game() -> anyhow::Error {
    coded(Code::NoGame, "choose your GTA V folder in Settings first")
}

impl Studio {
    pub(crate) fn game(&self) -> Result<Arc<Game>> {
        lock(&self.game).clone().ok_or_else(no_game)
    }

    /// Opens the game when the app starts. Finds it when no folder is chosen.
    pub(crate) fn first_game(&self) -> Result<GameInfo> {
        let _opening = lock(&self.opening);
        if let Ok(game) = self.game() {
            return Ok(GameInfo::new(&game));
        }
        let chosen = self.given_game.clone().or(self.settings().game);
        let Some(folder) = chosen.clone().or_else(|| find_games().into_iter().next().map(|g| g.folder)) else {
            bail!(coded(Code::NoGame, "GTA V was not found. Choose its folder"));
        };
        let game = self.open_game(&folder)?;
        if chosen.is_none() {
            self.note_down(|s| s.game = Some(folder));
        }
        Ok(GameInfo::new(&game))
    }

    fn open_game(&self, folder: &Path) -> Result<Arc<Game>> {
        let game = Arc::new(Game::open(folder, &self.places.cache(""))?);
        *lock(&self.game) = Some(game.clone());
        self.forget_sounds();
        let (keeper, later) = (self.keeper.clone(), game.clone());
        std::thread::spawn(move || {
            // The keys take over a second, so they are read while the player
            // looks around. They are never written to the disk.
            let _ = later.keys();
            // A copy made now is of use even if another tool changes the game
            // later. A game that was changed already has nothing to copy.
            let _ = keeper.keep(&later.folder, &ARCHIVES);
        });
        Ok(game)
    }

    pub(crate) fn set_game(&self, a: Folder) -> Result<GameInfo> {
        let _opening = lock(&self.opening);
        let game = self.open_game(&a.folder)?;
        self.change_settings(|s| s.game = Some(a.folder))?;
        Ok(GameInfo::new(&game))
    }

    pub(crate) fn find_games(&self) -> Vec<FoundGame> {
        find_games()
    }

    /// The folder to read the game's own sounds from.
    pub(crate) fn originals(&self, game: &Game) -> Result<PathBuf> {
        backup::originals_of(&game.folder, &self.places.backup())
    }

    /// Makes sure there is a safe copy of these original files, and gives back
    /// its folder.
    pub(crate) fn backup(&self, game: &Game, names: &[&str]) -> Result<PathBuf> {
        self.keeper.keep(&game.folder, names)
    }

    /// Takes the original files from a folder, for a game that was already changed.
    pub(crate) fn use_originals(&self, a: Folder) -> Result<()> {
        // People may pick the game folder instead of the one inside it.
        let inner = vanilla::sfx_folder(&a.folder);
        let folder = if inner.is_dir() { inner } else { a.folder };
        ensure!(
            ARCHIVES.iter().all(|n| folder.join(n).is_file()),
            "that folder does not have the original {} in it. Choose a clean copy of the game, or of its folder x64\\audio\\sfx",
            ARCHIVES.join(" and ")
        );
        // They are kept for the version of the game that is open. Its keys are
        // only needed for files that are not on the list of known ones.
        let game = self.game()?;
        let keys = game.keys().ok();
        backup::import_backup(&game.folder, &folder, &self.places.backup(), keys.as_deref())?;
        self.forget_sounds();
        Ok(())
    }
}
