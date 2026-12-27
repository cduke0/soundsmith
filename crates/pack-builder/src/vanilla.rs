//! Telling the game's original files from changed ones.

use anyhow::{ensure, Context, Result};
use gta_archive::{Archive, Keys};
use gta_audio::Awc;
use sha1::{Digest, Sha1};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::SystemTime;

/// SHA-1 of original files seen so far. Other versions of the game are
/// recognised by [`looks_original`], so this list does not have to be complete.
const KNOWN: &[(&str, &str)] = &[
    ("RESIDENT.rpf", "c42fd227375597ffdde335303dec1d7e88d931fb"),
    ("WEAPONS_PLAYER.rpf", "ee64e7bffe63ceb457fb337746bc11f03293cddc"),
    ("PAIN.rpf", "e934b4a03908c8e1fb912bdf31f58d27a5135daf"),
];

/// Files and sounds in the originals of build 3889. Updates add sounds.
const LEAST: &[(&str, usize, usize)] =
    &[("RESIDENT.rpf", 16, 3458), ("WEAPONS_PLAYER.rpf", 22, 122), ("PAIN.rpf", 63, 1793)];

/// Most sounds, out of 100, that may be silent or a copy of another one. The
/// originals have at most 2. Packs copy one sound to many places.
const MOST_COPIES: usize = 3;
/// Peaks below this, out of 32768, count as silence.
const SILENT: u16 = 300;

/// Whether a file came with the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// On the list of original files.
    Known,
    /// Not on the list, but it passes every test, or did so before.
    Likely,
    /// Changed by this app or by someone else.
    Changed,
    /// Not on the list, and the keys to test it could not be read. It can be
    /// anything, so it may not be replaced and may not count as an original.
    Untested,
}

impl Origin {
    pub fn is_original(self) -> bool {
        matches!(self, Origin::Known | Origin::Likely)
    }
}

/// A file is [`Origin::Untested`], so nothing was done with it. Find it in an
/// error with `downcast_ref`.
#[derive(Debug)]
pub struct NotTested {
    pub name: String,
    /// Whether the other files went back, for [`crate::install::restore`].
    pub rest_is_back: bool,
}

impl NotTested {
    pub(crate) fn new(name: &str) -> Self {
        NotTested { name: name.into(), rest_is_back: false }
    }
}

impl fmt::Display for NotTested {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let done =
            if self.rest_is_back { "It was left alone, and everything else is back." } else { "It was left alone." };
        write!(
            f,
            "Soundsmith could not find out whether {} is an original, because it could not read the keys in GTA5.exe. \
             {done} Close the game and its launcher, then try again. If that does not help, look for a newer version \
             of Soundsmith.",
            self.name
        )
    }
}

impl std::error::Error for NotTested {}

/// What this run of the app has learned, so [`is_vanilla`] can answer for
/// files that are not on the list.
#[derive(Default)]
struct Seen {
    /// Whether a file, by name and SHA-1, passed as an original.
    originals: HashMap<(String, String), bool>,
    built: HashSet<String>,
    /// SHA-1 of files on the disk, until they change.
    files: HashMap<PathBuf, (Stamp, String)>,
}

/// Changes when a file does: its size, its date and its number on the disk. A
/// copy keeps the date, so without the number a file that was replaced by one
/// of the same size could pass for the old one.
pub(crate) type Stamp = (u64, SystemTime, u64);

pub(crate) fn stamp(file: &File) -> std::io::Result<Stamp> {
    let meta = file.metadata()?;
    Ok((meta.len(), meta.modified()?, number(file)))
}

#[cfg(windows)]
fn number(file: &File) -> u64 {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // Safe because the file is open for the whole call, which only writes to `info`.
    let worked = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } != 0;
    if worked {
        (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow)
    } else {
        0
    }
}

#[cfg(not(windows))]
fn number(_: &File) -> u64 {
    0
}

static SEEN: LazyLock<Mutex<Seen>> = LazyLock::new(Default::default);

