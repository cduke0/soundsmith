//! Sounds out of well-known packs. The packs have other names in the app, and
//! the README says what each one really is.
//!
//! `sounds/list.json` says which pack every file is from, what it is for, and
//! what goes on which gun. The files are lossless copies of what is in the
//! packs. None of them is a sound of the game.

use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::Value;
use sound_engine::{Clip, Kind};
use std::collections::HashMap;
use std::sync::OnceLock;

static FILES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/files.rs"));
static LIST: &str = include_str!("../sounds/list.json");

#[derive(Debug, Deserialize)]
pub struct Pack {
    pub name: String,
    pub about: String,
    pub sounds: Vec<Sound>,
    /// What the pack does, as changes in a pack file.
    pub changes: Vec<Value>,
}

#[derive(Debug, Deserialize)]
pub struct Sound {
    pub kind: Kind,
    /// What sort of gun or part it is for, such as `shotguns` or `magazines`.
    #[serde(default)]
    pub group: Option<String>,
    pub name: String,
    /// Files, starting with the folder of the pack. A set has several.
    pub takes: Vec<String>,
}

impl Sound {
    /// `popular:guns/Name`, or `popular:footsteps/Name/2` for each take of a set.
    pub fn ids(&self) -> Vec<String> {
        let id = self.id();
        match self.takes.len() {
            0 | 1 => vec![id],
            n => (1..=n).map(|i| format!("{id}/{i}")).collect(),
        }
    }

    pub fn id(&self) -> String {
        format!("popular:{}/{}", self.kind.key(), self.name)
    }
}

pub fn packs() -> &'static [Pack] {
    static ALL: OnceLock<Vec<Pack>> = OnceLock::new();
    // The tests read it too, so a mistake in it never leaves this folder.
    ALL.get_or_init(|| serde_json::from_str(LIST).expect("list.json is not right"))
}

/// The sound behind an id, without its `popular:`.
pub fn load(id: &str) -> Result<Clip> {
    static FOUND: OnceLock<HashMap<String, &'static str>> = OnceLock::new();
    let all = FOUND.get_or_init(|| {
        let sounds = packs().iter().flat_map(|p| &p.sounds);
        sounds
            .flat_map(|s| s.ids().into_iter().zip(&s.takes))
            .map(|(id, file)| (id["popular:".len()..].to_lowercase(), file.as_str()))
            .collect()
    });
    let known = id.to_lowercase();
    // The name of a set alone means its first take.
    let file = all.get(&known).or_else(|| all.get(&format!("{known}/1")));
    let file = file.with_context(|| format!("there is no popular sound called \"{id}\""))?;
    let bytes = FILES.iter().find(|f| f.0 == *file).with_context(|| format!("{file} is not in the app"))?.1;
    sound_engine::load_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_sound_can_be_played() {
        let (mut ids, mut used) = (HashSet::new(), HashSet::new());
        for s in packs().iter().flat_map(|p| &p.sounds) {
            assert!(!s.takes.is_empty(), "{} has no sound", s.name);
            for (id, file) in s.ids().iter().zip(&s.takes) {
                assert!(ids.insert(id.to_lowercase()), "{id} is there twice");
                used.insert(file.as_str());
                let clip = load(&id["popular:".len()..]).unwrap_or_else(|e| panic!("{id}: {e:#}"));
                let seconds = clip.samples.len() as f32 / clip.rate as f32;
                assert!((0.01..8.0).contains(&seconds), "{id} is {seconds} s long");
                assert!(clip.samples.iter().any(|s| s.abs() > 0.02), "{id} is silent");
            }
        }
        let extra: Vec<_> = FILES.iter().map(|f| f.0).filter(|f| !used.contains(f)).collect();
        assert!(extra.is_empty(), "nothing uses {extra:?}");
        assert!(load("guns/Nothing").unwrap_err().to_string().contains("no popular sound"));
    }

    #[test]
    fn packs_only_use_sounds_that_exist() {
        // Some packs share sounds, and those are listed under the oldest.
        let all: HashSet<String> = packs().iter().flat_map(|p| &p.sounds).flat_map(Sound::ids).collect();
        for p in packs() {
            for id in p.changes.iter().filter_map(|c| c["sounds"].as_array()).flatten() {
                assert!(all.contains(id.as_str().unwrap()), "{} wants {id}", p.name);
            }
        }
    }
}
