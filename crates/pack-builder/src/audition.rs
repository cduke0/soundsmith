//! Plays events the way the game would, with a pack in or without one.
//!
//! The game plays several sounds at once for most events, each with its own
//! level, side, pitch and delay. The gun map has examples of that. This puts
//! them together, with the pack's sounds in the places it changes.

use crate::build::{prepare, Job};
use crate::fit::{make, outcome, Outcome};
use crate::originals::Originals;
use crate::source::{lock, Sources, Voices};
use crate::spec::{is_pain, Change};
use crate::{PackSpec, PAIN};
use anyhow::{ensure, Context, Result};
use gta_archive::Keys;
use gta_audio::Sound;
use gun_map::rel::Side;
use gun_map::{Gun, GunMap, Held, Role, SoundRef, Take, Voice, Who};
use serde::{Deserialize, Serialize};
use sound_engine::{Clip, Edit, Stereo};
use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

const RATE: u32 = 48_000;
/// A few events, like the Flare Gun, are far louder than the rest. More than
/// this over full scale and a preview would only be distortion.
const MOST_OVER: f32 = 2.0;
/// The most a layer may be turned up, in dB. A few have settings the game cannot
/// really play, such as +33 dB for one of the Flare Gun's.
const MOST_DB: f32 = 15.0;
/// Turns everything down by the same amount, so a full shot with all its layers
/// stays clear of the limit and events keep their real differences in level.
const MASTER_DB: f32 = -6.0;
/// How your own shot sounds from far away, next to the distant part the game
/// has for that: much quieter and dull.
const FAR_DB: f32 = -16.0;
const FAR_HZ: f32 = 1500.0;
/// Ambience can go on for a long time.
const LONGEST: f32 = 12.0;
/// A silent event still gives something to draw.
const SHORTEST: f32 = 0.1;
/// Filters above this do nothing.
const TOP_HZ: f32 = 20_000.0;

/// Where you are when the shot goes off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// Firing outdoors: the shot and its echo.
    Close,
    /// Heard from a distance.
    Far,
    /// Firing inside a building.
    Indoor,
    Suppressed,
}

/// A pack's changes worked out once, so many events can be played quickly.
/// That includes making sounds smaller to fit, so this is what gets installed.
pub struct Audition {
    map: Arc<GunMap>,
    keys: Arc<Keys>,
    originals: Arc<Originals>,
    /// The files the pack changes.
    jobs: HashMap<String, Job>,
    ready: Voices,
}

impl Audition {
    /// `None` plays the unchanged game.
    pub fn new(
        spec: Option<&PackSpec>,
        originals: &Path,
        map: Arc<GunMap>,
        keys: Arc<Keys>,
        sources: &Sources,
    ) -> Result<Self> {
        let jobs = match spec {
            Some(spec) => prepare(spec, originals, &map, &keys, sources)?.0,
            None => vec![],
        };
        Ok(Audition {
            originals: sources.originals(originals, &keys)?,
            jobs: jobs.into_iter().map(|j| (j.name.clone(), j)).collect(),
            ready: sources.voices.clone(),
            map,
            keys,
        })
    }

    /// One shot of a gun with its echo. Different takes make the game's random
    /// choices differently.
    pub fn shot(&self, gun: &str, place: Place, take: usize) -> Result<Stereo> {
        let gun = self.gun(gun)?;
        let voices = self.shot_voices(gun, place, take, true)?;
        self.play(&voices).with_context(|| gun.name.clone())
    }

    /// The first or a `later` start of the sound of held-down fire, without the
    /// echo. Starts follow each other at the speed of [`held`]. Nothing for
    /// guns that sound once for every bullet.
    pub fn start(&self, gun: &str, place: Place, take: usize, later: bool) -> Result<Option<Stereo>> {
        let gun = self.gun(gun)?;
        let Some(voices) = self.start_voices(gun, place, take, later)? else { return Ok(None) };
        self.play(&voices).map(Some).with_context(|| gun.name.clone())
    }

