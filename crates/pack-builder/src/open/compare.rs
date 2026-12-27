//! Finds what a pack did to each of the game's sounds, and checks how much of
//! it the changes found so far explain.

use super::alike::{louder_by, loudest, Gain, SILENT};
use super::{Group, Made};
use crate::build::limit;
use crate::fit::{louder, make, Outcome};
use crate::notes::sounds_in;
use crate::plan::{key, plan_with, Action, Loaded};
use crate::source::lock;
use crate::spec::{Change, Source};
use crate::{parallel, Originals, PackSpec};
use anyhow::{ensure, Context, Result};
use gta_archive::{Keys, Volume};
use gta_audio::{Awc, Sound, Stream};
use gun_map::{GunMap, SoundRef};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

/// The most a pack's sound files may take together. All the originals are 160 MB.
const MOST_BYTES: usize = 320 << 20;
/// Changes in volume this small, in dB, are not worth keeping.
const NO_GAIN: f32 = 0.25;
/// The same for sounds stored at a lower rate, which loses some sound too.
const NO_GAIN_SMALLER: f32 = 1.0;
/// Volumes this close count as the same one.
pub(super) const CLOSE: f32 = 0.5;

/// What a pack did to one of the game's sounds.
#[derive(Clone, Copy, Debug)]
pub(super) enum State {
    /// Another sound, by its number.
    New(usize),
    /// The number is the peak of the original.
    Silent(f32),
    Gain(Gain),
    /// Nobody can hear whether it changed.
    Any,
}

/// The same before new sounds have numbers.
enum Heard {
    Same,
    New(Sound),
    Is(State),
    Unreadable,
}

pub(super) struct Work<'a> {
    pub(super) map: &'a GunMap,
    pub(super) keys: &'a Keys,
    pub(super) originals: Originals,
    /// The changed sound files of the pack.
    pub(super) files: HashMap<String, Awc>,
    /// Only the sounds that are different.
    pub(super) states: BTreeMap<SoundRef, State>,
    pub(super) sounds: Vec<Arc<Sound>>,
    pub(super) labels: HashMap<usize, String>,
    /// The sounds under the names the changes use.
    pub(super) loaded: Loaded,
    pub(super) made: Vec<Made>,
    pub(super) groups: Vec<Group>,
    /// Sounds that go silent around a new one, the target that does it, and
    /// its new sounds.
    pub(super) around: HashMap<SoundRef, (String, Vec<usize>)>,
    /// Whether a sound is the original with this many hundredths of a dB.
    pub(super) checked: Mutex<HashMap<(SoundRef, i32), bool>>,
}

pub(super) fn source(n: usize) -> Source {
    Source::File(n.to_string())
}

/// Compares a sound with the original of it.
fn listen(old: &Stream, new: &Stream) -> Result<Heard> {
    let (old_format, new_format) = (old.format()?, new.format()?);
    // How much the game turns each up or down counts too.
    let level = new_format.level_db() - old_format.level_db();
    let level = if level.abs() < NO_GAIN { 0.0 } else { level };
    if new_format.rate < 1000 || new.samples().is_err() {
        return Ok(Heard::Unreadable);
    }
    let before = old.sound()?;
    let was = loudest(&before);
    let new = new.sound()?;
    if was < SILENT && loudest(&new) < SILENT {
        return Ok(Heard::Is(State::Any));
    }
    if level == 0.0 && before == new {
        return Ok(Heard::Same);
    }
    if loudest(&new) * 10f32.powf(level / 20.0) < SILENT {
        return Ok(Heard::Is(State::Silent(was)));
    }
    let smaller = new.rate < before.rate;
    let least = if smaller { NO_GAIN_SMALLER } else { NO_GAIN };
    Ok(match louder_by(&before, &new) {
        Some(gain) if (gain.db + level).abs() < least && (gain.same || smaller || !gain.limited) => Heard::Same,
        Some(gain) => Heard::Is(State::Gain(Gain { db: gain.db + level, ..gain })),
        // The app keeps the game's own level, so put the difference in the sound.
        None if level != 0.0 => Heard::New(louder(&new, level.clamp(-60.0, 24.0))?),
        None => Heard::New(new),
    })
}

impl<'a> Work<'a> {
    pub(super) fn new(map: &'a GunMap, keys: &'a Keys, originals: Originals) -> Self {
        Work {
            map,
            keys,
            originals,
            files: HashMap::new(),
            states: BTreeMap::new(),
            sounds: vec![],
            labels: HashMap::new(),
            loaded: Loaded::new(),
            made: vec![],
            groups: vec![],
            around: HashMap::new(),
            checked: Mutex::default(),
        }
    }

