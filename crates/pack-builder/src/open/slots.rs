//! Everything a pack changes that is not one gun's: slots, whole files, and
//! single sounds for what is left.

use super::compare::{source, State, Work};
use super::{Changed, Group, Made};
use crate::plan::Action;
use crate::spec::{Change, Source};
use crate::{capital, folder_of, title, PAIN};
use anyhow::Result;
use gta_audio::Sound;
use gun_map::{Class, SoundRef};
use sound_engine::Kind;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// Packs often miss a few sounds of a slot. From this share on, the slot
/// counts as replaced as a whole.
const MOST_OF_IT: f32 = 0.9;

/// What to ask for so that some sounds come out as they are in the pack.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Shape {
    /// One for each place in turn, starting again when they run out.
    Sounds(Vec<usize>),
    Mute,
    Gain(f32),
}

/// A sound and what to call it.
type Named = (String, Arc<Sound>);

/// A slot that may explain some of the differences.
struct Slot {
    target: String,
    label: String,
    kind: Kind,
    play: Vec<SoundRef>,
    quiet: Vec<SoundRef>,
    volume_only: bool,
    /// Whether it may count although most of its sounds were already
    /// explained by something else.
    leftovers: bool,
}

pub(super) fn in_turn(sounds: &[usize]) -> Vec<Source> {
    sounds.iter().map(|n| source(*n)).collect()
}

pub(super) fn slot_change(slot: &str, only: &[SoundRef], shape: &Shape) -> Change {
    let mut change = Change {
        slot: Some(slot.to_string()),
        only: only.iter().map(|s| format!("0x{:08X}", s.id)).collect(),
        ..Default::default()
    };
    match shape {
        Shape::Sounds(sounds) => change.sounds = in_turn(sounds),
        Shape::Mute => change.mute = true,
        Shape::Gain(db) => change.gain_db = Some(*db),
    }
    change
}

/// The shortest list that gives every place its sound when it is repeated.
/// Places without one do not matter.
pub(super) fn shortest(places: &[Option<usize>]) -> Vec<usize> {
    let Some(first) = places.iter().flatten().next() else { return vec![] };
    let list = (1..=places.len()).find_map(|len| {
        let mut list = vec![None; len];
        for (i, wanted) in places.iter().enumerate() {
            let place = &mut list[i % len];
            match (*place, *wanted) {
                (Some(a), Some(b)) if a != b => return None,
                (None, wanted) => *place = wanted,
                _ => {}
            }
        }
        Some(list)
    });
    list.into_iter().flatten().map(|n| n.unwrap_or(*first)).collect()
}