    /// What is heard when the trigger is let go after so many starts: the end
    /// of the burst and its echo. Nothing for guns without a sound for that.
    pub fn let_go(&self, gun: &str, place: Place, take: usize, starts: usize) -> Result<Option<Stereo>> {
        let gun = self.gun(gun)?;
        let voices = self.end_voices(gun, place, take, starts);
        if !voices.iter().any(|v| self.originals.has(archive(&v.sound))) {
            return Ok(None);
        }
        self.play(&voices).map(Some).with_context(|| gun.name.clone())
    }

    /// The trigger held for some bullets, as the game plays it. Guns without
    /// automatic fire play their shots one after the other, and only the last
    /// has an echo, or they would pile up.
    pub fn burst(&self, gun: &str, place: Place, shots: usize) -> Result<Stereo> {
        ensure!((1..=60).contains(&shots), "a burst has 1 to 60 shots");
        let gun = self.gun(gun)?;
        let gap = gun.seconds_between_shots.clamp(0.02, 3.0);
        let mut all = Vec::new();
        let mut add = |voices: Vec<Voice>, at: f32| {
            all.extend(voices.into_iter().map(|v| Voice { delay: v.delay + at, ..v }));
        };
        if let Some(Held { every, .. }) = held(gun, place) {
            let starts = ((shots as f32 * gap / every).round() as usize).max(1);
            for n in 0..starts {
                add(self.start_voices(gun, place, n, n > 0)?.unwrap_or_default(), n as f32 * every);
            }
            add(self.end_voices(gun, place, 0, starts), starts as f32 * every);
        } else {
            for n in 0..shots {
                add(self.shot_voices(gun, place, n, n + 1 == shots)?, n as f32 * gap);
            }
        }
        self.play(&all).with_context(|| gun.name.clone())
    }

    /// A slot from a pack file, such as `headshot`, `reload/rifles/mag_out`,
    /// `effect/body_hits`, `RESIDENT/explosions` or `PAIN`. `footsteps` goes
    /// through the surfaces, and `footsteps/concrete` stays on one.
    pub fn event(&self, slot: &str, take: usize) -> Result<Stereo> {
        let take = self.event_voices(slot, take)?;
        self.play(&take).with_context(|| slot.to_string())
    }

    fn gun(&self, gun: &str) -> Result<&Gun> {
        self.map.gun(gun).with_context(|| format!("there is no gun called \"{gun}\""))
    }

    /// One of the takes of a gun's event.
    fn take(&self, gun: &Gun, role: Role, take: usize) -> Take {
        match gun.takes.get(&role).and_then(|t| pick(t, take)) {
            Some(t) => t.clone(),
            None => self.guess(gun, role, take),
        }
    }

    /// `tail` adds the echo, or what a room adds.
    fn shot_voices(&self, gun: &Gun, place: Place, take: usize, tail: bool) -> Result<Vec<Voice>> {
        let of = |role: Role| self.take(gun, role, take);
        let after = |role| if tail { of(role) } else { vec![] };
        let voices = match place {
            Place::Close => [of(Role::Shot), after(Role::Echo)].concat(),
            Place::Indoor => [of(Role::Shot), after(Role::Indoor)].concat(),
            Place::Far => of(Role::Shot).into_iter().map(from_afar).chain(of(Role::Report)).collect(),
            Place::Suppressed => {
                let voices = of(Role::Suppressed);
                ensure!(!voices.is_empty(), "{} has no sound with a suppressor", gun.name);
                voices
            }
        };
        self.can_play(gun, &voices)?;
        Ok(voices)
    }

    fn can_play(&self, gun: &Gun, voices: &[Voice]) -> Result<()> {
        ensure!(!voices.is_empty(), "no sound was found for {}", gun.name);
        ensure!(
            voices.iter().any(|v| self.originals.has(archive(&v.sound))),
            "{}: its shot is in a DLC file that the app cannot play",
            gun.name
        );
        Ok(())
    }

    fn start_voices(&self, gun: &Gun, place: Place, take: usize, later: bool) -> Result<Option<Vec<Voice>>> {
        let Some(shot) = held(gun, place) else { return Ok(None) };
        let of = |h: &Held| {
            let parts = if later && !h.later.is_empty() { &h.later } else { &h.first };
            pick(parts, take).cloned().unwrap_or_default()
        };
        let voices = match place {
            Place::Close | Place::Suppressed => of(shot),
            Place::Indoor => [of(shot), gun.held.get(&Role::Indoor).map(of).unwrap_or_default()].concat(),
            Place::Far => of(shot).into_iter().map(from_afar).chain(self.take(gun, Role::Report, take)).collect(),
        };
        self.can_play(gun, &voices)?;
        Ok(Some(voices))
    }

