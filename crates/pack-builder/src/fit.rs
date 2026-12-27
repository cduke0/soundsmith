//! Makes changed sounds fit in the space the game has for their file.
//!
//! Working out what has to happen only needs lengths, so [`fit`] is fast.
//! [`finish`] then does it and makes the file.

use crate::build::{silenced_instead, FileActions};
use crate::originals::OriginalFile;
use crate::plan::Action;
use crate::try_parallel;
use anyhow::{ensure, Context, Result};
use gta_audio::{Shape, Sound, Stream};
use sound_engine::{Clip, Edit};
use std::collections::HashMap;
use std::sync::Arc;

/// The rate untouched sounds are lowered to when room is needed. The game has
/// plenty of sounds at lower rates.
const ROOM_RATE: u32 = 32_000;
/// Samples at or below this are silence to [`Clip::shrink`].
const QUIET: u16 = 32;
/// Samples above this may need the limiter.
const LOUD: f32 = 32_000.0;
/// Nobody would notice a shorter sound.
const SHORTEST: f32 = 0.01;
/// The longest cut that is tried.
const LONGEST: f32 = 10.0;

/// How the sounds of a file are made to fit.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fit {
    /// The size of the finished file.
    pub size: usize,
    /// Sounds nothing in the game uses, silenced to make room.
    unused: Vec<u32>,
    /// Untouched sounds that go to [`ROOM_RATE`].
    room: Vec<u32>,
    /// Highest rate and length of the new sounds. Nothing leaves them as they are.
    pub most: Option<(u32, f32)>,
    /// Bytes to stay under.
    limit: usize,
}

impl Fit {
    /// What was done to the new sounds, to go after "they are".
    pub fn squeezed(&self) -> Option<String> {
        let (rate, seconds) = self.most?;
        let rate = match rate {
            48_000.. => None,
            _ => Some(format!("stored at {} kHz", rate / 1000)),
        };
        let cut = (seconds < f32::MAX).then(|| format!("cut to {seconds:.2} seconds"));
        match (rate, cut) {
            (Some(rate), Some(cut)) => Some(format!("{rate} and {cut}")),
            (rate, cut) => rate.or(cut),
        }
    }

    /// Whether a changed sound loses quality that can be heard, and whether
    /// its end is cut off.
    pub fn done_to(&self, stream: &Stream, action: &Action) -> Result<(bool, bool)> {
        let Some((rate, seconds)) = self.most else { return Ok((false, false)) };
        let sound = match action {
            Action::Play(sound) => Flexible::new(stream.id, sound.rate, sound.samples.iter().copied()),
            Action::Gain(_) if stream.is_plain()? => Flexible::of(stream)?,
            _ => return Ok((false, false)),
        };
        Ok((rate < ROOM_RATE && sound.rate > rate, sound.heard as f32 > seconds * sound.rate as f32))
    }
}

/// A sound whose size can be changed.
struct Flexible {
    id: u32,
    rate: u32,
    /// Length without the silence at its end.
    heard: usize,
}

impl Flexible {
    fn new(id: u32, rate: u32, samples: impl DoubleEndedIterator<Item = i16> + ExactSizeIterator) -> Self {
        let mut samples = samples;
        let heard = samples.rposition(|s| s.unsigned_abs() > QUIET).map_or(1, |i| i + 1);
        Flexible { id, rate, heard }
    }

    /// Looks at the end of the sound without reading all of it.
    fn of(stream: &Stream) -> Result<Self> {
        Ok(Flexible::new(stream.id, stream.format()?.rate as u32, stream.samples()?))
    }

    /// How long [`Clip::shrink`] makes it.
    fn shrunk(&self, rate: u32, seconds: f32) -> usize {
        let kept = self.heard.min(((seconds * self.rate as f32) as usize).max(1));
        if self.rate <= rate {
            return kept;
        }
        ((kept as f64 * rate as f64 / self.rate as f64).round() as usize).max(1)
    }
}