impl Work<'_> {
    pub(super) fn explain(&mut self, problems: &mut Vec<String>) -> Result<()> {
        self.guns()?;
        self.gun_volumes()?;
        self.hits()?;
        self.slots(self.reloads())?;
        self.partial(self.reloads())?;
        self.slots(self.effects())?;
        self.slots(self.others())?;
        self.slots(self.whole_files()?)?;
        self.rest()?;
        let screams = folder_of(PAIN) + "/";
        if self.wrong(&self.planned()?).iter().any(|s| s.file.starts_with(&screams)) {
            problems.push("It has other screams too, which the app can only turn up, down or off.".into());
        }
        Ok(())
    }

    /// The one thing that was done to all of a slot, if there is one. Sounds
    /// in `taken` already have a stronger change, so they do not matter.
    fn shape(&self, slot: &Slot, taken: &BTreeMap<SoundRef, Action>, enough: f32) -> Option<Shape> {
        let state = |s: &SoundRef| self.states.get(s);
        let all = || slot.play.iter().chain(&slot.quiet);
        let is_free = |s: &SoundRef| !taken.contains_key(s) && !matches!(state(s), Some(State::Any));
        let free: Vec<_> = all().filter(|s| is_free(s)).collect();
        let fits = |shape: &Shape, s: &SoundRef| match shape {
            Shape::Mute => matches!(state(s), Some(State::Silent(_) | State::Any)),
            Shape::Gain(db) => self.is_louder(s, *db),
            Shape::Sounds(_) => matches!(state(s), Some(State::New(_) | State::Any)),
        };
        // Most of the slot has to be like this, or the name would mislead.
        let fair = |shape: &Shape, among: &[SoundRef]| {
            slot.leftovers || among.iter().filter(|s| fits(shape, s)).count() * 2 >= among.len()
        };
        let everything: Vec<_> = all().cloned().collect();
        let gain = self.gain_of(free.iter().copied()).map(Shape::Gain);
        for shape in std::iter::once(Shape::Mute).chain(gain) {
            if !free.is_empty() && free.iter().all(|s| fits(&shape, s)) && fair(&shape, &everything) {
                return Some(shape);
            }
        }
        if slot.volume_only {
            return None;
        }
        let new = |s: &SoundRef| match state(s) {
            Some(State::New(n)) if !taken.contains_key(s) => Some(*n),
            _ => None,
        };
        // Sounds that cannot be replaced are silent either way.
        let counted = slot.play.iter().filter(|s| is_free(s) && (new(s).is_some() || self.can_replace(s))).count();
        let replaced = slot.play.iter().filter(|s| new(s).is_some()).count();
        if replaced == 0 || (replaced as f32) < counted as f32 * enough {
            return None;
        }
        let shape = Shape::Sounds(shortest(&slot.play.iter().map(new).collect::<Vec<_>>()));
        fair(&shape, &slot.play).then_some(shape)
    }

    /// Adds a group and the changes behind it.
    pub(super) fn add(&mut self, target: &str, label: String, kind: Kind, shape: Shape, changes: Vec<Change>) {
        let change = match shape {
            Shape::Mute => Changed::Mute,
            Shape::Gain(db) => Changed::Gain(db),
            Shape::Sounds(list) => {
                let mut sounds = Vec::new();
                list.into_iter().for_each(|n| {
                    if !sounds.contains(&n) {
                        sounds.push(n)
                    }
                });
                for n in &sounds {
                    self.labels.entry(*n).or_insert_with(|| label.clone());
                }
                Changed::Sounds(sounds)
            }
        };
        self.made.extend(changes.into_iter().map(|change| Made { target: target.into(), change }));
        self.groups.push(Group { target: target.into(), label, kind, change });
    }

    /// Adds changes if they only make things right. Sounds in `allowed` may
    /// get worse.
    pub(super) fn try_add(
        &mut self,
        target: &str,
        label: String,
        kind: Kind,
        shape: Shape,
        changes: Vec<Change>,
        allowed: &[SoundRef],
    ) -> Result<bool> {
        let before = self.wrong(&self.planned()?);
        let made = self.made.len();
        self.made.extend(changes.iter().map(|c| Made { target: target.into(), change: c.clone() }));
        let after = self.wrong(&self.planned()?);
        self.made.truncate(made);
        let good = after.iter().all(|s| before.contains(s) || allowed.contains(s))
            && before.iter().any(|s| !after.contains(s));
        if good {
            self.add(target, label, kind, shape, changes);
        }
        Ok(good)
    }

    /// Remembers which sounds a new one silences around it.
    fn silences(&mut self, slot: &Slot, shape: &Shape) {
        if let Shape::Sounds(sounds) = shape {
            for s in &slot.quiet {
                self.around.insert(s.clone(), (slot.target.clone(), sounds.clone()));
            }
        }
    }

    fn hits(&mut self) -> Result<()> {
        for (slot, label, kind) in [
            ("headshot", "Headshot", Kind::Headshots),
            ("ragdoll", "Ragdoll", Kind::Ragdoll),
            ("footsteps", "Footsteps", Kind::Footsteps),
        ] {
            let every = |file: &str| Ok(self.originals.file(file, self.keys)?.sounds());
            let target = Change::slot_target(slot, &[], self.map, &every)?;
            let mut slot = Slot {
                target: slot.into(),
                label: label.into(),
                kind,
                play: target.play,
                quiet: target.quiet,
                volume_only: false,
                leftovers: true,
            };
            let taken = self.planned()?;
            if let Some(shape) = self.shape(&slot, &taken, MOST_OF_IT) {
                let change = slot_change(&slot.target, &[], &shape);
                self.silences(&slot, &shape);
                self.add(&slot.target, slot.label, kind, shape, vec![change]);
                continue;
            }
            // Maybe only the main sounds were changed, or only some of them.
            slot.quiet.clear();
            match self.shape(&slot, &taken, 1.0) {
                Some(shape) => {
                    let change = slot_change(&slot.target, &slot.play, &shape);
                    self.add(&slot.target, slot.label, kind, shape, vec![change]);
                }
                None => self.partial(vec![slot])?,
            }
        }
        Ok(())
    }

    /// Slots where only some sounds are new.
    fn partial(&mut self, slots: Vec<Slot>) -> Result<()> {
        for slot in slots {
            let wrong = self.wrong(&self.planned()?);
            let new: Vec<SoundRef> =
                slot.play.iter().filter(|s| wrong.contains(s) && self.new_at(s).is_some()).cloned().collect();
            if new.is_empty() {
                continue;
            }
            let shape = Shape::Sounds(shortest(&new.iter().map(|s| self.new_at(s)).collect::<Vec<_>>()));
            let change = slot_change(&slot.target, &new, &shape);
            self.try_add(&slot.target, slot.label, slot.kind, shape, vec![change], &[])?;
        }
        Ok(())
    }

    fn reloads(&self) -> Vec<Slot> {
        let slot = |r: &gun_map::Reload| Slot {
            target: r.slot(),
            label: capital(&r.label()),
            kind: Kind::Reloads,
            play: r.sounds.iter().cloned().collect(),
            quiet: vec![],
            volume_only: false,
            leftovers: false,
        };
        self.map.reloads.iter().map(slot).collect()
    }

    fn effects(&self) -> Vec<Slot> {
        let slot = |e: &gun_map::Effect| Slot {
            target: e.slot.clone(),
            label: if e.label.is_empty() { title(&e.slot) } else { e.label.clone() },
            kind: match e.slot.as_str() {
                "effect/body_hits" | "effect/melee_hits" | "effect/bullet_impacts" | "effect/bullet_whizz" => {
                    Kind::Hits
                }
                "effect/shell_casings" | "effect/vehicle_impacts" => Kind::Hits,
                "effect/clothing" => Kind::Footsteps,
                _ => Kind::Guns,
            },
            play: e.play.iter().cloned().collect(),
            quiet: e.quiet.iter().cloned().collect(),
            volume_only: e.play.is_empty(),
            leftovers: false,
        };
        self.map.effects.iter().map(slot).collect()
    }

    fn others(&self) -> Vec<Slot> {
        let class = |c: Class| match c {
            Class::Smgs => "SMGs".to_string(),
            c => c.key().replace('_', " "),
        };
        let slot = |o: &gun_map::Others| Slot {
            target: o.slot(),
            label: format!("Other players' {}", class(o.class)),
            kind: Kind::Guns,
            play: o.sounds.keys().cloned().collect(),
            quiet: vec![],
            volume_only: true,
            leftovers: false,
        };
        self.map.others.iter().map(slot).collect()
    }

    fn whole_files(&self) -> Result<Vec<Slot>> {
        let mut screams = Vec::new();
        let mut slots = Vec::new();
        for file in self.files.keys().collect::<BTreeSet<_>>() {
            let ids = self.originals.file(file, self.keys)?.sounds();
            let play: Vec<_> = ids.into_iter().map(|id| SoundRef { file: file.clone(), id }).collect();
            if file.starts_with(&(folder_of(PAIN) + "/")) {
                screams.extend(play);
                continue;
            }
            let (target, label, kind) = (slot_name(file), title(file), file_kind(file));
            slots.push(Slot { target, label, kind, play, quiet: vec![], volume_only: false, leftovers: true });
        }
        if !screams.is_empty() {
            slots.push(Slot {
                target: PAIN.trim_end_matches(".rpf").into(),
                label: "Screams and groans".into(),
                kind: Kind::Other,
                play: screams,
                quiet: vec![],
                volume_only: true,
                leftovers: true,
            });
        }
        Ok(slots)
    }

    /// Uses the slot that explains the most, and again, until none helps.
    fn slots(&mut self, mut slots: Vec<Slot>) -> Result<()> {
        loop {
            let taken = self.planned()?;
            let wrong = self.wrong(&taken);
            let explains = |s: &Slot| s.play.iter().chain(&s.quiet).filter(|s| wrong.contains(s)).count();
            slots.retain(|s| explains(s) > 0);
            let shapes: Vec<_> = slots.iter().map(|s| self.shape(s, &taken, 1.0)).collect();
            let useful = slots.iter().enumerate().filter(|(i, _)| shapes[*i].is_some());
            // The first of the best.
            let best = useful.min_by_key(|(_, s)| std::cmp::Reverse(explains(s))).map(|(i, _)| i);
            let Some((best, shape)) = best.and_then(|i| Some((i, shapes[i].clone()?))) else { return Ok(()) };
            let slot = slots.remove(best);
            let change = slot_change(&slot.target, &[], &shape);
            let allowed = if matches!(shape, Shape::Sounds(_)) { &slot.quiet[..] } else { &[] };
            if self.try_add(&slot.target, slot.label.clone(), slot.kind, shape.clone(), vec![change], allowed)? {
                self.silences(&slot, &shape);
            }
        }
    }

    /// Lists the other changed sounds one by one, grouped by file and by what
    /// was done to them.
    fn rest(&mut self) -> Result<()> {
        let wrong = self.wrong(&self.planned()?);
        // The builder silences the layers around a new sound. Packs often have
        // the new sound in those too, which adds nothing.
        let repeated =
            |s: &SoundRef| self.new_at(s).is_some_and(|n| self.around.get(s).is_some_and(|a| a.1.contains(&n)));
        let left: Vec<_> =
            wrong.into_iter().filter(|s| !s.file.starts_with(&(folder_of(PAIN) + "/")) && !repeated(s)).collect();
        let first = self.made.len();
        for made in self.one_by_one(&left) {
            self.made.push(Made { target: made.0, change: made.3 });
        }
        // A stronger change can already have some of them. Those stay as they are.
        let wrong = self.wrong(&self.planned()?);
        self.made.truncate(first);
        let left: Vec<_> = left.into_iter().filter(|s| !wrong.contains(s)).collect();
        for (target, count, shape, change) in self.one_by_one(&left) {
            // Only there to keep a layer that a new sound would silence.
            if shape == Shape::Gain(0.0) {
                self.made.push(Made { target, change });
                continue;
            }
            let file = change.slot.clone().unwrap_or_default().to_lowercase();
            let label = format!("{}: {count} sound{}", title(&file), if count == 1 { "" } else { "s" });
            self.add(&target, label, file_kind(&file), shape, vec![change]);
        }
        Ok(())
    }

    /// Changes for single sounds: the target, how many there are, and what is done.
    fn one_by_one(&self, sounds: &[SoundRef]) -> Vec<(String, usize, Shape, Change)> {
        let mut files: BTreeMap<&str, Vec<&SoundRef>> = BTreeMap::new();
        for s in sounds {
            files.entry(&s.file).or_default().push(s);
        }
        let mut made = Vec::new();
        for (file, sounds) in files {
            let slot = slot_name(file);
            let mut add = |target: &str, only: Vec<SoundRef>, shape: Shape| {
                if !only.is_empty() {
                    made.push((target.to_string(), only.len(), shape.clone(), slot_change(&slot, &only, &shape)));
                }
            };
            let of = |wanted: &dyn Fn(&SoundRef) -> bool| -> Vec<SoundRef> {
                sounds.iter().filter(|s| wanted(s)).map(|s| (*s).clone()).collect()
            };
            let new = of(&|s| self.new_at(s).is_some());
            let list = shortest(&new.iter().map(|s| self.new_at(s)).collect::<Vec<_>>());
            add(&slot, new, Shape::Sounds(list));
            add(&slot, of(&|s| matches!(self.states.get(s), Some(State::Silent(_)))), Shape::Mute);
            let louder = of(&|s| matches!(self.states.get(s), Some(State::Gain(_))));
            match self.gain_of(louder.iter()).filter(|db| louder.iter().all(|s| self.is_louder(s, *db))) {
                Some(db) => add(&slot, louder, Shape::Gain(db)),
                None => {
                    // Whole dBs are close enough, and do not make a change for every sound.
                    let mut steps: BTreeMap<i32, Vec<SoundRef>> = BTreeMap::new();
                    for s in louder {
                        if let Some(State::Gain(gain)) = self.states.get(&s) {
                            steps.entry(gain.db.round().clamp(-60.0, 24.0) as i32).or_default().push(s);
                        }
                    }
                    steps.remove(&0);
                    steps.into_iter().for_each(|(db, only)| add(&slot, only, Shape::Gain(db as f32)));
                }
            }
            let mut kept: BTreeMap<&str, Vec<SoundRef>> = BTreeMap::new();
            for s in sounds.iter().filter(|s| !self.states.contains_key(s)) {
                if let Some((target, _)) = self.around.get(s) {
                    kept.entry(target).or_default().push((*s).clone());
                }
            }
            kept.into_iter().for_each(|(target, only)| add(target, only, Shape::Gain(0.0)));
        }
        made
    }

    /// Gives the sounds their final numbers and names.
    pub(super) fn finish(mut self) -> (Vec<Group>, Vec<Named>, Vec<Made>) {
        let mut order: Vec<usize> = Vec::new();
        for group in &mut self.groups {
            let Changed::Sounds(sounds) = &mut group.change else { continue };
            for n in sounds {
                let place = order.iter().position(|o| o == n).unwrap_or_else(|| {
                    order.push(*n);
                    order.len() - 1
                });
                *n = place;
            }
        }
        let new: HashMap<String, usize> = order.iter().enumerate().map(|(i, n)| (n.to_string(), i)).collect();
        for id in self.made.iter_mut().flat_map(|m| &mut m.change.sounds).flat_map(|s| s.ids_mut()) {
            if let Some(n) = new.get(id) {
                *id = n.to_string();
            }
        }
        let labels: Vec<String> =
            order.iter().map(|n| self.labels.remove(n).unwrap_or_else(|| "Sound".into())).collect();
        let mut used: HashMap<&str, usize> = HashMap::new();
        let mut sounds = Vec::with_capacity(order.len());
        for (label, n) in labels.iter().zip(order) {
            let count = used.entry(label).or_default();
            *count += 1;
            let alone = labels.iter().filter(|l| *l == label).count() == 1;
            sounds.push((if alone { label.clone() } else { format!("{label} {count}") }, self.sounds[n].clone()));
        }
        // Guns go last, as the app writes them. Their own order matters.
        self.made.sort_by_key(|m| m.change.gun.is_some());
        (self.groups, sounds, self.made)
    }
}

