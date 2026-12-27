//! Safe copies of the game's original files, a set for every version of the
//! game. Someone can have two copies of the game that are not the same version,
//! and the files of one can keep the other from starting.
//!
//! ```text
//! backup/originals.json              what is known about files, for all versions
//! backup/<version>/RESIDENT.rpf      an original of that version
//! backup/<version>/before-update/    originals that were replaced by others
//! ```
//!
//! A version is named after its `GTA5.exe`, which every update changes. Files
//! are only ever added to `before-update`.

use crate::vanilla::{
    self, file_hash, hash_now, is_known_original, is_ours, keys_near, origin, sfx_folder, NotTested, Origin,
};
use crate::{ARCHIVES, MANAGED, PAIN};
use anyhow::{bail, ensure, Context, Result};
use gta_archive::Keys;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::File;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Kept in the backup folder.
const LIST: &str = "originals.json";
/// Held while the backup or its list changes.
const LOCK: &str = "in-use";
/// Where replaced originals go, inside the folder of their version.
const OLDER: &str = "before-update";
/// How many installed files are remembered.
const REMEMBER: usize = 300;
/// Letters of the program's SHA-1 in the name of a version.
const NAME: usize = 16;

/// A file in the game passes as an original, but it is not the one in the
/// backup, and the game's program did not change. It could be the rest of an
/// update or a very well made pack, so the player has to decide. Find it in an
/// error with `downcast_ref`.
#[derive(Debug)]
pub struct Unsure(pub String);

impl fmt::Display for Unsure {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "{} in the game looks like an original, but it is not the one Soundsmith has a copy of. If the game was \
             just updated, choose your game folder here, and Soundsmith keeps the new files. If it was not, verify the \
             game files in the Epic, Steam or Rockstar launcher.",
            self.0
        )
    }
}

impl std::error::Error for Unsure {}

/// The game's file was changed, and there is no original of it for this version
/// of the game. Find it in an error with `downcast_ref`.
#[derive(Debug)]
pub struct NoOriginal {
    pub name: String,
    /// There are originals, but of another version. They must not go in.
    pub of_another_version: bool,
}

impl fmt::Display for NoOriginal {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        const TRY: &str = "Verify the game files in the Epic, Steam or Rockstar launcher, then try again.";
        let name = &self.name;
        if self.of_another_version {
            return write!(
                f,
                "The game was updated, but {name} in it was changed by something else. Soundsmith only has originals \
                 of another version of the game, and those could keep it from starting. {TRY}"
            );
        }
        write!(f, "{name} in the game is already changed, and there is no copy of the original. {TRY}")
    }
}

impl std::error::Error for NoOriginal {}

/// What is known about files, whatever version they are from.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct List {
    /// SHA-1 of files that passed as originals, by archive.
    originals: BTreeMap<String, Vec<String>>,
    /// SHA-1 of originals the player chose by hand. Only the player replaces them.
    chosen: Vec<String>,
    /// SHA-1 of files that looked like originals, until the player chose others
    /// for the same game.
    foreign: Vec<String>,
    /// SHA-1 of files this app put in the game, so they never pass.
    built: Vec<String>,
    /// The original that each of those took the place of. With it, a pack that
    /// is still in the game after an update can be taken out again.
    instead_of: BTreeMap<String, String>,
    /// Backups used to have the files of one version, right in the backup
    /// folder. This is the SHA-1 of the `GTA5.exe` they belong to.
    #[serde(skip_serializing_if = "Option::is_none")]
    exe: Option<String>,
}

impl List {
    fn load(folder: &Path) -> Result<Self> {
        let path = folder.join(LIST);
        let read = match std::fs::read(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => vec![],
            // Going on without it would replace it with an empty one.
            read => read.with_context(|| format!("could not read {}", path.display()))?,
        };
        // A damaged one only means the files are tested again.
        let list: List = serde_json::from_slice(&read).unwrap_or_default();
        for (name, hashes) in &list.originals {
            hashes.iter().for_each(|h| vanilla::learn_original(name, h));
        }
        for name in MANAGED {
            list.foreign.iter().for_each(|h| vanilla::learn_foreign(name, h));
        }
        vanilla::learn_built(&list.built);
        Ok(list)
    }

    fn save(&self, folder: &Path) -> Result<()> {
        std::fs::create_dir_all(folder)?;
        let part = folder.join(format!("{LIST}.part"));
        std::fs::write(&part, serde_json::to_vec_pretty(self)?)?;
        settle(&part, &folder.join(LIST)).context("could not update the list of original files")
    }