/// Decides how to keep the file under `limit`. First `unused` sounds are
/// silenced and the largest untouched ones go to 32 kHz. Only then the new
/// sounds shrink: first in quality, then in length.
pub(crate) fn fit(file: &OriginalFile, actions: &FileActions, unused: &[u32], limit: usize) -> Result<Fit> {
    let mut shape = file.shape.clone();
    let mut new = Vec::new();
    for (id, action) in actions {
        let stream = file.stream(*id).with_context(|| format!("there is no sound {id:08X} in it"))?;
        match action {
            Action::Play(_) if silenced_instead(stream, Some(action)) => shape.resize(*id, stream.muted_samples()?)?,
            Action::Mute => shape.resize(*id, stream.muted_samples()?)?,
            Action::Play(sound) => {
                shape.resize(*id, sound.samples.len())?;
                new.push((*id, Some(sound)));
            }
            // A change in volume keeps the length.
            Action::Gain(_) if stream.is_plain()? => new.push((*id, None)),
            Action::Gain(_) => {}
        }
    }
    let mut fit = Fit { size: shape.size(), unused: vec![], room: vec![], most: None, limit };
    if fit.size <= limit {
        return Ok(fit);
    }
    for id in unused.iter().filter(|id| !actions.contains_key(id)) {
        let stream = file.stream(*id).context("a sound is missing")?;
        shape.resize(*id, stream.muted_samples()?)?;
        fit.unused.push(*id);
    }
    fit.size = shape.size();
    if fit.size <= limit {
        return Ok(fit);
    }
    for r in make_room(file, actions, &fit.unused, fit.size - limit)? {
        shape.resize(r.id, r.shrunk(ROOM_RATE, f32::MAX))?;
        fit.room.push(r.id);
    }

    // Many places often share one sound, so only look through each once.
    let mut seen: HashMap<*const Sound, usize> = HashMap::new();
    let mut flexible = Vec::with_capacity(new.len());
    for (id, sound) in new {
        flexible.push(match sound {
            Some(sound) => {
                let heard = seen
                    .entry(Arc::as_ptr(sound))
                    .or_insert_with(|| Flexible::new(id, 1, sound.samples.iter().copied()).heard);
                Flexible { id, rate: sound.rate, heard: *heard }
            }
            None => Flexible::of(file.stream(id).context("a sound is missing")?)?,
        });
    }
    let mut size_at = |rate: u32, seconds: f32| -> Result<usize> {
        for f in &flexible {
            shape.resize(f.id, f.shrunk(rate, seconds))?;
        }
        Ok(shape.size())
    };
    for rate in [48_000, 32_000, 24_000] {
        fit.size = size_at(rate, f32::MAX)?;
        if fit.size <= limit {
            fit.most = Some((rate, f32::MAX));
            return Ok(fit);
        }
    }
    // The longest length that fits, to a thousandth of a second.
    let (mut fits, mut too_long) = (0.0f32, LONGEST);
    while too_long - fits > 0.001 {
        let seconds = (fits + too_long) / 2.0;
        if size_at(24_000, seconds)? <= limit {
            fits = seconds;
        } else {
            too_long = seconds;
        }
    }
    ensure!(fits > SHORTEST, "the new sounds do not fit, even when cut very short");
    fit.size = size_at(24_000, fits)?;
    fit.most = Some((24_000, fits));
    Ok(fit)
}

/// The largest sounds the pack does not touch, enough of them to save at least
/// `bytes` where possible.
fn make_room(file: &OriginalFile, actions: &FileActions, unused: &[u32], bytes: usize) -> Result<Vec<Flexible>> {
    let mut large: Vec<(u32, &Stream)> = Vec::new();
    for s in file.awc.streams.iter().filter(|s| !actions.contains_key(&s.id) && !unused.contains(&s.id)) {
        // Some entries are not sounds.
        let Ok(format) = s.format() else { continue };
        if s.is_plain()? && format.rate as u32 > ROOM_RATE {
            large.push((format.samples, s));
        }
    }
    large.sort_by_key(|l| std::cmp::Reverse(l.0));
    let (mut room, mut saved) = (Vec::new(), 0);
    for (samples, s) in large {
        // A little extra, because files are padded.
        if saved > bytes + bytes / 20 {
            break;
        }
        let flexible = Flexible::of(s)?;
        saved += (samples as usize).saturating_sub(flexible.shrunk(ROOM_RATE, f32::MAX)) * 2;
        room.push(flexible);
    }
    Ok(room)
}

/// Every changed sound of a file. Nothing means silence.
pub(crate) type Sounds = HashMap<u32, Option<Arc<Sound>>>;

pub(crate) struct Built {
    /// The finished `.awc`.
    pub data: Vec<u8>,
    pub sounds: Sounds,
    /// Sounds that could not be replaced, so they were silenced.
    pub looping: usize,
}