    fn end_voices(&self, gun: &Gun, place: Place, take: usize, starts: usize) -> Vec<Voice> {
        let Some(shot) = held(gun, place) else { return vec![] };
        let end = |h: &Held| pick(&h.end, take).cloned().unwrap_or_default();
        match place {
            Place::Close => [end(shot), self.echo_voices(gun, take, starts)].concat(),
            Place::Indoor => [end(shot), gun.held.get(&Role::Indoor).map(end).unwrap_or_default()].concat(),
            Place::Far => end(shot).into_iter().map(from_afar).collect(),
            Place::Suppressed => end(shot),
        }
    }

    /// The echo of a burst: one for each start, up to a limit.
    fn echo_voices(&self, gun: &Gun, take: usize, starts: usize) -> Vec<Voice> {
        let Some(echo) = gun.held.get(&Role::Echo) else { return self.take(gun, Role::Echo, take) };
        let count = starts.clamp(1, echo.most.unwrap_or(1).max(1) as usize);
        let mut out = Vec::new();
        for n in 0..=count {
            let part = match n {
                _ if n == count => &echo.end,
                0 if !echo.first.is_empty() => &echo.first,
                _ => &echo.later,
            };
            let voices = pick(part, take + n).cloned().unwrap_or_default().into_iter();
            out.extend(voices.map(|v| Voice { delay: v.delay + n as f32 * echo.every, ..v }));
        }
        out
    }

    /// A simple version of an event for maps without takes: one sound of the
    /// gun's own file, with one from the shared file for the other ear.
    fn guess(&self, gun: &Gun, role: Role, take: usize) -> Vec<Voice> {
        let sounds: Vec<&SoundRef> = match role {
            Role::Shot if !gun.shot_slots.is_empty() => gun.shot_slots.iter().collect(),
            _ => gun.get(Who::You, role).collect(),
        };
        let (shared, own): (Vec<_>, Vec<_>) = sounds.into_iter().partition(|s| s.file.starts_with("resident/"));
        let (own, shared) = (pick(&own, take), pick(&shared, take));
        let halves = own.is_some() && shared.is_some_and(|s| self.map.one_sided.contains(*s));
        let voice = |s: &&SoundRef, side| Voice {
            sound: (*s).clone(),
            side: if halves { side } else { Side::Both },
            ..Default::default()
        };
        own.map(|s| voice(s, Side::Left)).into_iter().chain(shared.map(|s| voice(s, Side::Right))).collect()
    }

    fn event_voices(&self, slot: &str, take: usize) -> Result<Take> {
        let slot = slot.to_lowercase();
        let map = &self.map;
        let takes: Cow<[Take]> = match slot.split('/').next().unwrap_or_default() {
            "reload" => map.reloads.iter().find(|r| r.slot() == slot).map(|r| r.takes[..].into()),
            "others" => map.others.iter().find(|o| o.slot() == slot).map(|o| o.takes[..].into()),
            "effect" => map.effects.iter().find(|e| e.slot == slot).map(|e| e.takes[..].into()),
            "footsteps" if !map.events.contains_key(&slot) => Some(
                map.events.iter().filter(|(k, _)| k.starts_with("footsteps/")).flat_map(|(_, t)| t.clone()).collect(),
            ),
            _ => map.events.get(&slot).map(|t| t[..].into()),
        }
        .unwrap_or_default();
        if let Some(take) = pick(&takes, take) {
            return Ok(take.clone());
        }
        // Without examples, play the sounds of the slot one by one.
        let every = |file: &str| Ok(self.originals.file(file, &self.keys)?.sounds());
        let mut sounds = if is_pain(&slot) {
            let files = self.originals.files(PAIN);
            let file = pick(&files, take).context("there is no copy of the original PAIN.rpf yet")?;
            every(file)?.into_iter().map(|id| SoundRef { file: file.clone(), id }).collect()
        } else {
            let target = Change::slot_target(&slot, &[], map, &every)?;
            if target.play.is_empty() {
                target.quiet
            } else {
                target.play
            }
        };
        if sounds.iter().any(|s| map.used.contains(s)) {
            sounds.retain(|s| map.used.contains(s));
        }
        let sound = pick(&sounds, take).with_context(|| format!("there is no sound in {slot}"))?;
        Ok(vec![Voice { sound: sound.clone(), ..Default::default() }])
    }

