//! Looking inside someone's finished pack, and taking parts of it.

use crate::files::{self, file_name, safe_name};
use crate::packs::{ByPath, PackInfo, Spec};
use crate::recent::Recent;
use crate::Studio;
use anyhow::{ensure, Context, Result};
use pack_builder::open::{self, Changed, Opened};
use pack_builder::MANAGED;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sound_engine::{Clip, Kind};
use std::path::PathBuf;
use std::sync::Arc;

/// An opened pack holds its finished files, so it takes over 100 MB.
const MOST_OPEN: usize = 2;

pub type Shelf = Recent<String, Arc<Opened>>;

pub fn shelf() -> Arc<Shelf> {
    Arc::new(Recent::new(MOST_OPEN))
}

#[derive(Serialize)]
pub struct OpenedSound {
    id: String,
    label: String,
    seconds: f32,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Sounds,
    Mute,
    Gain,
}

#[derive(Serialize)]
pub struct OpenedGroup {
    target: String,
    label: String,
    kind: Kind,
    change: ChangeKind,
    gain_db: Option<f32>,
    sounds: Vec<OpenedSound>,
}

#[derive(Serialize)]
pub struct OpenedPack {
    token: String,
    name: String,
    groups: Vec<OpenedGroup>,
    problems: Vec<String>,
    installable: bool,
}

#[derive(Deserialize)]
pub struct Adopt {
    token: String,
    #[serde(default)]
    targets: Option<Vec<String>>,
    name: String,
}

#[derive(Deserialize)]
pub struct Take {
    token: String,
    targets: Vec<String>,
}

#[derive(Deserialize)]
pub struct SaveOpened {
    token: String,
    sounds: Vec<String>,
    folder: PathBuf,
}

#[derive(Deserialize)]
pub struct ByToken {
    token: String,
}

/// Loads `pack:<token>/<n>`, given what comes after the first colon.
pub fn load(shelf: &Shelf, id: &str) -> Result<Clip> {
    let (token, number) = id.split_once('/').with_context(|| format!("there is no sound called pack:{id}"))?;
    let pack = shelf.get(&token.to_string()).context("that pack is closed. Open it again")?;
    let sound = number.parse::<usize>().ok().and_then(|n| pack.sounds.get(n));
    Ok(Clip::from_sound(&sound.with_context(|| format!("the pack has no sound {number}"))?.1))
}

impl Studio {
    fn opened(&self, token: &str) -> Result<Arc<Opened>> {
        self.shelf.get(&token.to_string()).context("that pack is closed. Open it again")
    }

    pub(crate) fn inspect_pack(&self, a: ByPath) -> Result<OpenedPack> {
        let working = self.progress.start("Opening the pack");
        working.say("Opening the pack", 0.2);
        let game = self.game()?;
        let look = || open::open(&a.path, &self.originals(&game)?, &game.map, &*game.keys()?);
        let mut pack = look()?;
        // Few packs have screams, so the originals of those are only kept now.
        if pack.unknown_screams && self.backup(&game, &MANAGED).is_ok() {
            pack = look()?;
        }
        let token = files::token(8);
        let group = |g: &open::Group| {
            let (change, gain_db, numbers) = match &g.change {
                Changed::Sounds(n) => (ChangeKind::Sounds, None, n.as_slice()),
                Changed::Mute => (ChangeKind::Mute, None, &[][..]),
                Changed::Gain(db) => (ChangeKind::Gain, Some(*db), &[][..]),
            };
            let sounds = numbers.iter().filter_map(|n| {
                let (label, sound) = pack.sounds.get(*n)?;
                let seconds = sound.samples.len() as f32 / sound.rate.max(1) as f32;
                Some(OpenedSound { id: format!("pack:{token}/{n}"), label: label.clone(), seconds })
            });
            OpenedGroup {
                target: g.target.clone(),
                label: g.label.clone(),
                kind: g.kind,
                change,
                gain_db,
                sounds: sounds.collect(),
            }
        };
        let opened = OpenedPack {
            name: pack.name.clone(),
            groups: pack.groups.iter().map(group).collect(),
            problems: pack.problems.clone(),
            installable: !pack.archives.is_empty(),
            token: token.clone(),
        };
        self.shelf.put(token, Arc::new(pack));
        Ok(opened)
    }

