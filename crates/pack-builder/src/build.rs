//! Building a pack from original files, then checking the result.

use crate::fit::{finish, fit, Built, Fit, Sounds};
use crate::notes::notes;
use crate::originals::OriginalFile;
use crate::plan::{plan, Action, Plan};
use crate::source::GameSounds;
use crate::{folder_of, try_parallel, vanilla, PackSpec, Sources, MANAGED, PAIN};
use anyhow::{ensure, Context, Result};
use gta_archive::{Archive, Keys};
use gta_audio::{Awc, Stream};
use gun_map::GunMap;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::Path;
use std::sync::Arc;

/// What a pack does to each sound of one file.
pub(crate) type FileActions = HashMap<u32, Action>;

/// Largest `.awc` in the original `WEAPONS_PLAYER.rpf`. Every working pack
/// looked at stays under it.
const GUN_FILE_LIMIT: usize = 383_588;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    /// Other guns or sounds change too.
    Shared,
    /// A sound was made smaller to fit.
    Size,
    Info,
}

/// Something the player should know, in plain words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Note {
    pub kind: NoteKind,
    pub text: String,
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// How full a changed sound file is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FileUse {
    /// Like `resident/weapons`.
    pub file: String,
    /// Bytes.
    pub used: usize,
    /// The game cannot use a larger file.
    pub limit: usize,
    /// What was done to the new sounds to make them fit, if anything.
    pub squeezed: Option<String>,
}

pub struct Report {
    /// One line per changed sound file.
    pub changed: Vec<String>,
    pub files: Vec<FileUse>,
    pub notes: Vec<Note>,
    /// Finished archives: file name and contents. Only those that changed.
    pub archives: Vec<(String, Vec<u8>)>,
}

/// What a pack would come out as, without building it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Measured {
    pub files: Vec<FileUse>,
    pub notes: Vec<Note>,
}

/// One sound file a pack changes, and how its sounds are made to fit.
pub(crate) struct Job {
    pub name: String,
    pub original: Arc<OriginalFile>,
    pub actions: FileActions,
    pub fit: Fit,
}

/// Builds in memory. `originals` must hold unmodified game files. Sound paths
/// are relative to the pack file; for `my:` ids and progress see [`build_with`].
pub fn build(spec: &PackSpec, originals: &Path, map: &GunMap, keys: &Keys) -> Result<Report> {
    let sources = Sources::new(Path::new(""));
    sources.set_game(GameSounds { originals: originals.to_path_buf(), keys: Arc::new(keys.clone()) });
    build_with(spec, originals, map, keys, &sources, &|_, _| {})
}

/// The same with the app's own sounds. `progress` gets what is being done, in
/// plain words, and how far it is from 0 to 1.
pub fn build_with(
    spec: &PackSpec,
    originals: &Path,
    map: &GunMap,
    keys: &Keys,
    sources: &Sources,
    progress: &dyn Fn(&str, f32),
) -> Result<Report> {
    progress("Preparing your sounds", 0.0);
    let (jobs, plan) = prepare(spec, originals, map, keys, sources)?;
    ensure!(
        !plan.missing_pain,
        "this pack changes screams, but there is no copy of the original {PAIN} in {}",
        originals.display()
    );
    progress("Making the sound files", 0.2);
    let finished =
        try_parallel(&jobs, |j| finish(&j.original, &j.actions, &j.fit).with_context(|| format!("in {}", j.name)))?;

    let mut report =
        Report { changed: vec![], files: uses(&jobs), notes: notes(spec, map, &jobs, plan)?, archives: vec![] };
    let mut finished: BTreeMap<&str, (&Job, Built)> =
        jobs.iter().zip(finished).map(|(j, f)| (j.name.as_str(), (j, f))).collect();
    for (name, (job, done)) in &finished {
        let new = job.actions.iter().filter(|(_, a)| !matches!(a, Action::Mute)).count();
        let silent = done.sounds.values().filter(|s| s.is_none()).count();
        report.changed.push(format!("{name}: {} changed, {silent} silenced", new - done.looping));
    }

    let names: Vec<_> =
        MANAGED.into_iter().filter(|n| jobs.iter().any(|j| j.name.starts_with(&(folder_of(n) + "/")))).collect();
    for (i, name) in names.iter().enumerate() {
        let at = |part: f32| 0.5 + 0.5 * (i as f32 + part) / names.len() as f32;
        progress(&format!("Writing {name}"), at(0.0));
        let mut archive = Archive::parse(&vanilla::read_original(originals, name, Some(keys))?, name, keys)?;
        let mut done = HashMap::new();
        for f in &mut archive.files {
            let file = format!("{}/{}", folder_of(name), f.name.to_lowercase().trim_end_matches(".awc"));
            if let Some((job, finished)) = finished.remove(file.as_str()) {
                f.data = finished.data;
                done.insert(f.name.clone(), (&job.original, finished.sounds));
            }
        }
        let bytes = archive.write(keys)?;
        progress(&format!("Checking {name}"), at(0.5));
        check(&bytes, &archive, &done, keys).with_context(|| format!("the finished {name} failed its check"))?;
        report.archives.push((name.to_string(), bytes));
    }
    ensure!(finished.is_empty(), "a changed sound file is not in the game's archives");
    progress("Done", 1.0);
    Ok(report)
}