    /// Says whether it is new.
    fn add_original(&mut self, name: &str, hash: &str) -> bool {
        let list = self.originals.entry(name.into()).or_default();
        let new = !list.iter().any(|h| h == hash);
        if new {
            list.push(hash.into());
        }
        new
    }
}

/// The backup as one copy of the game sees it. Only one program at a time has
/// one, so do not hold it while calling something else in here.
pub(crate) struct Backup<'a> {
    game: &'a Path,
    root: &'a Path,
    /// The originals of the game's own version.
    folder: PathBuf,
    list: List,
    _turn: Option<File>,
}

impl<'a> Backup<'a> {
    pub fn open(game: &'a Path, root: &'a Path) -> Result<Self> {
        ensure_not_the_game(game, root)?;
        let _turn = turn(root);
        let list = List::load(root)?;
        let mut backup = Backup { game, root, folder: root.join(version_of(game)?), list, _turn };
        backup.adopt()?;
        for name in MANAGED {
            backup.inherit(name)?;
        }
        Ok(backup)
    }

    fn save(&self) -> Result<()> {
        self.list.save(self.root)
    }

    /// Moves a backup from before every version had its own folder.
    fn adopt(&mut self) -> Result<()> {
        let old: Vec<&str> = MANAGED.into_iter().filter(|n| self.root.join(n).is_file()).collect();
        let to = match self.list.exe.as_deref().and_then(version) {
            Some(version) => self.root.join(version),
            // Nobody wrote down the version, such as when the player chose the
            // files. They are for this game if it has nothing else.
            None if old.iter().all(|n| self.fits(n)) => self.folder.clone(),
            None => return Ok(()),
        };
        if old.is_empty() {
            return Ok(());
        }
        std::fs::create_dir_all(&to)?;
        for name in old {
            // One that is there already was checked for this very version.
            let place = if to.join(name).exists() { free_place(&to, name, None)? } else { to.join(name) };
            std::fs::rename(self.root.join(name), place)
                .with_context(|| format!("could not move the backup of {name}"))?;
        }
        self.list.exe = None;
        self.save()
    }

    /// Whether a file of an unknown version can belong to this game.
    fn fits(&self, name: &str) -> bool {
        match origin(&sfx_folder(self.game), name, None) {
            Ok((Origin::Untested, _)) => false,
            Ok((o, now)) if o.is_original() => file_hash(&self.root.join(name)).is_ok_and(|h| h == now),
            _ => true,
        }
    }

    /// An update often leaves the sound files alone, and a pack that is in them.
    /// The original below that pack is then also the one of the new version.
    fn inherit(&mut self, name: &str) -> Result<()> {
        if self.kept(name).is_some() {
            return Ok(());
        }
        let Some(built) = file_hash(&sfx_folder(self.game).join(name)).ok().filter(|h| is_ours(h)) else {
            return Ok(());
        };
        let found = match self.list.instead_of.get(&built) {
            Some(original) => self.copies(name, true).into_iter().find(|c| file_hash(c).is_ok_and(|h| h == *original)),
            // It is from before that was written down. With only one original
            // there is no doubt.
            None => {
                let mut all: BTreeMap<String, PathBuf> = BTreeMap::new();
                for copy in self.copies(name, false) {
                    if let Some(hash) = file_hash(&copy).ok().filter(|h| is_known_original(name, h)) {
                        all.insert(hash, copy);
                    }
                }
                all.pop_first().filter(|_| all.is_empty()).map(|c| c.1)
            }
        };
        found.map_or(Ok(()), |copy| self.take(&copy, name))
    }

    /// Every file with this name in the backup, for any version.
    fn copies(&self, name: &str, older: bool) -> Vec<PathBuf> {
        let folders = |of: &Path| -> Vec<PathBuf> {
            let all = std::fs::read_dir(of).into_iter().flatten().flatten().map(|f| f.path());
            let mut all: Vec<_> = all.filter(|p| p.is_dir()).collect();
            all.sort();
            all
        };
        let mut places = vec![self.root.to_path_buf()];
        places.extend(folders(self.root).into_iter().filter(|f| !f.ends_with(OLDER)));
        if older {
            let replaced = places.iter().map(|p| p.join(OLDER)).flat_map(|p| folders(&p).into_iter().chain([p]));
            places.extend(replaced.collect::<Vec<_>>());
        }
        places.into_iter().map(|p| p.join(name)).filter(|p| p.is_file()).collect()
    }

    /// The original of this version, if there is one.
    pub fn kept(&self, name: &str) -> Option<(Origin, String)> {
        kept(self.game, &self.folder, name)
    }