    /// Finds every difference. Says whether the pack has everything it should.
    pub(super) fn compare(&mut self, volumes: &[(&str, Volume)], problems: &mut Vec<String>) -> Result<bool> {
        let mut files = Vec::new();
        let mut missing = Vec::new();
        for (name, volume) in volumes {
            for file in self.originals.files(name) {
                let own = format!("{}.awc", file.rsplit('/').next().unwrap_or_default());
                // Some packs keep their files in a folder inside the archive.
                match volume.files.iter().find(|f| f.name() == own) {
                    Some(entry) => files.push((file, volume, entry)),
                    None => missing.push(file),
                }
            }
        }
        let mut whole = missing.is_empty();
        if !missing.is_empty() {
            let text = format!(
                "These sound files are missing, so it may be for another version of the game: {}.",
                missing.join(", ")
            );
            problems.push(text);
        }
        // They are all unpacked at once, and a few bytes can claim to be gigabytes.
        let total = files.iter().map(|(.., entry)| entry.size()).sum::<usize>();
        ensure!(total <= MOST_BYTES, "its sound files are far too large for the game");
        let opened = parallel(&files, |(_, volume, entry)| {
            let data = volume.read(entry, self.keys)?;
            anyhow::Ok((Awc::parse(&data, &self.keys.awc)?, data.len()))
        });
        let mut sizes: HashMap<String, usize> = HashMap::new();
        for ((file, ..), awc) in files.iter().zip(opened) {
            match awc {
                Ok((awc, size)) => {
                    self.files.insert(file.clone(), awc);
                    sizes.insert(file.clone(), size);
                }
                Err(e) => {
                    problems.push(format!("{file} cannot be read: {e:#}."));
                    whole = false;
                }
            }
        }

        let names: Vec<&str> = self.files.keys().map(String::as_str).collect();
        let originals = self.originals.files_at_once(&names, self.keys)?;
        let sized = names.iter().zip(&originals);
        let mut large: Vec<&str> = sized.filter(|(f, o)| sizes[**f] > limit(f, o)).map(|(f, _)| *f).collect();
        large.sort_unstable();
        if !large.is_empty() {
            problems.push(format!(
                "Some of its files are larger than the game has room for, so these may be silent in the game: {}. \
                 Make it editable instead, and the app makes them fit.",
                sounds_in(&large, self.map)
            ));
        }
        let mut pairs = Vec::new();
        let mut lost = 0;
        for (file, original) in names.iter().zip(&originals) {
            let covered = self.map.used.iter().any(|s| s.file == *file);
            for old in original.awc.streams.iter().filter(|s| s.format().is_ok()) {
                let sound = SoundRef { file: file.to_string(), id: old.id };
                match self.files[*file].stream(old.id) {
                    Some(new) if !covered || self.map.used.contains(&sound) => pairs.push((sound, old, new)),
                    // Nobody hears these.
                    Some(_) => _ = self.states.insert(sound, State::Any),
                    None => lost += 1,
                }
            }
        }
        let heard = parallel(&pairs, |(_, old, new)| listen(old, new).unwrap_or(Heard::Unreadable));
        let heard: Vec<_> = pairs.into_iter().map(|p| p.0).zip(heard).collect();
        let mut numbers: HashMap<Arc<Sound>, usize> = HashMap::new();
        let mut unreadable = 0;
        for (sound, heard) in heard {
            let state = match heard {
                Heard::Same => continue,
                Heard::Is(state) => state,
                Heard::Unreadable => {
                    unreadable += 1;
                    State::Any
                }
                Heard::New(new) => State::New(match numbers.get(&new) {
                    Some(n) => *n,
                    None => {
                        let n = self.number(new);
                        numbers.insert(self.sounds[n].clone(), n);
                        n
                    }
                }),
            };
            self.states.insert(sound, state);
        }
        for (count, what) in [(lost, "missing"), (unreadable, "stored in a way the app cannot read")] {
            if count > 0 {
                let text = if count == 1 { "1 sound is".into() } else { format!("{count} sounds are") };
                problems.push(format!("{text} {what}."));
                whole = false;
            }
        }
        Ok(whole)
    }

    /// Whether anything that can be heard in this archive is different.
    pub(super) fn changes(&self, archive: &str) -> bool {
        let stem = archive.split('.').next().unwrap_or_default().to_lowercase();
        let in_it = |s: &SoundRef| s.file.split('/').next() == Some(&stem);
        self.states.iter().any(|(sound, state)| !matches!(state, State::Any) && in_it(sound))
    }

    pub(super) fn number(&mut self, sound: Sound) -> usize {
        let (n, sound) = (self.sounds.len(), Arc::new(sound));
        self.loaded.insert(key(&source(n)), sound.clone());
        self.sounds.push(sound);
        n
    }