/// Works out what a pack would come out as, without writing anything. With the
/// same `sources` every time it is fast enough to run after each edit.
pub fn measure(spec: &PackSpec, originals: &Path, map: &GunMap, keys: &Keys, sources: &Sources) -> Result<Measured> {
    let (jobs, plan) = prepare(spec, originals, map, keys, sources)?;
    Ok(Measured { files: uses(&jobs), notes: notes(spec, map, &jobs, plan)? })
}

fn uses(jobs: &[Job]) -> Vec<FileUse> {
    let one = |j: &Job| FileUse {
        file: j.name.clone(),
        used: j.fit.size,
        limit: limit(&j.name, &j.original),
        squeezed: j.fit.squeezed(),
    };
    jobs.iter().map(one).collect()
}

/// Some sounds have loop points or markers inside them. A new sound has none,
/// so it cannot take their place.
pub(crate) fn silenced_instead(stream: &Stream, action: Option<&Action>) -> bool {
    matches!(action, Some(Action::Play(_))) && !stream.can_replace().unwrap_or(false)
}

/// The game loads these into fixed spaces. In testing, a file 95 KB over its
/// original size made every gun using it silent. The small gun files take turns
/// in one space, so each can be as large as the largest of them.
pub(crate) fn limit(file: &str, original: &OriginalFile) -> usize {
    if file.starts_with("weapons_player/") {
        GUN_FILE_LIMIT.max(original.size)
    } else {
        original.size
    }
}

/// Decides everything about a pack, without making a sound.
pub(crate) fn prepare(
    spec: &PackSpec,
    originals: &Path,
    map: &GunMap,
    keys: &Keys,
    sources: &Sources,
) -> Result<(Vec<Job>, Plan)> {
    let originals = sources.originals(originals, keys)?;
    let mut plan = plan(spec, map, &originals, keys, sources)?;
    let mut by_file: BTreeMap<String, FileActions> = BTreeMap::new();
    for (sound, action) in std::mem::take(&mut plan.actions) {
        by_file.entry(sound.file).or_default().insert(sound.id, action);
    }
    let names: Vec<_> = by_file.keys().map(String::as_str).collect();
    let files = originals.files_at_once(&names, keys)?;
    let mut jobs = Vec::with_capacity(files.len());
    for (original, (name, actions)) in files.into_iter().zip(by_file) {
        // Only trust the list of used sounds if it covers this file.
        let used: HashSet<u32> = map.used.iter().filter(|s| s.file == name).map(|s| s.id).collect();
        let unused = original.sounds().into_iter().filter(|id| !used.is_empty() && !used.contains(id));
        let fit = fit(&original, &actions, &unused.collect::<Vec<_>>(), limit(&name, &original))
            .with_context(|| format!("in {name}"))?;
        jobs.push(Job { name, original, actions, fit });
    }
    Ok((jobs, plan))
}

/// Reopens a finished archive and compares every sound with what was intended.
/// `done` has the changed files: what they were, and each sound that should be
/// different, where nothing means silence.
fn check(
    bytes: &[u8],
    wanted: &Archive,
    done: &HashMap<String, (&Arc<OriginalFile>, Sounds)>,
    keys: &Keys,
) -> Result<()> {
    let built = Archive::parse(bytes, &wanted.name, keys)?;
    ensure!(built.files.len() == wanted.files.len(), "wrong number of files");
    let pairs: Vec<_> = built.files.iter().zip(&wanted.files).collect();
    try_parallel(&pairs, |(new, wanted)| {
        ensure!(new.name == wanted.name, "files are in the wrong order");
        let Some((original, sounds)) = done.get(&wanted.name) else {
            ensure!(new.data == wanted.data, "{} changed but should not have", wanted.name);
            return Ok(());
        };
        let after = Awc::parse(&new.data, &keys.awc)?;
        ensure!(original.awc.streams.len() == after.streams.len(), "{}: wrong number of sounds", wanted.name);
        for (before, after) in original.awc.streams.iter().zip(&after.streams) {
            ensure!(before.id == after.id, "{}: sounds are in the wrong order", wanted.name);
            check_sound(before, after, sounds).with_context(|| format!("in {}", wanted.name))?;
        }
        Ok(())
    })?;
    Ok(())
}

fn check_sound(before: &Stream, after: &Stream, sounds: &Sounds) -> Result<()> {
    let Some(sound) = sounds.get(&after.id) else {
        let same = before.chunks.len() == after.chunks.len()
            && before.chunks.iter().zip(&after.chunks).all(|(p, q)| p.kind == q.kind && p.data == q.data);
        ensure!(same, "an unrelated sound changed");
        return Ok(());
    };
    after.check()?;
    let (x, y) = (before.format()?, after.format()?);
    ensure!(x.headroom == y.headroom && x.loop_point == y.loop_point, "sound settings changed");
    let right = match sound {
        Some(sound) => after.sound()? == **sound,
        None => y.samples <= x.samples && x.rate == y.rate && after.sound()?.samples.iter().all(|s| *s == 0),
    };
    ensure!(right, "a changed sound is wrong");
    Ok(())
}