    pub fn read(&self, name: &str) -> Result<Vec<u8>> {
        ensure!(self.kept(name).is_some(), self.nothing_for(name));
        vanilla::read_original(&self.folder, name, None)
    }

    fn nothing_for(&self, name: &str) -> NoOriginal {
        let of_another_version = self.copies(name, false).iter().any(|c| !c.starts_with(&self.folder));
        NoOriginal { name: name.into(), of_another_version }
    }

    /// Changed by something else than this app.
    fn is_foreign(&self, name: &str) -> bool {
        origin(&sfx_folder(self.game), name, None).is_ok_and(|(o, h)| o == Origin::Changed && !is_ours(&h))
    }

    /// Makes sure there is an original of this version.
    fn ensure(&mut self, name: &str) -> Result<()> {
        let sfx = sfx_folder(self.game);
        let now = origin(&sfx, name, None);
        if let Some((_, kept)) = self.kept(name) {
            if self.list.add_original(name, &kept) {
                self.save()?;
            }
            return match now.ok().filter(|(_, now)| *now != kept) {
                // An install would go over it, and it could be the only copy.
                Some((Origin::Untested, _)) => bail!(NotTested::new(name)),
                Some((origin, _)) if origin.is_original() && !self.list.chosen.contains(&kept) => {
                    ensure!(origin == Origin::Known, Unsure(name.into()));
                    self.take(&sfx.join(name), name)
                }
                _ => Ok(()),
            };
        }
        let (origin, now) = now?;
        match origin {
            Origin::Known => {}
            Origin::Likely => {
                // There is a file of an unknown version, and it says something else.
                let unknown = file_hash(&self.root.join(name)).ok();
                ensure!(unknown.is_none_or(|h| h == now), Unsure(name.into()));
                // Next to someone's pack this could be a part of it.
                let other = ARCHIVES.into_iter().find(|n| self.kept(n).is_none() && self.is_foreign(n));
                if let Some(other) = other {
                    bail!(self.nothing_for(other));
                }
            }
            Origin::Untested => bail!(NotTested::new(name)),
            Origin::Changed => bail!(self.nothing_for(name)),
        }
        self.take(&sfx.join(name), name)
    }

    /// Copies a file that was checked into the folder of this version. One that
    /// is replaced moves to a folder of its own.
    fn take(&mut self, from: &Path, name: &str) -> Result<()> {
        let hash = file_hash(from)?;
        let target = self.folder.join(name);
        if !file_hash(&target).is_ok_and(|h| h == hash) {
            std::fs::create_dir_all(&self.folder)?;
            let part = self.folder.join(format!("{name}.part"));
            let _ = std::fs::remove_file(&part);
            // Many versions have the very same file. A second name for it costs
            // no space. Never one for the file in the game, which others change.
            let same = self.copies(name, true).into_iter().find(|c| file_hash(c).is_ok_and(|h| h == hash));
            if !same.is_some_and(|copy| std::fs::hard_link(copy, &part).is_ok()) {
                std::fs::copy(from, &part).with_context(|| format!("could not copy {name} into the backup"))?;
            }
            if !File::open(&part).and_then(hash_now).is_ok_and(|h| h == hash) {
                let _ = std::fs::remove_file(&part);
                bail!("the backup of {name} did not copy correctly");
            }
            // The copy is read-only if the file is, and then it could not be flushed.
            let mut may = part.metadata()?.permissions();
            if may.readonly() {
                #[allow(clippy::permissions_set_readonly_false)]
                may.set_readonly(false);
                std::fs::set_permissions(&part, may)?;
            }
            self.put_aside(name)?;
            settle(&part, &target).with_context(|| format!("could not finish the backup of {name}"))?;
        }
        self.list.add_original(name, &hash);
        self.save()
    }

    /// Keeps what is about to be replaced, unless it is surely no original.
    fn put_aside(&self, name: &str) -> Result<()> {
        let target = self.folder.join(name);
        if !target.exists() {
            return Ok(());
        }
        let keys = keys_near(self.game);
        let (origin, hash) = origin(&self.folder, name, keys.as_deref())?;
        if origin == Origin::Changed && !self.list.foreign.contains(&hash) {
            return Ok(());
        }
        std::fs::rename(&target, free_place(&self.folder, name, Some(&hash))?)
            .with_context(|| format!("could not move the old backup of {name}"))
    }
}

