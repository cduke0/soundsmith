//! The game's original sound files, opened when they are first needed. Opening
//! them takes most of the time of a small build, so they are kept.

use crate::cache::Cache;
use crate::vanilla::{self, NotTested, Origin, Stamp};
use crate::{folder_of, try_parallel, ARCHIVES, MANAGED, PAIN};
use anyhow::{ensure, Context, Result};
use gta_archive::{Keys, Volume};
use gta_audio::{Awc, Shape, Stream};
use gun_map::SoundRef;
use sound_engine::Clip;
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// All of `RESIDENT.rpf` is 112 MB. A pack rarely needs more than half of it.
const MOST_BYTES: usize = 140 << 20;

/// One `.awc` out of an original archive.
pub struct OriginalFile {
    pub awc: Awc,
    /// Its size in the archive.
    pub size: usize,
    pub(crate) shape: Shape,
    index: HashMap<u32, usize>,
}

impl OriginalFile {
    pub(crate) fn new(raw: &[u8], keys: &Keys) -> Result<Self> {
        let awc = Awc::parse(raw, &keys.awc)?;
        let index = awc.streams.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
        Ok(OriginalFile { size: raw.len(), shape: awc.shape(), index, awc })
    }

    pub fn stream(&self, id: u32) -> Option<&Stream> {
        self.index.get(&id).map(|i| &self.awc.streams[*i])
    }

    /// The sounds in it that can be played. A few entries are something else.
    pub fn sounds(&self) -> Vec<u32> {
        self.awc.streams.iter().filter(|s| s.format().is_ok()).map(|s| s.id).collect()
    }
}

pub struct Originals {
    folder: PathBuf,
    /// By folder name, such as `resident`.
    archives: Vec<(String, Volume)>,
    stamps: Vec<Option<Stamp>>,
    open: Mutex<Cache<Arc<OriginalFile>>>,
    /// One lock for each file that is being opened or was. The first screen asks
    /// for dozens of sounds at once, most of them in the same large file. If
    /// everyone unpacked it for themselves, that would take over a gigabyte.
    turns: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

fn stamps(folder: &Path) -> Vec<Option<Stamp>> {
    let stamp = |name: &str| File::open(folder.join(name)).and_then(|f| vanilla::stamp(&f)).ok();
    MANAGED.iter().map(|n| stamp(n)).collect()
}

impl Originals {
    /// `folder` must hold unmodified game files. `PAIN.rpf` may be missing.
    pub fn open(folder: &Path, keys: &Keys) -> Result<Self> {
        let stamps = stamps(folder);
        let mut archives = Vec::new();
        for name in MANAGED {
            let path = folder.join(name);
            if name == PAIN && !path.exists() {
                continue;
            }
            let (origin, _) = vanilla::origin(folder, name, Some(keys))?;
            if name == PAIN && !origin.is_original() {
                continue;
            }
            ensure!(origin != Origin::Untested, NotTested::new(name));
            ensure!(origin.is_original(), "{} is not an original game file", path.display());
            archives.push((folder_of(name), Volume::open(&path, keys, &|_| false)?));
        }
        debug_assert!(archives.len() >= ARCHIVES.len());
        Ok(Originals {
            folder: folder.to_path_buf(),
            archives,
            stamps,
            open: Mutex::new(Cache::new(MOST_BYTES)),
            turns: Mutex::default(),
        })
    }

    /// Whether this is what is in `folder` now.
    pub(crate) fn is_current(&self, folder: &Path) -> bool {
        self.folder == folder && self.stamps == stamps(folder)
    }

    pub(crate) fn has(&self, archive: &str) -> bool {
        self.archives.iter().any(|(name, _)| *name == folder_of(archive))
    }

    /// The sound files in an archive, like `resident/weapons`.
    pub fn files(&self, archive: &str) -> Vec<String> {
        let folder = folder_of(archive);
        let volumes = self.archives.iter().filter(|(name, _)| *name == folder);
        let names = volumes.flat_map(|(_, v)| v.files.iter().filter_map(|f| f.name().strip_suffix(".awc")));
        names.map(|n| format!("{folder}/{n}")).collect()
    }

    fn kept(&self) -> MutexGuard<'_, Cache<Arc<OriginalFile>>> {
        self.open.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Opens several files at once. Starting threads takes longer than getting
    /// files that are already open, so those are left out.
    pub(crate) fn files_at_once(&self, files: &[&str], keys: &Keys) -> Result<Vec<Arc<OriginalFile>>> {
        let mut open: Vec<_> = files.iter().map(|f| self.kept().get(f)).collect();
        let missing: Vec<_> = files.iter().zip(&open).filter(|(_, o)| o.is_none()).map(|(f, _)| *f).collect();
        let mut opened = try_parallel(&missing, |f| self.file(f, keys))?.into_iter();
        for place in open.iter_mut().filter(|o| o.is_none()) {
            *place = opened.next();
        }
        Ok(open.into_iter().flatten().collect())
    }

    /// `file` is like `resident/weapons`.
    pub fn file(&self, file: &str, keys: &Keys) -> Result<Arc<OriginalFile>> {
        if let Some(open) = self.kept().get(file) {
            return Ok(open);
        }
        let missing = || format!("there is no sound file called {file}");
        let (folder, name) = file.split_once('/').with_context(missing)?;
        let (_, volume) = self.archives.iter().find(|(n, _)| n == folder).with_context(missing)?;
        let entry = volume.files.iter().find(|f| f.name().strip_suffix(".awc") == Some(name)).with_context(missing)?;
        let turn = self.turns.lock().unwrap_or_else(|e| e.into_inner()).entry(file.to_string()).or_default().clone();
        let _mine = turn.lock().unwrap_or_else(|e| e.into_inner());
        // Someone else may have opened it in the meantime.
        if let Some(open) = self.kept().get(file) {
            return Ok(open);
        }
        let raw = volume.read(entry, keys)?;
        let open = Arc::new(OriginalFile::new(&raw, keys).with_context(|| format!("in {file}"))?);
        self.kept().put(file.to_string(), open.clone(), raw.len());
        Ok(open)
    }

    /// A sound as it is stored, and how much the game turns it up or down.
    pub fn sound(&self, sound: &SoundRef, keys: &Keys) -> Result<(Clip, f32)> {
        let file = self.file(&sound.file, keys)?;
        let stream =
            file.stream(sound.id).with_context(|| format!("there is no sound {:08X} in {}", sound.id, sound.file))?;
        Ok((Clip::from_sound(&stream.sound()?), stream.format()?.level_db()))
    }
}