    fn play(&self, voices: &[Voice]) -> Result<Stereo> {
        let mut out = Stereo::new(RATE);
        for v in voices {
            let Some((clip, level)) = self.voice(v)? else { continue };
            let side = match v.side {
                _ if v.pan != 0.0 => v.pan,
                Side::Both => 0.0,
                Side::Left => -1.0,
                Side::Right => 1.0,
            };
            let clip = shaped(&clip, v)?;
            out.add(&clip, v.delay, Stereo::gains(MASTER_DB + level + v.db.min(MOST_DB), side));
        }
        let peak = out.left.iter().chain(&out.right).fold(0.0f32, |m, s| m.max(s.abs()));
        if peak > MOST_OVER {
            out.left.iter_mut().chain(&mut out.right).for_each(|s| *s *= MOST_OVER / peak);
        }
        let len = out.left.len().clamp((SHORTEST * RATE as f32) as usize, (LONGEST * RATE as f32) as usize);
        let cut = out.left.len() > len;
        for ear in [&mut out.left, &mut out.right] {
            ear.resize(len, 0.0);
            if cut {
                let fade = RATE as usize / 5;
                ear[len - fade..].iter_mut().enumerate().for_each(|(i, s)| *s *= 1.0 - i as f32 / fade as f32);
            }
        }
        Ok(out)
    }

    /// The sound of a voice as it is in the finished pack, at its pitch, and
    /// the level the game gives that place. Nothing when it is silent, or in a
    /// file outside the archives.
    fn voice(&self, v: &Voice) -> Result<Option<(Arc<Clip>, f32)>> {
        if !self.originals.has(archive(&v.sound)) {
            return Ok(None);
        }
        let file = self.originals.file(&v.sound.file, &self.keys)?;
        let Some(stream) = file.stream(v.sound.id) else { return Ok(None) };
        let level = stream.format()?.level_db();
        let job = self.jobs.get(&v.sound.file);
        let outcome = job.map_or(Outcome::Same, |j| outcome(stream, &j.actions, &j.fit));
        let most = job.and_then(|j| j.fit.most);
        let own = format!("{}/{:x}", v.sound.file, v.sound.id);
        let name = match &outcome {
            Outcome::Silent => return Ok(None),
            Outcome::Same => own,
            Outcome::Smaller => format!("{own} smaller"),
            Outcome::Louder(db) => format!("{own} {db} {most:?}"),
            Outcome::New(sound) => format!("{:x} {most:?}", print_of(sound)),
        };
        let cents = v.cents.round();
        let key = format!("{name} @{cents}");
        if let Some(clip) = lock(&self.ready).get(&key) {
            return Ok(Some((clip, level)));
        }
        let sound = match make(stream, &outcome, most)? {
            Some(sound) => sound,
            None => stream.sound()?,
        };
        let mut clip = Clip::from_sound(&sound);
        // Playing faster is the same as saying the rate was higher.
        clip.rate = (clip.rate as f64 * 2f64.powf(cents as f64 / 1200.0)).round().max(1.0) as u32;
        let clip = Arc::new(Clip { rate: RATE, samples: clip.at_rate(RATE).into_owned() });
        lock(&self.ready).put(key, clip.clone(), clip.samples.len() * size_of::<f32>());
        Ok(Some((clip, level)))
    }
}

/// How a gun's own sound goes on while the trigger is held. Nothing when it
/// sounds once for every bullet.
pub fn held(gun: &Gun, place: Place) -> Option<&Held> {
    gun.held.get(&if place == Place::Suppressed { Role::Suppressed } else { Role::Shot })
}