/// `RESIDENT/weapons` for `resident/weapons`, as in pack files.
pub(super) fn slot_name(file: &str) -> String {
    file.split_once('/').map_or_else(|| file.to_string(), |(folder, name)| format!("{}/{name}", folder.to_uppercase()))
}

fn file_kind(file: &str) -> Kind {
    match file {
        "resident/weapons" => Kind::Guns,
        f if f.starts_with("weapons_player/") => Kind::Guns,
        f if f.starts_with("resident/feet") => Kind::Footsteps,
        "resident/collision" | "resident/collisions" | "resident/melee" => Kind::Hits,
        _ => Kind::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_shortest_list_of_sounds() {
        let all = |places: &[i32]| shortest(&places.iter().map(|p| usize::try_from(*p).ok()).collect::<Vec<_>>());
        assert_eq!(all(&[3, 3, 3]), [3]);
        assert_eq!(all(&[1, 2, 1, 2, 1]), [1, 2]);
        assert_eq!(all(&[1, 2, 2]), [1, 2, 2]);
        // Places that do not matter fit in.
        assert_eq!(all(&[-1, 5, -1, 5]), [5]);
        assert_eq!(all(&[1, -1, 3, 1, 2, 3]), [1, 2, 3]);
        assert_eq!(all(&[-1, -1]), [0usize; 0]);
    }

    #[test]
    fn names_are_readable() {
        assert_eq!(slot_name("weapons_player/ptl_pistol"), "WEAPONS_PLAYER/ptl_pistol");
        assert_eq!(title("resident/player_switch"), "Player switch");
    }
}