    /// The changes behind some targets. Their sounds are saved in the library.
    fn changes_of(&self, pack: &Opened, targets: Option<&[String]>, new: &mut Vec<PathBuf>) -> Result<Vec<Value>> {
        let mut save = |kind: Kind, label: &str, sound: &gta_audio::Sound| {
            self.keep_from(&pack.name, kind, label, "wav", &sound.to_wav(), new)
        };
        pack.changes(targets, &mut save)?.iter().map(|c| Ok(serde_json::to_value(c)?)).collect()
    }

    pub(crate) fn adopt_pack(&self, a: Adopt) -> Result<PackInfo> {
        let pack = self.opened(&a.token)?;
        let name = if a.name.trim().is_empty() { pack.name.clone() } else { a.name };
        self.all_or_nothing(|new| {
            let changes = self.changes_of(&pack, a.targets.as_deref(), new)?;
            self.add_pack(Spec { name, changes })
        })
    }

    pub(crate) fn take_changes(&self, a: Take) -> Result<Vec<Value>> {
        let pack = self.opened(&a.token)?;
        self.all_or_nothing(|new| self.changes_of(&pack, Some(&a.targets), new))
    }

    /// Saves opened sounds as WAV files. Files that are there are not replaced.
    pub(crate) fn save_opened(&self, a: SaveOpened) -> Result<usize> {
        let pack = self.opened(&a.token)?;
        ensure!(a.folder.is_absolute(), "choose a folder for the sounds");
        std::fs::create_dir_all(&a.folder).with_context(|| format!("could not make {}", a.folder.display()))?;
        let prefix = format!("pack:{}/", a.token);
        for id in &a.sounds {
            let number = id.strip_prefix(&prefix).and_then(|n| n.parse::<usize>().ok());
            let (label, sound) =
                number.and_then(|n| pack.sounds.get(n)).with_context(|| format!("the pack has no {id}"))?;
            let name = files::free_name(&safe_name(label), &|n| a.folder.join(format!("{n}.wav")).exists());
            files::write(&a.folder.join(format!("{name}.wav")), &sound.to_wav())?;
        }
        Ok(a.sounds.len())
    }

    /// Puts an opened pack in the game as it is.
    pub(crate) fn install_opened(&self, a: ByToken) -> Result<()> {
        let pack = self.opened(&a.token)?;
        ensure!(
            !pack.archives.is_empty(),
            "this pack is not complete, so it cannot go in as it is. Make it editable instead"
        );
        self.install_files(&pack)
    }

    /// Opens a `.soundpack` that someone shared, or a `pack.json`. Its sounds
    /// go in the library, so the pack keeps working when the file is gone.
    pub(crate) fn import_pack(&self, a: ByPath) -> Result<PackInfo> {
        let path = &a.path;
        let known = ["soundpack", "json"].contains(&files::ending(path).as_str());
        ensure!(known, "{} is not a .soundpack or a pack.json", file_name(path));
        let from = files::stem(path);
        self.all_or_nothing(|new| {
            let mut save = |inside: &str, bytes: &[u8]| self.keep_shared(&from, inside, bytes, new);
            let spec = pack_builder::share::import(path, &mut save)
                .with_context(|| format!("could not open {}", file_name(path)))?;
            let changes = spec.changes.iter().map(serde_json::to_value).collect::<Result<_, _>>()?;
            let spec = Spec { name: spec.name, changes };
            // Opening the same file again shows the pack that is there.
            match self.same_pack(&spec)? {
                Some(there) => Ok(there),
                None => self.add_pack(spec),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_packs_say_so() {
        let shelf = shelf();
        assert!(load(&shelf, "abc/1").unwrap_err().to_string().contains("Open it again"));
        assert!(load(&shelf, "abc").is_err());
    }
}