fn from_afar(v: Voice) -> Voice {
    Voice { db: v.db + FAR_DB, low_pass: Some(v.low_pass.unwrap_or(FAR_HZ).min(FAR_HZ)), ..v }
}

fn archive(sound: &SoundRef) -> &str {
    sound.file.split('/').next().unwrap_or_default()
}

fn pick<T>(from: &[T], take: usize) -> Option<&T> {
    from.get(take.checked_rem(from.len())?)
}

/// The same for sounds with the same content.
fn print_of(sound: &Sound) -> u64 {
    let mut h = DefaultHasher::new();
    sound.rate.hash(&mut h);
    sound.samples.hash(&mut h);
    h.finish()
}

/// The parts of a voice that change the sound itself: where it starts and
/// stops, and its filters.
fn shaped<'a>(clip: &'a Clip, v: &Voice) -> Result<Cow<'a, Clip>> {
    let speed = 2f32.powf(v.cents / 1200.0);
    let filter = |hz: Option<f32>| hz.filter(|hz| (20.0..TOP_HZ).contains(hz)).unwrap_or(0.0);
    let start = (v.start / speed).max(0.0);
    let end = v.cut.map(|c| start + c.after.max(0.0) + c.fade.max(0.0));
    let edit = Edit {
        high_cut: filter(v.low_pass),
        low_cut: filter(v.high_pass),
        fade_in: v.fade_in.max(0.0),
        fade_out: v.cut.map_or(0.0, |c| c.fade.max(0.0)),
        ..Default::default()
    };
    if edit == Edit::default() && start == 0.0 && end.is_none() {
        return Ok(Cow::Borrowed(clip));
    }
    // Cut here and not by the edit, which would add short fades that the game
    // does not have.
    let at = |seconds: f32| ((seconds * clip.rate as f32).round() as usize).min(clip.samples.len());
    let part = at(start)..end.map_or(clip.samples.len(), at);
    if part.is_empty() {
        return Ok(Cow::Owned(Clip { rate: clip.rate, samples: vec![] }));
    }
    let part = Clip { rate: clip.rate, samples: clip.samples[part].to_vec() };
    // A sound that is over before the cut does not fade.
    let over = end.is_none_or(|e| (e - edit.fade_out) * clip.rate as f32 >= clip.samples.len() as f32);
    Ok(Cow::Owned(Edit { fade_out: if over { 0.0 } else { edit.fade_out }, ..edit }.apply(&part)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gun_map::Cut;

    fn flat() -> Clip {
        Clip { rate: 1000, samples: vec![0.5; 1000] }
    }

    #[test]
    fn a_voice_starts_and_stops_where_the_game_says() {
        let clip = flat();
        let v = Voice { start: 0.2, fade_in: 0.1, cut: Some(Cut { after: 0.3, fade: 0.2 }), ..Default::default() };
        let c = shaped(&clip, &v).unwrap();
        assert_eq!(c.samples.len(), 500);
        assert!(c.samples[0] < 0.01 && c.samples[200] == 0.5 && c.samples[499] < 0.01);
        // An octave up, the same place comes twice as early.
        let v = Voice { start: 0.4, cents: 1200.0, ..Default::default() };
        assert_eq!(shaped(&clip, &v).unwrap().samples.len(), 800);
        let v = Voice { start: 5.0, ..Default::default() };
        assert!(shaped(&clip, &v).unwrap().samples.is_empty());
        let v = Voice { cut: Some(Cut { after: 3.0, fade: 0.2 }), ..Default::default() };
        assert_eq!(shaped(&clip, &v).unwrap().samples, clip.samples);
        // The game starts in the middle of a sound without a fade.
        let v = Voice { start: 0.2, cut: Some(Cut { after: 0.3, fade: 0.0 }), ..Default::default() };
        assert_eq!(shaped(&clip, &v).unwrap().samples, [0.5; 300]);
    }

    #[test]
    fn takes_go_round() {
        assert_eq!((0..4).map(|i| *pick(&[7, 8, 9], i).unwrap()).collect::<Vec<_>>(), [7, 8, 9, 7]);
        assert_eq!(pick::<u8>(&[], 3), None);
    }
}