/// Where a replaced file can go without replacing another one: `before-update`,
/// or a number in there. The game's keys go by the name of a file, so that stays
/// as it is. With its SHA-1, a place that has the very same file is fine too.
fn free_place(folder: &Path, name: &str, hash: Option<&str>) -> Result<PathBuf> {
    let older = folder.join(OLDER);
    let numbered = (2..).map(|n: u32| older.join(n.to_string()));
    let mut all = std::iter::once(older.clone()).chain(numbered).map(|f| f.join(name));
    let free = |p: &PathBuf| !p.exists() || hash.is_some_and(|hash| file_hash(p).is_ok_and(|h| h == hash));
    let place = all.find(free).context("there is no place for the old backup")?;
    std::fs::create_dir_all(place.parent().unwrap_or(&older))?;
    Ok(place)
}

/// The name of a version, from the SHA-1 of its `GTA5.exe`.
fn version(exe: &str) -> Option<&str> {
    exe.get(..NAME).filter(|v| v.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn version_of(game: &Path) -> Result<String> {
    let exe = game.join("GTA5.exe");
    let hash = file_hash(&exe).with_context(|| format!("could not read {}", exe.display()))?;
    version(&hash).map(String::from).context("GTA5.exe has no name")
}

/// A file in the backup, if it is an original. Also when the backup's own list
/// is lost: it is then tested with the keys of the game.
fn kept(game: &Path, folder: &Path, name: &str) -> Option<(Origin, String)> {
    let look = |keys: Option<&Keys>| origin(folder, name, keys).ok().filter(|(o, _)| o.is_original());
    look(None).or_else(|| {
        // Only files that are there, because reading the keys takes a moment.
        folder.join(name).is_file().then(|| keys_near(game))?.and_then(|keys| look(Some(&keys)))
    })
}

/// Only one copy of the program at a time may change the backup or its list.
/// The others wait. A folder that cannot be written to needs no turns.
fn turn(root: &Path) -> Option<File> {
    std::fs::create_dir_all(root).ok()?;
    let file = File::options().create(true).write(true).truncate(false).open(root.join(LOCK)).ok()?;
    file.lock().ok()?;
    Some(file)
}

/// Gives a finished file its name, and waits until all of it is on the disk.
/// The game's files are replaced right after this, and a power cut must not
/// leave a pack in the game and a backup full of zeros.
fn settle(part: &Path, target: &Path) -> std::io::Result<()> {
    let flush = |path: &Path| std::fs::OpenOptions::new().write(true).open(path)?.sync_all();
    flush(part)?;
    std::fs::rename(part, target)?;
    // The new name can be on another disk than the game, so it has to be there too.
    flush(target)
}

/// The full path of a folder that may not be there yet, with every link followed.
fn real_path(path: &Path) -> PathBuf {
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let there = full.ancestors().find_map(|a| Some((a, a.canonicalize().ok()?)));
    there.map_or_else(|| full.clone(), |(a, real)| real.join(full.strip_prefix(a).unwrap_or(Path::new(""))))
}

/// With the game's sound folder as the backup, a pack would go over the only
/// originals there are.
fn ensure_not_the_game(game: &Path, root: &Path) -> Result<()> {
    ensure!(
        !real_path(root).starts_with(real_path(&sfx_folder(game))),
        "the originals cannot be kept in the game's own sound folder, because packs go there. Choose another folder"
    );
    Ok(())
}

/// Refuses a backup folder anywhere inside a game, this one or another. For
/// folders that a person typed.
pub fn ensure_own_folder(root: &Path) -> Result<()> {
    let real = real_path(root);
    let game = real.ancestors().find(|a| ["GTA5.exe", "GTA5_Enhanced.exe"].iter().any(|exe| a.join(exe).is_file()));
    ensure!(
        game.is_none(),
        "{} is inside a game folder. Keep the originals somewhere else, because packs and updates replace files there",
        root.display()
    );
    Ok(())
}

/// Makes sure `root` holds both original files of this version of the game,
/// copying them from the game if needed, and gives back the folder they are in.
/// Call it before every build and install: it takes no time when nothing
/// changed, and it is what notices a game update.
///
/// A file that is not on the list of known originals is only taken when nothing
/// else in the game is from someone's pack, and it never replaces a good copy.
/// When it cannot tell an update from a pack, it fails with [`Unsure`].
pub fn ensure_backup(game: &Path, root: &Path) -> Result<PathBuf> {
    ensure_backup_of(game, root, &ARCHIVES)
}

/// The same for the given archives, such as [`crate::PackSpec::archives`].
pub fn ensure_backup_of(game: &Path, root: &Path, names: &[&str]) -> Result<PathBuf> {
    let mut backup = Backup::open(game, root)?;
    for name in names {
        backup.ensure(name)?;
    }
    // Screams that were needed once are kept for a new version too, before
    // something else can change them. Nobody asked, so it may fail.
    if backup.kept(PAIN).is_none() && !backup.copies(PAIN, false).is_empty() {
        let _ = backup.ensure(PAIN);
    }
    Ok(backup.folder)
}

/// The folder to read the game's own sounds from: the backup, or the game itself
/// as long as there is none. Fails like [`ensure_backup`] when neither has the
/// originals.
pub fn originals_of(game: &Path, root: &Path) -> Result<PathBuf> {
    let folder = root.join(version_of(game)?);
    let complete = |folder: &Path| ARCHIVES.iter().all(|name| kept(game, folder, name).is_some());
    List::load(root)?;
    if complete(&folder) {
        return Ok(folder);
    }
    let sfx = sfx_folder(game);
    if complete(&sfx) {
        return Ok(sfx);
    }
    // A pack can still be in the game after an update, over an original that is
    // here for the version before. This also waits for a copy that is being
    // made, so it comes last.
    ensure_backup(game, root)
}

/// Takes the originals for `game` from a folder the player chose, after checking
/// them. That can be the game's own, to keep new files after an update. An
/// `originals.json` in there counts for nothing. Files that are not on the list
/// of known ones are tested with `keys`, or those of the game.
pub fn import_backup(game: &Path, folder: &Path, root: &Path, keys: Option<&Keys>) -> Result<()> {
    let mut backup = Backup::open(game, root)?;
    let near = keys.is_none().then(|| keys_near(folder).or_else(|| keys_near(game))).flatten();
    let keys = keys.or(near.as_deref());
    let sfx = sfx_folder(game);
    let own = real_path(folder) == real_path(&sfx);
    let mut good = BTreeMap::new();
    for name in MANAGED {
        let path = folder.join(name);
        // PAIN.rpf is only taken along when a good one is there.
        if name == PAIN && !path.is_file() {
            continue;
        }
        let hash = file_hash(&path).with_context(|| format!("could not read {}", path.display()))?;
        // The player may have changed their mind about it.
        if backup.list.foreign.contains(&hash) {
            backup.list.foreign.retain(|h| *h != hash);
            vanilla::forget(name, &hash);
        }
        match origin(folder, name, keys)?.0 {
            o if o.is_original() => _ = good.insert(name, hash),
            _ if name == PAIN => {}
            Origin::Untested => bail!(NotTested::new(name)),
            _ => bail!("{} is not an original game file", path.display()),
        }
    }
    for (name, hash) in good {
        backup.take(&folder.join(name), name)?;
        backup.list.chosen.retain(|h| *h != hash);
        if !own {
            // What the game has instead is a pack then, however well it is made.
            if let Ok((Origin::Likely, now)) = origin(&sfx, name, None) {
                if now != hash {
                    backup.list.originals.entry(name.into()).or_default().retain(|h| *h != now);
                    vanilla::learn_foreign(name, &now);
                    backup.list.foreign.push(now);
                }
            }
            backup.list.chosen.push(hash);
        }
    }
    backup.save()
}

/// Remembers files that are about to go in the game, so they never count as originals.
pub(crate) fn remember_built(game: &Path, root: &Path, files: &[(&str, String)]) -> Result<()> {
    let _turn = turn(root);
    let mut list = List::load(root)?;
    // Files that are in the game now may stay for hundreds of installs, so they
    // may not be the next ones to be forgotten.
    let sfx = sfx_folder(game);
    let there = MANAGED.iter().filter_map(|n| file_hash(&sfx.join(n)).ok()).filter(|h| is_ours(h));
    let new: Vec<_> = files.iter().filter(|(name, hash)| !is_known_original(name, hash)).collect();
    if let Ok(version) = version_of(game) {
        for (name, hash) in &new {
            if let Ok(original) = file_hash(&root.join(&version).join(name)) {
                list.instead_of.insert(hash.clone(), original);
            }
        }
    }
    for hash in there.chain(new.into_iter().map(|f| f.1.clone())).collect::<Vec<_>>() {
        list.built.retain(|h| *h != hash);
        list.built.push(hash);
    }
    let extra = list.built.len().saturating_sub(REMEMBER);
    list.built.drain(..extra);
    let left: BTreeSet<_> = list.built.iter().cloned().collect();
    list.instead_of.retain(|built, _| left.contains(built));
    vanilla::learn_built(&list.built);
    list.save(root)
}

#[cfg(test)]
mod tests;
