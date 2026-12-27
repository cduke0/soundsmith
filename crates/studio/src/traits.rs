//! What each sound is like. Working it out means decoding the whole sound, so
//! the answers are kept on the disk until the sound changes.

use crate::files::{self, read_json, stamp_of};
use crate::recent::lock;
use crate::Studio;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use sound_engine::Traits;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Loudness of complete silence, which has no number of its own.
const SILENCE_DB: f32 = -100.0;

#[derive(Clone, Serialize, Deserialize)]
struct Known {
    /// Changes when the sound does.
    stamp: String,
    /// `None` for a file that cannot be read.
    traits: Option<Traits>,
}

pub struct Cache {
    path: PathBuf,
    /// Read from the disk when first needed.
    known: Mutex<Option<HashMap<String, Known>>>,
}

impl Cache {
    pub fn new(path: PathBuf) -> Self {
        Cache { path, known: Mutex::new(None) }
    }

    fn with<T>(&self, f: impl FnOnce(&mut HashMap<String, Known>) -> T) -> T {
        let mut known = lock(&self.known);
        // A damaged cache is simply made again.
        f(known.get_or_insert_with(|| read_json(&self.path).ok().flatten().unwrap_or_default()))
    }

    fn get(&self, id: &str, stamp: &str) -> Option<Option<Traits>> {
        self.with(|all| all.get(id).filter(|k| k.stamp == stamp).map(|k| k.traits.clone()))
    }

    fn put(&self, new: Vec<(String, Known)>) {
        let all = self.with(|all| {
            all.extend(new);
            all.clone()
        });
        files::write_cache(&self.path, &all);
    }
}

#[derive(Deserialize)]
pub struct Analyse {
    sounds: Vec<String>,
}

impl Studio {
    /// `stamp` saves looking at the file again when it is known already.
    pub(crate) fn known_traits(&self, id: &str, stamp: Option<&str>) -> Option<Traits> {
        let stamp = stamp.map(String::from).or_else(|| self.sound_stamp(id))?;
        self.traits.get(id, &stamp).flatten()
    }

    fn sound_stamp(&self, id: &str) -> Option<String> {
        if let Some(path) = self.path_of(id) {
            return stamp_of(&path);
        }
        match id.split_once(':')?.0 {
            // Better sound models can come with a new version.
            "builtin" | "popular" | "forge" => Some(self.program.clone()),
            "game" => Some("game".into()),
            _ => None,
        }
    }

    pub(crate) fn analyse(&self, a: Analyse) -> Result<BTreeMap<String, Option<Traits>>> {
        let mut out = BTreeMap::new();
        let mut todo = Vec::new();
        for id in a.sounds {
            let stamp = self.sound_stamp(&id);
            match stamp.as_ref().and_then(|s| self.traits.get(&id, s)) {
                Some(traits) => _ = out.insert(id, traits),
                None => todo.push((id, stamp)),
            }
        }
        let next = AtomicUsize::new(0);
        let done = Mutex::new(Vec::new());
        // One core is left for the screens and for playing sounds.
        let workers = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1)).clamp(1, 8);
        std::thread::scope(|scope| {
            for _ in 0..workers.min(todo.len()) {
                scope.spawn(|| {
                    while let Some((id, stamp)) = todo.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let traits = self.look_at(id);
                        lock(&done).push((id.clone(), stamp.clone(), traits));
                    }
                });
            }
        });
        let mut new = Vec::new();
        for (id, stamp, traits) in done.into_inner().unwrap_or_else(|e| e.into_inner()) {
            // A game sound may work later, once there is a good copy of the game's files.
            let worth_keeping = traits.is_some() || self.path_of(&id).is_some();
            if let Some(stamp) = stamp.filter(|_| worth_keeping && !id.starts_with("forge:")) {
                new.push((id.clone(), Known { stamp, traits: traits.clone() }));
            }
            out.insert(id, traits);
        }
        if !new.is_empty() {
            self.traits.put(new);
        }
        Ok(out)
    }

    fn look_at(&self, id: &str) -> Option<Traits> {
        // Files are not kept in memory for this: a library can be very large.
        let mut traits = match self.path_of(id) {
            Some(path) => match sound_engine::load_short(&path).ok()? {
                Some(clip) => clip.traits(),
                None => {
                    // One at a time, or a few long recordings would fill the memory.
                    let _alone = lock(&self.long_file);
                    sound_engine::load(&path).ok()?.traits()
                }
            },
            None => self.clip(id).ok()?.traits(),
        };
        if !traits.loudness_db.is_finite() {
            traits.loudness_db = SILENCE_DB;
        }
        Some(traits)
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::{call, wav, Temp};
    use serde_json::{json, Value};

    #[test]
    fn traits_are_remembered_until_the_file_changes() {
        let t = Temp::new();
        t.write("presets/guns/A.wav", &wav(0.5));
        t.write("presets/guns/Bad.wav", b"rubbish");
        let ids = json!({ "sounds": ["my:guns/A.wav", "my:guns/Bad.wav", "my:guns/None.wav"] });
        let got = call(&t.studio(), "analyse", ids.clone());
        let seconds = |v: &Value| v["my:guns/A.wav"]["seconds"].as_f64().unwrap();
        assert!((seconds(&got) - 0.5).abs() < 0.01);
        assert_eq!((&got["my:guns/Bad.wav"], &got["my:guns/None.wav"]), (&Value::Null, &Value::Null));

        let s = t.studio();
        assert!(s.known_traits("my:guns/A.wav", None).is_some());
        let listed = call(&s, "library", json!({}));
        let item = listed.as_array().unwrap().iter().find(|i| i["id"] == "my:guns/A.wav").unwrap();
        assert!(item["traits"]["seconds"].is_number());

        t.write("presets/guns/A.wav", &wav(0.25));
        assert!(s.known_traits("my:guns/A.wav", None).is_none());
        assert!((seconds(&call(&s, "analyse", ids)) - 0.25).abs() < 0.01);
    }
}
