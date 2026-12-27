//! Playing the game's events, with a pack in or without one.

use crate::files::{self, read_json, write_cache};
use crate::packs::Spec;
use crate::recent::{lock, Recent};
use crate::sounds::Outline;
use crate::Studio;
use anyhow::{Context, Result};
use gun_map::{Editable, GunMap};
use pack_builder::source::GameSounds;
use pack_builder::{Audition, Place};
use serde::Deserialize;
use sound_engine::{Clip, Stereo};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Working out a pack takes a moment, so the last ones and the unchanged game
/// are kept. There are two, because the screens also try out single changes.
pub struct Stage {
    game: Mutex<Option<Arc<Audition>>>,
    pack: Recent<u64, Arc<Audition>>,
    /// Held while a pack is worked out, so ten clicks do not do it ten times.
    working: Mutex<()>,
    waves: Mutex<Waves>,
}

/// Outlines of the game's own sounds, and the file they are kept in.
#[derive(Default)]
struct Waves {
    file: PathBuf,
    all: HashMap<String, Outline>,
}

impl Stage {
    pub fn new() -> Self {
        Stage { game: Mutex::new(None), pack: Recent::new(2), working: Mutex::new(()), waves: Mutex::default() }
    }

    pub fn clear(&self) {
        *lock(&self.game) = None;
        self.pack.clear();
    }
}

#[derive(Deserialize)]
pub struct Original {
    target: String,
    #[serde(default)]
    take: usize,
}

#[derive(Deserialize)]
pub struct OriginalOutline {
    target: String,
    slices: usize,
}

/// A shot, or a part of held-down fire. The Range puts those together.
#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// A whole shot with its echo.
    #[default]
    Shot,
    First,
    Later,
    /// What the game adds when the trigger is let go.
    End,
}

#[derive(Deserialize)]
pub struct Shot {
    #[serde(default)]
    spec: Option<Spec>,
    gun: String,
    place: Place,
    #[serde(default)]
    take: usize,
    #[serde(default)]
    part: Part,
    /// For the end: how many starts came before it.
    #[serde(default)]
    starts: usize,
}

#[derive(Deserialize)]
pub struct Event {
    #[serde(default)]
    spec: Option<Spec>,
    slot: String,
    #[serde(default)]
    take: usize,
}

/// `class:pistols` is played by the first gun of the class that has a shot of its own.
fn gun_of(target: &str, map: &GunMap) -> Option<String> {
    let gun = match target.strip_prefix("class:") {
        Some(class) => map.guns.iter().find(|g| g.class.key() == class && g.editable() == Editable::Yes),
        None => map.gun(target),
    };
    gun.map(|g| g.id.clone())
}

/// Too short to notice, but still a sound that every player can load.
fn silence() -> Stereo {
    let rate = 48_000;
    let nothing = vec![0.0; rate as usize / 100];
    Stereo { rate, left: nothing.clone(), right: nothing }
}

impl Studio {
    /// Makes `game:` ids work. Waits for the keys.
    pub(crate) fn unlock_game_sounds(&self) -> Result<()> {
        let game = self.game()?;
        let (originals, keys) = (self.originals(&game)?, game.keys()?);
        let mut unlocked = lock(&self.unlocked);
        // Setting them again would forget the files that are open.
        if !unlocked.as_ref().is_some_and(|(folder, old)| *folder == originals && Arc::ptr_eq(old, &keys)) {
            self.sources.set_game(GameSounds { originals: originals.clone(), keys: keys.clone() });
            *unlocked = Some((originals, keys));
        }
        Ok(())
    }

    fn audition(&self, spec: Option<&Spec>) -> Result<Arc<Audition>> {
        let make = |spec: Option<&Spec>| -> Result<Arc<Audition>> {
            self.unlock_game_sounds()?;
            let game = self.game()?;
            let spec = spec.map(Spec::parse).transpose()?;
            let originals = self.originals(&game)?;
            Ok(Arc::new(Audition::new(spec.as_ref(), &originals, game.map.clone(), game.keys()?, &self.sources)?))
        };
        let Some(spec) = spec.filter(|s| !s.changes.is_empty()) else {
            let mut kept = lock(&self.stage.game);
            if let Some(a) = &*kept {
                return Ok(a.clone());
            }
            return Ok(kept.insert(make(None)?).clone());
        };
        let stamps = self.stamps_of(spec.sounds().iter().map(String::as_str));
        let key = files::hash(format!("{:x} {stamps}", spec.hash()).as_bytes());
        let known = || self.stage.pack.get(&key);
        if let Some(a) = known() {
            return Ok(a);
        }
        let _working = lock(&self.stage.working);
        if let Some(a) = known() {
            return Ok(a);
        }
        let made = make(Some(spec))?;
        self.stage.pack.put(key, made.clone());
        Ok(made)
    }