    /// What the changes found so far do to each sound.
    pub(super) fn planned(&self) -> Result<BTreeMap<SoundRef, Action>> {
        self.plan_of(self.made.iter().map(|m| m.change.clone()).collect())
    }

    pub(super) fn plan_of(&self, changes: Vec<Change>) -> Result<BTreeMap<SoundRef, Action>> {
        let spec = PackSpec { name: String::new(), changes, folder: Default::default() };
        Ok(plan_with(&spec, self.map, &self.originals, self.keys, &self.loaded)?.actions)
    }

    /// The sounds that would not come out as they are in the pack.
    pub(super) fn wrong(&self, planned: &BTreeMap<SoundRef, Action>) -> BTreeSet<SoundRef> {
        let all: BTreeSet<_> = planned.keys().chain(self.states.keys()).collect();
        all.into_iter().filter(|s| !self.agrees(s, planned.get(s))).cloned().collect()
    }

    pub(super) fn agrees(&self, sound: &SoundRef, action: Option<&Action>) -> bool {
        match (action, self.states.get(sound)) {
            (None, None) | (_, Some(State::Any)) => true,
            (Some(Action::Mute), Some(State::Silent(_))) => true,
            (Some(Action::Gain(db)), Some(_)) => self.is_louder(sound, *db),
            (Some(Action::Play(new)), Some(State::New(n))) => {
                let wanted = &self.sounds[*n];
                Arc::ptr_eq(new, wanted)
                    || louder_by(wanted, new).is_some_and(|g| g.db.abs() < CLOSE)
                    || !self.can_replace(sound)
            }
            (Some(Action::Play(_)), Some(State::Silent(_))) => !self.can_replace(sound),
            _ => false,
        }
    }

    /// The builder silences sounds that cannot be replaced.
    pub(super) fn can_replace(&self, sound: &SoundRef) -> bool {
        let file = self.originals.file(&sound.file, self.keys).ok();
        file.is_some_and(|f| f.stream(sound.id).is_some_and(|s| s.can_replace().unwrap_or(false)))
    }

    /// Whether a sound is the original, louder by this many dB.
    pub(super) fn is_louder(&self, sound: &SoundRef, db: f32) -> bool {
        match self.states.get(sound) {
            None => db.abs() < NO_GAIN,
            Some(State::Any) => true,
            // A limiter that had to work hard changes the sound.
            Some(State::New(_)) => db > 0.0 && self.try_gain(sound, db).unwrap_or(false),
            Some(State::Silent(was)) => was * 10f32.powf(db / 20.0) < SILENT * 1.2,
            Some(State::Gain(gain)) => {
                // The limiter may have hidden some of it. Try whether it did.
                (gain.db - db).abs() < CLOSE
                    || gain.limited && gain.db < db && self.try_gain(sound, db).unwrap_or(false)
            }
        }
    }

    fn try_gain(&self, sound: &SoundRef, db: f32) -> Result<bool> {
        let place = (sound.clone(), (db * 100.0) as i32);
        if let Some(known) = lock(&self.checked).get(&place) {
            return Ok(*known);
        }
        let original = self.originals.file(&sound.file, self.keys)?;
        let old = original.stream(sound.id).context("a sound is missing")?;
        let new = self.files.get(&sound.file).and_then(|f| f.stream(sound.id)).context("a sound is missing")?;
        // Most other sounds have another length, which saves the work.
        let (before, after) = (old.format()?, new.format()?);
        let fits = (before.rate != after.rate || before.samples == after.samples) && {
            let louder = make(old, &Outcome::Louder(db), None)?.context("a sound is missing")?;
            louder_by(&louder, &new.sound()?).is_some_and(|g| g.db.abs() < CLOSE)
        };
        lock(&self.checked).insert(place, fits);
        Ok(fits)
    }

    /// The change in volume some sounds have in common, if they have one.
    pub(super) fn gain_of<'s>(&self, sounds: impl Iterator<Item = &'s SoundRef>) -> Option<f32> {
        let gains: Vec<Gain> = sounds
            .filter_map(|s| match self.states.get(s) {
                Some(State::Gain(gain)) => Some(*gain),
                _ => None,
            })
            .collect();
        let free: Vec<f32> = gains.iter().filter(|g| !g.limited).map(|g| g.db).collect();
        let db = if free.is_empty() {
            gains.iter().map(|g| g.db).reduce(f32::max)?
        } else {
            free.iter().sum::<f32>() / free.len() as f32
        };
        // Most people choose whole numbers.
        let db = if (db - db.round()).abs() < 0.15 { db.round() } else { (db * 10.0).round() / 10.0 };
        Some(db.clamp(-60.0, 24.0))
    }
}