fn seen() -> MutexGuard<'static, Seen> {
    SEEN.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn sha1_hex(data: &[u8]) -> String {
    hex(Sha1::digest(data).as_slice())
}

fn hex(hash: &[u8]) -> String {
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-1 of a file, remembered until the file changes. The game's archives are
/// over 100 MB, and the app asks about them often.
pub(crate) fn file_hash(path: &Path) -> std::io::Result<String> {
    let file = File::open(path)?;
    let stamp = stamp(&file)?;
    if let Some((_, hash)) = seen().files.get(path).filter(|(old, _)| *old == stamp) {
        return Ok(hash.clone());
    }
    let hash = hash_now(file)?;
    seen().files.insert(path.to_path_buf(), (stamp, hash.clone()));
    Ok(hash)
}

/// SHA-1 of what is in a file right now, for checking a copy.
pub(crate) fn hash_now(mut file: File) -> std::io::Result<String> {
    let mut sha = Sha1::new();
    let mut part = vec![0; 1 << 20];
    loop {
        match file.read(&mut part)? {
            0 => return Ok(hex(sha.finalize().as_slice())),
            n => sha.update(&part[..n]),
        }
    }
}

/// Learns that a file passed as an original. What was found out in this run
/// counts for more.
pub(crate) fn learn_original(name: &str, hash: &str) {
    seen().originals.entry((name.into(), hash.into())).or_insert(true);
}

/// Learns that a file is no original, although it looks like one.
pub(crate) fn learn_foreign(name: &str, hash: &str) {
    seen().originals.insert((name.into(), hash.into()), false);
}

/// Learns which files this app made.
pub(crate) fn learn_built<'a>(hashes: impl IntoIterator<Item = &'a String>) {
    seen().built.extend(hashes.into_iter().cloned());
}

/// Forgets a file, so it is tested again.
pub(crate) fn forget(name: &str, hash: &str) {
    seen().originals.remove(&(name.into(), hash.into()));
}

/// What is known about a file without opening it.
fn remembered(name: &str, hash: &str) -> Option<Origin> {
    if KNOWN.contains(&(name, hash)) {
        return Some(Origin::Known);
    }
    let seen = seen();
    if seen.built.contains(hash) {
        return Some(Origin::Changed);
    }
    let passed = seen.originals.get(&(name.to_string(), hash.to_string()))?;
    Some(if *passed { Origin::Likely } else { Origin::Changed })
}

/// Whether this is an original file, going by the list and by what passed
/// [`looks_original`] before, in this run or when the backup was made.
pub fn is_vanilla(name: &str, data: &[u8]) -> bool {
    is_known_original(name, &sha1_hex(data))
}

pub(crate) fn is_known_original(name: &str, hash: &str) -> bool {
    remembered(name, hash).is_some_and(Origin::is_original)
}

/// Whether this app put a file in the game.
pub(crate) fn is_ours(hash: &str) -> bool {
    seen().built.contains(hash)
}

/// Where the archive `name` in `folder` came from, and its SHA-1. Slow only
/// the first time it sees a version of the game that is not on the list. Without
/// `keys` it looks for the game the folder is in.
pub fn origin(folder: &Path, name: &str, keys: Option<&Keys>) -> Result<(Origin, String)> {
    let path = folder.join(name);
    let hash = file_hash(&path).with_context(|| format!("could not read {}", path.display()))?;
    if let Some(origin) = remembered(name, &hash) {
        return Ok((origin, hash));
    }
    let data = std::fs::read(&path).with_context(|| format!("could not read {}", path.display()))?;
    let passed = if has_plain_sounds(&data) {
        false
    } else if let Some(keys) = keys {
        looks_original(name, &data, keys).is_ok()
    } else if let Some(keys) = keys_near(folder) {
        looks_original(name, &data, &keys).is_ok()
    } else {
        // Nothing was learned, so it is tested again next time.
        return Ok((Origin::Untested, hash));
    };
    seen().originals.insert((name.to_string(), hash.clone()), passed);
    Ok((if passed { Origin::Likely } else { Origin::Changed }, hash))
}

