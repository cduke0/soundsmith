//! Which guns a pack gives another shot.

use super::alike::louder_by;
use super::compare::{State, Work, CLOSE};
use super::slots::{in_turn, shortest, slot_change, slot_name, Shape};
use super::Made;
use crate::fit::louder;
use crate::spec::Change;
use anyhow::Result;
use gun_map::{Editable, Gun, SoundRef};
use sound_engine::Kind;
use std::collections::{BTreeMap, BTreeSet};

/// A gun with a new shot.
struct Wanted<'a> {
    gun: &'a Gun,
    /// Its sounds, in turn.
    sounds: Vec<usize>,
    /// The sound it wants in each slot.
    slots: Vec<(&'a SoundRef, usize)>,
    clean: bool,
}

impl Wanted<'_> {
    fn change(&self) -> Change {
        Change {
            gun: Some(self.gun.id.clone()),
            sounds: in_turn(&self.sounds),
            clean_shot: self.clean,
            ..Default::default()
        }
    }
}

impl<'a> Work<'a> {
    /// The slots in the gun's own files. The others are halves many guns share.
    fn own(gun: &Gun) -> impl Iterator<Item = &SoundRef> {
        gun.shot_slots.iter().filter(|s| s.file.starts_with("weapons_player/"))
    }

    /// Guns that share their shot, directly or through another one.
    fn cards(&self) -> Vec<Vec<&'a Gun>> {
        let map = self.map;
        let mut done: BTreeSet<&str> = BTreeSet::new();
        let mut cards = Vec::new();
        for gun in map.guns.iter().filter(|g| g.editable() == Editable::Yes && Self::own(g).next().is_some()) {
            if !done.insert(&gun.id) {
                continue;
            }
            let mut card = vec![gun];
            let mut i = 0;
            while let Some(next) = card.get(i).copied() {
                card.extend(
                    map.same_shot(next).into_iter().filter(|g| done.insert(&g.id) && g.editable() == Editable::Yes),
                );
                i += 1;
            }
            card.sort_by_key(|g| map.guns.iter().position(|m| m.id == g.id));
            cards.push(card);
        }
        cards
    }

    pub(super) fn new_at(&self, sound: &SoundRef) -> Option<usize> {
        match self.states.get(sound) {
            Some(State::New(n)) => Some(*n),
            _ => None,
        }
    }

    /// The new sound in a slot of a gun. Some slots are turned down so both
    /// ears are equally loud, and those give the sound as it was before that.
    fn before_trim(&self, gun: &Gun, slot: &SoundRef) -> Option<usize> {
        let n = self.new_at(slot)?;
        let trim = |s: &SoundRef| gun.shot_trims.iter().find(|t| t.0 == *s).map(|t| t.1);
        let Some(db) = trim(slot) else { return Some(n) };
        let others = gun.shot_slots.iter().filter(|s| trim(s).is_none()).filter_map(|s| self.new_at(s));
        let mut same = others.filter(|m| {
            let gain = louder_by(&self.sounds[*m], &self.sounds[n]);
            // Other people's packs have the same sound in both.
            gain.is_some_and(|g| (g.db - db).abs() < CLOSE || g.db.abs() < CLOSE)
        });
        same.next()
    }

    pub(super) fn guns(&mut self) -> Result<()> {
        let mut cards = Vec::new();
        for card in self.cards() {
            let mut wanted = Vec::new();
            for gun in &card {
                wanted.extend(self.wanted(gun)?);
            }
            cards.push((card, wanted));
        }
        let changed: Vec<_> = cards.iter().flat_map(|c| &c.1).map(|w| w.gun).collect();
        let clean = self.clean(&changed);

        let mut picked = Vec::new();
        for (card, mut wanted) in cards {
            wanted.iter_mut().for_each(|w| w.clean = clean.contains(&w.gun.id));
            let wanted = self.needed(wanted)?;
            if wanted.is_empty() {
                continue;
            }
            for w in &wanted {
                for n in &w.sounds {
                    self.labels.entry(*n).or_insert_with(|| w.gun.name.clone());
                }
            }
            let sounds = wanted.iter().flat_map(|w| w.sounds.clone()).collect();
            self.add(&card[0].id, names(&card), Kind::Guns, Shape::Sounds(sounds), vec![]);
            picked.extend(wanted.into_iter().map(|w| (card[0].id.clone(), w)));
        }
        // Where guns share a half, the last one gets it.
        let right = |w: &Wanted, slot: &SoundRef| {
            let wanted = w.slots.iter().find(|s| s.0 == slot)?.1;
            Some(self.before_trim(w.gun, slot)? == wanted)
        };
        let after = |a: usize, b: usize| {
            let (a, b) = (&picked[a].1, &picked[b].1);
            a.slots.iter().any(|(s, _)| right(a, s) == Some(true) && right(b, s) == Some(false))
        };
        let order = in_order(picked.len(), after);
        let made = order.into_iter().map(|i| Made { target: picked[i].0.clone(), change: picked[i].1.change() });
        let made: Vec<_> = made.collect();
        self.made.extend(made);
        Ok(())
    }

    /// The new shot of a gun, if it has one.
    fn wanted(&mut self, gun: &'a Gun) -> Result<Option<Wanted<'a>>> {
        let mut own: BTreeMap<&SoundRef, usize> = BTreeMap::new();
        for slot in Self::own(gun) {
            let Some(n) = self.new_at(slot) else { continue };
            let n = match self.before_trim(gun, slot) {
                Some(n) => n,
                // Its other half is something else, so undo it here.
                None => {
                    let db = gun.shot_trims.iter().find(|t| t.0 == *slot).map_or(0.0, |t| t.1);
                    let sound = louder(&self.sounds[n], -db)?;
                    self.number(sound)
                }
            };
            own.insert(slot, n);
        }
        if own.is_empty() {
            return Ok(None);
        }
        let mine: BTreeSet<usize> = own.values().copied().collect();
        // The shared halves often have the sound of another gun.
        let place = |s| own.get(s).copied().or_else(|| self.before_trim(gun, s).filter(|n| mine.contains(n)));
        let sounds = shortest(&gun.shot_slots.iter().map(place).collect::<Vec<_>>());
        let slots = gun.shot_slots.iter().enumerate().map(|(i, s)| (s, sounds[i % sounds.len()])).collect();
        Ok(Some(Wanted { gun, sounds, slots, clean: false }))
    }

    /// Picks guns of one card so that their own sounds come out right. All of
    /// them share a slot, but they can have others that the pack left alone.
    fn needed(&self, mut guns: Vec<Wanted<'a>>) -> Result<Vec<Wanted<'a>>> {
        let own: BTreeSet<SoundRef> = guns.iter().flat_map(|w| w.gun.main_shot()).collect();
        let wrong = |some: &mut dyn Iterator<Item = &Wanted>| -> Result<BTreeSet<SoundRef>> {
            let planned = self.plan_of(some.map(Wanted::change).collect())?;
            Ok(own.iter().filter(|s| !self.agrees(s, planned.get(s))).cloned().collect())
        };
        let mut picked: Vec<Wanted> = Vec::new();
        let mut left = wrong(&mut picked.iter())?;
        while !guns.is_empty() {
            let mut best = (0, wrong(&mut picked.iter().chain([&guns[0]]))?);
            for (i, gun) in guns.iter().enumerate().skip(1) {
                let after = wrong(&mut picked.iter().chain([gun]))?;
                if after.len() < best.1.len() {
                    best = (i, after);
                }
            }
            let (best, after) = best;
            // Once everything new is in place, the rest may only join in when
            // that changes nothing.
            let helps = left.iter().any(|s| self.new_at(s).is_some() && !after.contains(s));
            if !helps && !after.is_subset(&left) {
                break;
            }
            picked.push(guns.remove(best));
            left = after;
        }
        Ok(picked)
    }

    /// Which of the changed guns also lost the layers under their shot.
    fn clean(&self, changed: &[&Gun]) -> BTreeSet<String> {
        let silent = |s: &SoundRef| matches!(self.states.get(s), Some(State::Silent(_)));
        let layers = |guns: &[&Gun]| -> Vec<SoundRef> {
            let layers = self.map.clean_layers(guns).into_iter();
            layers.filter(|l| !changed.iter().any(|g| g.shot_slots.contains(l))).collect()
        };
        let kept = |s: &SoundRef| !silent(s) && !matches!(self.states.get(s), Some(State::Any));
        let mut clean: Vec<&Gun> = changed.to_vec();
        clean.retain(|g| {
            let layers = layers(&[*g]);
            layers.iter().any(silent) && !layers.iter().any(kept)
        });
        // Together they can silence more than each of them alone.
        loop {
            let extra: BTreeSet<_> = layers(&clean).into_iter().filter(kept).collect();
            let before = clean.len();
            clean.retain(|g| self.map.all_layers(&[*g]).is_disjoint(&extra));
            if clean.len() == before {
                return clean.into_iter().map(|g| g.id.clone()).collect();
            }
        }
    }

    /// Guns that were only silenced, or made louder or quieter.
    pub(super) fn gun_volumes(&mut self) -> Result<()> {
        for card in self.cards() {
            let own: BTreeSet<_> = card.iter().flat_map(|g| Self::own(g).cloned().chain(g.main_shot())).collect();
            if !own.iter().any(|s| self.states.contains_key(s)) || own.iter().any(|s| self.new_at(s).is_some()) {
                continue;
            }
            let all: BTreeSet<_> = card.iter().flat_map(|g| g.shot_slots.iter().cloned()).chain(own.clone()).collect();
            let silent = |s: &SoundRef| matches!(self.states.get(s), Some(State::Silent(_) | State::Any));
            if all.iter().all(silent) {
                let mute = |g: &&Gun| Change { gun: Some(g.id.clone()), mute: true, ..Default::default() };
                self.try_add(&card[0].id, names(&card), Kind::Guns, Shape::Mute, card.iter().map(mute).collect(), &[])?;
                continue;
            }
            let Some(db) = self.gain_of(own.iter()).filter(|db| own.iter().all(|s| self.is_louder(s, *db))) else {
                continue;
            };
            let mut files: BTreeMap<&str, Vec<SoundRef>> = BTreeMap::new();
            for sound in all.iter().filter(|s| self.states.contains_key(s) && self.is_louder(s, db)) {
                files.entry(&sound.file).or_default().push(sound.clone());
            }
            let shape = Shape::Gain(db);
            let changes = files.iter().map(|(file, only)| slot_change(&slot_name(file), only, &shape)).collect();
            self.try_add(&card[0].id, names(&card), Kind::Guns, shape, changes, &[])?;
        }
        Ok(())
    }
}

/// Puts items in an order where each comes after the ones it has to follow.
/// Where that goes round in a circle, the first one starts.
fn in_order(count: usize, after: impl Fn(usize, usize) -> bool) -> Vec<usize> {
    let mut left: Vec<usize> = (0..count).collect();
    let mut order = Vec::with_capacity(count);
    while !left.is_empty() {
        let ready = left.iter().position(|a| !left.iter().any(|b| a != b && after(*a, *b)));
        order.push(left.remove(ready.unwrap_or(0)));
    }
    order
}

fn names(guns: &[&Gun]) -> String {
    guns.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_what_has_to_follow() {
        assert_eq!(in_order(3, |a, b| (a, b) == (0, 2)), [1, 2, 0]);
        assert_eq!(in_order(2, |_, _| true), [0, 1]);
    }
}