/// Makes the file as [`fit`] decided.
pub(crate) fn finish(file: &OriginalFile, actions: &FileActions, fit: &Fit) -> Result<Built> {
    let mut most = fit.most;
    loop {
        let (sounds, looping) = make_sounds(file, actions, fit, most)?;
        let mut shape: Shape = file.shape.clone();
        let mut awc = file.awc.clone();
        for (id, sound) in &sounds {
            let stream = file.stream(*id).context("a sound is missing")?;
            match sound {
                None => awc.mute(*id)?,
                Some(sound) if stream.is_plain()? || matches!(actions.get(id), Some(Action::Play(_))) => {
                    awc.replace(*id, sound)?;
                }
                Some(sound) => awc.redraw(*id, &sound.samples)?,
            }
            let len = sound.as_ref().map_or(stream.muted_samples(), |s| Ok(s.samples.len()))?;
            shape.resize(*id, len)?;
        }
        if shape.size() <= fit.limit {
            // Working packs store edited files unencrypted at this level.
            return Ok(Built { data: awc.write(None)?, sounds, looping });
        }
        // The guess at a length was off by a little. Cut some more.
        let (rate, seconds) = most.unwrap_or((48_000, f32::MAX));
        most = Some((rate, if seconds == f32::MAX { LONGEST } else { seconds * 0.98 }));
        ensure!(seconds > SHORTEST, "the new sounds do not fit, even when cut very short");
    }
}

/// What a pack does to one sound in the end.
#[derive(Clone, Debug)]
pub(crate) enum Outcome {
    /// It stays as it is.
    Same,
    Silent,
    New(Arc<Sound>),
    /// The game's own sound at another volume, in dB.
    Louder(f32),
    /// The game's own sound at a lower rate, to make room for others.
    Smaller,
}

pub(crate) fn outcome(stream: &Stream, actions: &FileActions, fit: &Fit) -> Outcome {
    let action = actions.get(&stream.id);
    match action {
        _ if silenced_instead(stream, action) => Outcome::Silent,
        Some(Action::Mute) => Outcome::Silent,
        Some(Action::Play(sound)) => Outcome::New(sound.clone()),
        Some(Action::Gain(db)) => Outcome::Louder(*db),
        None if fit.unused.contains(&stream.id) => Outcome::Silent,
        None if fit.room.contains(&stream.id) => Outcome::Smaller,
        None => Outcome::Same,
    }
}

/// The sound that goes in the file, or nothing for silence and for sounds that stay.
pub(crate) fn make(stream: &Stream, outcome: &Outcome, most: Option<(u32, f32)>) -> Result<Option<Sound>> {
    let shrunk = |sound: Sound| match most {
        Some((rate, seconds)) => Clip::from_sound(&sound).shrink(rate, seconds).to_sound(),
        None => sound,
    };
    Ok(match outcome {
        Outcome::Same | Outcome::Silent => None,
        Outcome::New(sound) => Some(shrunk((**sound).clone())),
        Outcome::Louder(db) if stream.is_plain()? => Some(shrunk(louder(&stream.sound()?, *db)?)),
        Outcome::Louder(db) => Some(louder_loop(&stream.sound()?, stream.format()?.loop_point, *db)?),
        Outcome::Smaller => Some(Clip::from_sound(&stream.sound()?).shrink(ROOM_RATE, f32::MAX).to_sound()),
    })
}

fn make_sounds(
    file: &OriginalFile,
    actions: &FileActions,
    fit: &Fit,
    most: Option<(u32, f32)>,
) -> Result<(Sounds, usize)> {
    let mut sounds = Sounds::new();
    let mut looping = 0;
    let mut work: Vec<(&Stream, Outcome)> = Vec::new();
    // Many places often share one sound, so only work on each once.
    let mut shared: HashMap<*const Sound, Vec<u32>> = HashMap::new();
    for id in actions.keys().chain(&fit.unused).chain(&fit.room) {
        let stream = file.stream(*id).context("a sound is missing")?;
        let outcome = outcome(stream, actions, fit);
        match &outcome {
            Outcome::Same => continue,
            Outcome::Silent => {
                looping += silenced_instead(stream, actions.get(id)) as usize;
                sounds.insert(*id, None);
                continue;
            }
            Outcome::New(sound) => {
                let places = shared.entry(Arc::as_ptr(sound)).or_default();
                places.push(*id);
                if places.len() > 1 {
                    continue;
                }
            }
            Outcome::Louder(_) | Outcome::Smaller => {}
        }
        work.push((stream, outcome));
    }
    let made = try_parallel(&work, |(stream, outcome)| Ok(make(stream, outcome, most)?.map(Arc::new)))?;
    for ((stream, outcome), sound) in work.iter().zip(made) {
        match outcome {
            Outcome::New(of) => sounds.extend(shared[&Arc::as_ptr(of)].iter().map(|id| (*id, sound.clone()))),
            _ => _ = sounds.insert(stream.id, sound),
        }
    }
    Ok((sounds, looping))
}