/// The keys of the game a folder is part of.
pub(crate) fn keys_near(folder: &Path) -> Option<Arc<Keys>> {
    type Read = (PathBuf, Stamp, Option<Arc<Keys>>);
    static LAST: Mutex<Option<Read>> = Mutex::new(None);
    let exe = folder.ancestors().map(|f| f.join("GTA5.exe")).find(|p| p.is_file())?;
    // One that is in use now may work in a moment. One without keys will not.
    let stamp = File::open(&exe).and_then(|f| stamp(&f)).ok()?;
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((.., keys)) = last.as_ref().filter(|(path, old, _)| *path == exe && *old == stamp) {
        return keys.clone();
    }
    let keys = Keys::from_exe(&exe).ok().map(Arc::new);
    *last = Some((exe, stamp, keys.clone()));
    keys
}

/// Spots most changed archives without the game's keys: files start on
/// 512-byte blocks, and only a sound file that is not encrypted shows its
/// `ADAT` mark there.
fn has_plain_sounds(archive: &[u8]) -> bool {
    !Archive::is_encrypted(archive) || archive.chunks(512).any(|block| block.starts_with(b"ADAT"))
}

/// Tests a file that is not on the list of originals, for example after a game
/// update. Rockstar encrypts the file list and every sound file, while packs
/// write changed sound files plain. All 101 sound files in the three archives of
/// build 3889 are encrypted, without exception. A pack that encrypts its sound
/// files again is still caught when it mutes or copies more than a few sounds.
pub fn looks_original(name: &str, data: &[u8], keys: &Keys) -> Result<()> {
    let (_, files, sounds) =
        LEAST.iter().find(|l| l.0 == name).with_context(|| format!("{name} is not a sound archive"))?;
    ensure!(Archive::is_encrypted(data), "its file list is not encrypted");
    let archive = Archive::parse(data, name, keys)?;
    ensure!(archive.files.len() >= *files, "it has {} sound files instead of {files}", archive.files.len());
    let counts = crate::try_parallel(&archive.files, |f| {
        let awc = Awc::parse(&f.data, &keys.awc).with_context(|| f.name.clone())?;
        ensure!(awc.was_encrypted, "{} is not encrypted", f.name);
        let mut different = HashSet::new();
        let mut copies = 0;
        for s in awc.streams.iter().filter(|s| s.format().is_ok()) {
            s.check().with_context(|| f.name.clone())?;
            let sound = s.sound()?.samples;
            let silent = sound.iter().all(|v| v.unsigned_abs() < SILENT);
            copies += (silent || !different.insert(sound)) as usize;
        }
        Ok((awc.streams.len(), copies))
    })?;
    let total: usize = counts.iter().map(|c| c.0).sum();
    let copies: usize = counts.iter().map(|c| c.1).sum();
    ensure!(total >= *sounds, "it has {total} sounds instead of {sounds}");
    ensure!(copies * 100 <= total * MOST_COPIES, "{copies} of its sounds are silent or copies");
    Ok(())
}

pub fn sfx_folder(game: &Path) -> PathBuf {
    game.join("x64").join("audio").join("sfx")
}

/// Reads a file and fails unless it is an original. Without `keys` this is only
/// for files that were looked at before.
pub fn read_original(folder: &Path, name: &str, keys: Option<&Keys>) -> Result<Vec<u8>> {
    let path = folder.join(name);
    let (origin, hash) = origin(folder, name, keys)?;
    ensure!(origin != Origin::Untested, NotTested::new(name));
    ensure!(origin.is_original(), "{} is not an original game file", path.display());
    let data = std::fs::read(&path).with_context(|| format!("could not read {}", path.display()))?;
    ensure!(sha1_hex(&data) == hash, "{} changed while it was being read", path.display());
    Ok(data)
}
