//! Checking a pack, and putting it in the game.

use crate::files::{self, read_json, write_json};
use crate::game::Game;
use crate::packs::{ById, Export, Spec};
use crate::recent::lock;
use crate::Studio;
use anyhow::{bail, ensure, Context, Result};
use pack_builder::build::{Measured, Note};
use pack_builder::install::Installed;
use pack_builder::open::Opened;
use pack_builder::vanilla::NotTested;
use pack_builder::{install, share, vanilla, Report, ARCHIVES, MANAGED};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::sync::{Mutex, MutexGuard, TryLockError};

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Step {
    /// `None` when nothing is running.
    pub text: Option<String>,
    /// 0 to 1.
    pub done: f32,
}

/// What a long command is doing. The screens ask for it while they wait.
#[derive(Default)]
pub struct Progress(Mutex<Step>);

impl Progress {
    pub fn now(&self) -> Step {
        lock(&self.0).clone()
    }

    /// Shows the work until the result is dropped.
    pub fn start(&self, text: &str) -> Working<'_> {
        let working = Working(self);
        working.say(text, 0.0);
        working
    }
}

pub struct Working<'a>(&'a Progress);

impl Working<'_> {
    pub fn say(&self, text: &str, done: f32) {
        *lock(&self.0 .0) = Step { text: Some(text.into()), done: done.clamp(0.0, 1.0) };
    }
}

impl Drop for Working<'_> {
    fn drop(&mut self) {
        *lock(&self.0 .0) = Step::default();
    }
}

/// Held while the app is replaced by a new version. Nothing goes in or out of
/// the game until it is dropped.
pub struct Still<'a> {
    _writing: (MutexGuard<'a, ()>, Option<File>),
}

#[derive(Deserialize)]
pub struct CheckPack {
    spec: Spec,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Now {
    Original,
    Ours,
    Other,
}

#[derive(Debug, Serialize)]
pub struct InGame {
    /// Empty for someone else's pack that was put in as it is.
    id: String,
    name: String,
    when: u64,
    stale: bool,
}

#[derive(Debug, Serialize)]
pub struct GameState {
    now: Now,
    pack: Option<InGame>,
    originals: bool,
    running: Vec<&'static str>,
}

/// What was put in the game last, kept in `installed.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    pub pack: String,
    pub name: String,
    /// Of the pack's changes at that time.
    pub hash: String,
    pub when: u64,
    /// Sizes and dates of the game's files right after.
    #[serde(default)]
    pub stamps: Vec<Option<String>>,
}

impl Record {
    pub fn new(pack: String, spec: &Spec) -> Self {
        Record { pack, name: spec.name.clone(), hash: print(spec), when: files::now(), stamps: vec![] }
    }
}

fn print(spec: &Spec) -> String {
    format!("{:016x}", spec.hash())
}

fn stamps(game: &Game) -> Vec<Option<String>> {
    let folder = vanilla::sfx_folder(&game.folder);
    MANAGED.iter().map(|n| files::stamp_of(&folder.join(n))).collect()
}

impl Studio {
    /// How a pack would fit, without building it.
    pub(crate) fn check(&self, a: CheckPack) -> Result<Measured> {
        let game = self.game()?;
        let spec = a.spec.parse()?;
        self.unlock_game_sounds()?;
        pack_builder::measure(&spec, &self.originals(&game)?, &game.map, &*game.keys()?, &self.sources)
    }