/// Multiplies a sound. It must not get too loud for its 16 bits.
pub(crate) fn turned_down(sound: &Sound, db: f32) -> Sound {
    let gain = 10f32.powf(db / 20.0);
    let samples = sound.samples.iter().map(|s| (*s as f32 * gain).round() as i16).collect();
    Sound { rate: sound.rate, samples }
}

/// Changes the volume without distorting.
pub fn louder(sound: &Sound, db: f32) -> Result<Sound> {
    let top = sound.samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0) as f32;
    if top * 10f32.powf(db / 20.0) < LOUD {
        // Nothing to hold back. A whole file of sounds is a lot, so this is
        // worth telling apart.
        return Ok(turned_down(sound, db));
    }
    let edit = Edit { volume_db: db, ..Default::default() };
    Ok(edit.apply(&Clip::from_sound(sound))?.to_sound())
}

/// The same for a sound that repeats. The limiter looks a little ahead and
/// back, so it has to see what comes before the start and after the end.
/// Otherwise the loop could click.
fn louder_loop(sound: &Sound, loop_point: i32, db: f32) -> Result<Sound> {
    let len = sound.samples.len();
    let around = (sound.rate as usize / 100).min(len);
    let from = (loop_point.max(0) as usize).min(len - 1);
    let before = &sound.samples[len - around..];
    let after = sound.samples[from..].iter().cycle().take(around);
    let samples = before.iter().chain(&sound.samples).chain(after).copied().collect();
    let mut long = louder(&Sound { rate: sound.rate, samples }, db)?;
    long.samples.drain(..around);
    long.samples.truncate(len);
    Ok(long)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predicts_what_shrink_does() {
        let mut samples: Vec<i16> = (0..44_100).map(|i| ((i * 37) % 9000) as i16 - 4500).collect();
        samples.extend([5; 3000]);
        for rate in [24_000, 32_000, 44_100, 48_000] {
            let sound = Sound { rate, samples: samples.clone() };
            let f = Flexible::new(1, rate, sound.samples.iter().copied());
            for (most, seconds) in
                [(48_000, f32::MAX), (32_000, f32::MAX), (24_000, f32::MAX), (24_000, 0.4321), (24_000, 0.01)]
            {
                let shrunk = Clip::from_sound(&sound).shrink(most, seconds).to_sound();
                assert_eq!(f.shrunk(most, seconds), shrunk.samples.len(), "{rate} Hz to {most} Hz and {seconds} s");
            }
        }
    }

    #[test]
    fn a_louder_loop_still_meets_itself() {
        // A tone that fits the loop exactly, loud enough to need the limiter.
        let samples: Vec<i16> =
            (0..4800).map(|i| ((i as f32 / 48.0 * std::f32::consts::TAU).sin() * 30_000.0) as i16).collect();
        let sound = Sound { rate: 48_000, samples };
        let loud = louder_loop(&sound, 0, 12.0).unwrap();
        assert_eq!(loud.samples.len(), 4800);
        let step = |a: i16, b: i16| (a as i32 - b as i32).abs();
        let most = loud.samples.windows(2).map(|w| step(w[0], w[1])).max().unwrap();
        assert!(step(loud.samples[4799], loud.samples[0]) <= most);
        assert_eq!(louder_loop(&sound, 100, -6.0).unwrap().samples.len(), 4800);
    }

    #[test]
    fn says_what_was_done() {
        let fit = |most| Fit { size: 0, unused: vec![], room: vec![], most, limit: 0 };
        assert_eq!(fit(None).squeezed(), None);
        assert_eq!(fit(Some((48_000, f32::MAX))).squeezed(), None);
        assert_eq!(fit(Some((32_000, f32::MAX))).squeezed().unwrap(), "stored at 32 kHz");
        assert_eq!(fit(Some((24_000, 0.854))).squeezed().unwrap(), "stored at 24 kHz and cut to 0.85 seconds");
    }
}
