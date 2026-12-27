//! Opens someone's finished pack and works out what it changes.
//!
//! Every sound of the pack is compared with the original first. Then the
//! differences are explained with as few changes as possible, starting with
//! guns and ending with single sounds. After each step the changes are planned
//! as if they were a pack, which shows what is still different.

mod alike;
mod compare;
mod find;
mod guns;
mod slots;

use crate::spec::Change;
use crate::vanilla::is_vanilla;
use crate::{Originals, PAIN};
use anyhow::{Context, Result};
use compare::Work;
use find::find;
use gta_archive::{Archive, Keys, Volume};
use gta_audio::Sound;
use gun_map::GunMap;
use sound_engine::Kind;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum Changed {
    /// Numbers of sounds in [`Opened::sounds`].
    Sounds(Vec<usize>),
    Mute,
    /// The game's own sounds, louder or quieter by this many dB.
    Gain(f32),
}

pub struct Group {
    /// A gun id or a slot. Guns that share their shot are one group, under the
    /// first of them. Two groups can have one target, when a pack changes some
    /// sounds of a file and silences others.
    pub target: String,
    pub label: String,
    pub kind: Kind,
    pub change: Changed,
}

pub struct Opened {
    /// From the zip's or folder's name.
    pub name: String,
    pub groups: Vec<Group>,
    /// Files that could not be read, and what else is wrong, in plain words.
    pub problems: Vec<String>,
    /// Labels and sounds, such as `Combat Pistol 1`.
    pub sounds: Vec<(String, Arc<Sound>)>,
    /// The finished game files, ready to install as they are: name and
    /// contents. Empty when they are not complete and readable.
    pub archives: Vec<(String, Vec<u8>)>,
    /// Those of them that stay out of the game: nothing in them is changed, or
    /// they are the game's own of another version, which is in `problems` then.
    pub left_out: Vec<String>,
    /// It has screams, but there are no original ones to compare them with.
    pub unknown_screams: bool,
    made: Vec<Made>,
}

/// A change that rebuilds part of the pack. Its sounds are numbers.
struct Made {
    target: String,
    change: Change,
}

/// `path` is a zip, a folder, or one `.rpf`. `originals` must hold unmodified
/// game files.
pub fn open(path: &Path, originals: &Path, map: &GunMap, keys: &Keys) -> Result<Opened> {
    let found = find(path)?;
    let originals = Originals::open(originals, keys)?;
    let mut problems = found.problems;
    let mut complete = problems.is_empty() && found.sure;
    if !found.left_out.is_empty() {
        problems.push(format!("Some game files are in it more than once. Left out: {}.", found.left_out.join(", ")));
    }
    let unknown_screams = !originals.has(PAIN) && found.archives.iter().any(|a| a.0 == PAIN);
    if unknown_screams {
        problems.push(format!(
            "There is no copy of the game's own {PAIN} yet, so the screams of this pack cannot be checked, and it \
             cannot go in as it is."
        ));
        complete = false;
    }
    let mut volumes = Vec::new();
    for (name, mut data) in found.archives {
        // Some tools save archives without the game's encryption, and the game
        // does not open those.
        let mut sealed = Archive::is_encrypted(&data);
        if let (false, Ok(new)) = (sealed, Archive::parse(&data, name, keys).and_then(|a| a.write(keys))) {
            (data, sealed) = (new, true);
        }
        match Volume::from_bytes(data, name, keys) {
            Ok(volume) => {
                if !sealed {
                    problems.push(format!(
                        "{name} is not encrypted, so the game would not open it as it is. Make it editable instead."
                    ));
                    complete = false;
                }
                volumes.push((name, volume));
            }
            Err(e) => {
                problems.push(format!("{name} cannot be read: {e:#}."));
                complete = false;
            }
        }
    }
    let mut work = Work::new(map, keys, originals);
    complete &= work.compare(&volumes, &mut problems)?;
    let changed: Vec<bool> = volumes.iter().map(|(name, _)| work.changes(name)).collect();
    work.explain(&mut problems)?;
    let (groups, sounds, made) = work.finish();
    if groups.is_empty() && problems.is_empty() {
        problems.push("Every sound in it is the game's own.".into());
    }
    let (mut archives, mut left_out) = (vec![], vec![]);
    for ((name, volume), changed) in volumes.into_iter().zip(changed).filter(|_| complete) {
        let Some(data) = volume.into_bytes() else { continue };
        let own = changed && is_vanilla(name, &data);
        if own {
            problems.push(format!(
                "{name} in it looks like the game's own file, from another version of the game, so that file does \
                 not go in as it is. If you do want its sounds, make the pack editable."
            ));
        }
        if own || !changed {
            left_out.push(name.to_string());
        }
        archives.push((name.to_string(), data));
    }
    Ok(Opened { name: pack_name(path), groups, problems, sounds, archives, left_out, unknown_screams, made })
}

fn pack_name(path: &Path) -> String {
    let named = if path.is_dir() {
        path.file_name()
    } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("rpf")) {
        path.parent().and_then(Path::file_name)
    } else {
        path.file_stem()
    };
    named.map_or_else(|| "Opened pack".into(), |n| n.to_string_lossy().into_owned())
}

impl Opened {
    /// The files to put in the game for the pack as it is.
    pub fn to_install(&self) -> impl Iterator<Item = &(String, Vec<u8>)> {
        self.archives.iter().filter(|a| !self.left_out.contains(&a.0))
    }

    /// The changes that make the same pack, for some targets or all of them.
    /// `save` stores a sound and gives back its id.
    pub fn changes(
        &self,
        targets: Option<&[String]>,
        save: &mut dyn FnMut(Kind, &str, &Sound) -> Result<String>,
    ) -> Result<Vec<Change>> {
        let mut saved: HashMap<usize, String> = HashMap::new();
        let mut changes = Vec::new();
        for made in self.made.iter().filter(|m| targets.is_none_or(|t| t.contains(&m.target))) {
            let kind = self.groups.iter().find(|g| g.target == made.target).map_or(Kind::Other, |g| g.kind);
            let mut change = made.change.clone();
            for id in change.sounds.iter_mut().flat_map(|s| s.ids_mut()) {
                let n: usize = id.parse()?;
                if let Some(old) = saved.get(&n) {
                    id.clone_from(old);
                    continue;
                }
                let (label, sound) = self.sounds.get(n).context("a sound of the pack is missing")?;
                *id = save(kind, label, sound)?;
                saved.insert(n, id.clone());
            }
            changes.push(change);
        }
        Ok(changes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_is_named_after_its_file_or_folder() {
        assert_eq!(pack_name(Path::new("C:/x/My pack v1.2.zip")), "My pack v1.2");
        assert_eq!(pack_name(Path::new("C:/x/My pack/RESIDENT.rpf")), "My pack");
    }
}