    /// Only one command may change the game or the finished files at a time.
    /// That includes the command line, which uses the same folders.
    fn start_writing(&self) -> Result<(MutexGuard<'_, ()>, Option<File>)> {
        let here = match self.writing.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => bail!("the app is still busy with the last install"),
        };
        match install::alone(&self.places.writing()) {
            Ok(None) => {
                bail!("another Soundsmith window or command is changing the game right now. Try again when it is done")
            }
            file => Ok((here, file.ok().flatten())),
        }
    }

    /// For before the app is replaced. `None` while it is still writing files.
    pub fn hold_still(&self) -> Option<Still<'_>> {
        let still = Still { _writing: self.start_writing().ok()? };
        // Exports and downloads show their progress, but do not touch the game.
        self.progress.now().text.is_none().then_some(still)
    }

    /// Builds and checks the finished files. They are not in the game yet.
    fn make(&self, spec: &Spec, game: &Game, working: &Working) -> Result<Report> {
        ensure!(!spec.changes.is_empty(), "pick at least one sound first");
        let spec = spec.parse()?;
        working.say("Keeping the original files safe", 0.05);
        let originals = self.backup(game, &spec.archives())?;
        self.unlock_game_sounds()?;
        let say = |text: &str, done: f32| working.say(text, 0.1 + done * 0.35);
        pack_builder::build_with(&spec, &originals, &game.map, &*game.keys()?, &self.sources, &say)
    }

    pub(crate) fn install(&self, a: ById) -> Result<Vec<Note>> {
        let _writing = self.start_writing()?;
        let working = self.progress.start("Getting ready");
        let spec = self.read_pack(&a.id)?;
        let game = self.game()?;
        install::ensure_closed()?;
        let report = self.make(&spec, &game, &working)?;
        self.put_in(&game, &report.archives, Record::new(a.id, &spec), &working)?;
        Ok(report.notes)
    }

    /// Copies finished files into the game, and remembers what they are.
    pub(crate) fn put_in(
        &self,
        game: &Game,
        archives: &[(String, Vec<u8>)],
        record: Record,
        working: &Working,
    ) -> Result<()> {
        // Files that a pack did not change stay the player's own.
        let archives: Vec<_> = archives.iter().filter(|(name, data)| !vanilla::is_vanilla(name, data)).collect();
        ensure!(!archives.is_empty(), "every file in this pack is the game's own, so there is nothing to put in");
        // On a slow disk this takes far longer than the building.
        working.say("Copying into the game", 0.5);
        let changed: Vec<_> = archives.iter().map(|a| a.0.as_str()).chain(ARCHIVES).collect();
        self.backup(game, &changed)?;
        // `built` says which pack is in the game, so it only changes once the
        // new one is.
        let (built, new) = (self.places.built(), self.places.building());
        let _ = std::fs::remove_dir_all(&new);
        for (name, data) in archives {
            files::write(&new.join(name), data)?;
        }
        install::ensure_closed()?;
        install::install(&new, &game.folder, &self.places.backup())
            .inspect_err(|_| _ = std::fs::remove_dir_all(&new))?;
        // Nothing may say that the last pack is there while its files change.
        let _ = std::fs::remove_file(self.places.installed());
        for name in MANAGED {
            let (from, to) = (new.join(name), built.join(name));
            let moved = match from.exists() {
                true => std::fs::create_dir_all(&built).and_then(|_| std::fs::rename(&from, &to)),
                false if to.exists() => std::fs::remove_file(&to),
                false => Ok(()),
            };
            moved.with_context(|| {
                format!("the pack is in the game, but the app could not keep its own copy of {name}")
            })?;
        }
        let _ = std::fs::remove_dir(&new);
        write_json(&self.places.installed(), &Record { stamps: stamps(game), ..record })
    }

    /// For someone's finished pack, which is put in as it is. Which of its files
    /// do not go in was told when it was opened.
    pub(crate) fn install_files(&self, pack: &Opened) -> Result<()> {
        let _writing = self.start_writing()?;
        let working = self.progress.start("Getting ready");
        let game = self.game()?;
        install::ensure_closed()?;
        let archives: Vec<_> = pack.to_install().cloned().collect();
        let spec = Spec { name: pack.name.clone(), changes: vec![] };
        self.put_in(&game, &archives, Record::new(String::new(), &spec), &working)
    }

    /// Puts the game's own sounds back. Says what could not go back, if there is
    /// something.
    pub(crate) fn restore(&self) -> Result<Option<String>> {
        let _writing = self.start_writing()?;
        let working = self.progress.start("Putting the original sounds back");
        working.say("Putting the original sounds back", 0.5);
        let game = self.game()?;
        install::ensure_closed()?;
        match install::restore(&game.folder, &self.places.backup()) {
            Err(e) if e.is::<install::PainLeft>() || e.downcast_ref::<NotTested>().is_some_and(|n| n.rest_is_back) => {
                Ok(Some(e.to_string()))
            }
            done => done.map(|()| None),
        }
    }

    fn record(&self) -> Option<Record> {
        read_json(&self.places.installed()).ok().flatten()
    }

    /// For when a pack was written differently, but nothing changed for the ear.
    pub(crate) fn installed_is_now(&self, pack: &str, before: u64, spec: &Spec) -> Result<()> {
        match self.record() {
            Some(r) if r.pack == pack && r.hash == format!("{before:016x}") => {
                write_json(&self.places.installed(), &Record { hash: print(spec), ..r })
            }
            _ => Ok(()),
        }
    }

    /// What the game folder has.
    fn installed(&self, game: &Game) -> Result<Installed> {
        install::installed(&game.folder, &self.places.built())
    }

    /// The id of the pack that is in the game, if it is one of the player's.
    /// Goes by sizes and dates, because the list of packs should not wait for
    /// 100 MB to be read.
    pub(crate) fn installed_pack(&self) -> Option<String> {
        let record = self.record()?;
        (record.stamps == stamps(&*self.game().ok()?)).then_some(record.pack)
    }

    pub(crate) fn state(&self) -> Result<GameState> {
        let game = self.game()?;
        let now = self.installed(&game)?;
        let pack = self.record().filter(|_| now == Installed::ThisPack).map(|r| InGame {
            // A pack that was deleted since cannot be out of date.
            stale: self.read_pack(&r.pack).is_ok_and(|s| print(&s) != r.hash),
            id: r.pack,
            name: r.name,
            when: r.when,
        });
        Ok(GameState {
            now: match now {
                Installed::Nothing => Now::Original,
                Installed::ThisPack => Now::Ours,
                Installed::Other => Now::Other,
            },
            pack,
            originals: self.originals(&game).is_ok(),
            running: install::running(),
        })
    }

    /// A `.soundpack` with every sound inside.
    pub(crate) fn export_pack(&self, a: Export) -> Result<()> {
        let spec = self.read_pack(&a.id)?;
        let working = self.progress.start("Collecting the sounds");
        working.say("Collecting the sounds", 0.2);
        share::export(&spec.parse()?, &self.sources, &a.path)
    }

    /// A zip with the finished game files.
    pub(crate) fn export_files(&self, a: Export) -> Result<()> {
        let working = self.progress.start("Getting ready");
        let spec = self.read_pack(&a.id)?;
        let report = self.make(&spec, &*self.game()?, &working)?;
        working.say("Writing the zip", 0.5);
        share::export_files(&spec.name, &report, &a.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_ends_with_the_work() {
        let p = Progress::default();
        let working = p.start("Building");
        working.say("Copying", 7.0);
        assert_eq!(p.now(), Step { text: Some("Copying".into()), done: 1.0 });
        drop(working);
        assert_eq!(p.now(), Step::default());
    }

    #[test]
    fn the_app_is_not_replaced_while_it_writes() {
        let t = crate::testing::Temp::new();
        let s = t.studio();
        let working = s.progress.start("Writing the zip");
        assert!(s.hold_still().is_none());
        drop(working);
        let still = s.hold_still();
        assert!(still.is_some());
        // An install cannot begin any more either.
        assert!(s.start_writing().is_err());
        drop(still);
        assert!(s.start_writing().is_ok());
    }
}