    fn play_original(&self, target: &str, take: usize) -> Result<Stereo> {
        let game = self.game()?;
        let audition = self.audition(None)?;
        match gun_of(target, &game.map) {
            Some(gun) => audition.shot(&gun, Place::Close, take),
            None => audition.event(target, take),
        }
        .with_context(|| format!("could not play {target}"))
    }

    pub(crate) fn original(&self, a: Original) -> Result<Vec<u8>> {
        Ok(self.play_original(&a.target, a.take)?.to_wav())
    }

    /// The first screen shows dozens of these, so they are kept on the disk.
    /// That way it does not have to wait for the game's keys.
    pub(crate) fn original_outline(&self, a: OriginalOutline) -> Result<Outline> {
        let file = self.places.cache(&format!("waves-{}-{}.json", env!("CARGO_PKG_VERSION"), self.game()?.version));
        let key = format!("{} {}", a.target, a.slices);
        let known = |waves: &mut Waves| {
            if waves.file != file {
                *waves = Waves { all: read_json(&file).ok().flatten().unwrap_or_default(), file: file.clone() };
            }
            waves.all.get(&key).cloned()
        };
        if let Some(outline) = known(&mut lock(&self.stage.waves)) {
            return Ok(outline);
        }
        let outline = self.draw_original(a)?;
        let mut waves = lock(&self.stage.waves);
        if waves.file == file {
            waves.all.insert(key, outline.clone());
            write_cache(&file, &waves.all);
        }
        Ok(outline)
    }

    fn draw_original(&self, a: OriginalOutline) -> Result<Outline> {
        let both = self.play_original(&a.target, 0)?;
        // The louder ear at each point, so a one-sided sound is not shown at half its size.
        let samples = both.left.iter().zip(&both.right).map(|(l, r)| if l.abs() > r.abs() { *l } else { *r });
        Ok(Outline::new(&Clip { rate: both.rate, samples: samples.collect() }, a.slices, None, None))
    }

    pub(crate) fn shot(&self, a: Shot) -> Result<Vec<u8>> {
        let audition = self.audition(a.spec.as_ref())?;
        let sound = match a.part {
            Part::Shot => audition.shot(&a.gun, a.place, a.take)?,
            Part::First => audition.start(&a.gun, a.place, a.take, false)?.unwrap_or_else(silence),
            Part::Later => audition.start(&a.gun, a.place, a.take, true)?.unwrap_or_else(silence),
            Part::End => audition.let_go(&a.gun, a.place, a.take, a.starts)?.unwrap_or_else(silence),
        };
        Ok(sound.to_wav())
    }

    pub(crate) fn event(&self, a: Event) -> Result<Vec<u8>> {
        Ok(self.audition(a.spec.as_ref())?.event(&a.slot, a.take)?.to_wav())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{bytes, call, fails, Temp};
    use serde_json::json;

    /// Needs a copy of the game, like the test in `tests/end_to_end.rs`.
    #[test]
    fn the_parts_of_a_burst_are_different() {
        let Some(game) = std::env::var_os("SOUNDSMITH_TEST_GAME").map(PathBuf::from) else { return };
        let temp = Temp::new();
        let s = Studio::new(temp.root.clone(), Some(game.clone()));
        call(&s, "set_game", json!({ "folder": game }));
        let shot = |gun: &str, part: &str| {
            bytes(
                &s,
                "shot",
                json!({ "spec": null, "gun": gun, "place": "close", "take": 0, "part": part, "starts": 3 }),
            )
        };
        let heard = |wav: &[u8]| wav[44..].iter().any(|b| *b != 0);
        let plain = bytes(&s, "shot", json!({ "spec": null, "gun": "WEAPON_COMBATMG", "place": "close", "take": 0 }));
        let (first, later, end) =
            (shot("WEAPON_COMBATMG", "first"), shot("WEAPON_COMBATMG", "later"), shot("WEAPON_COMBATMG", "end"));
        assert!(heard(&plain) && heard(&first) && first != plain);
        assert!(heard(&later) && heard(&end) && first != later && later != end);
        // The Combat Pistol has nothing for that, but it is still a WAV.
        for part in ["first", "later", "end"] {
            let nothing = shot("WEAPON_COMBATPISTOL", part);
            assert!(nothing.starts_with(b"RIFF") && nothing.len() > 44 && !heard(&nothing), "{part}");
        }
        fails(
            &s,
            "shot",
            json!({ "spec": null, "gun": "WEAPON_COMBATMG", "place": "close", "take": 0, "part": "middle" }),
        );
    }
}
