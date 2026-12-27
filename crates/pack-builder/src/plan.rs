//! Turns the changes in a pack into one action per game sound.

use crate::build::{Note, NoteKind};
use crate::fit::turned_down;
use crate::originals::Originals;
use crate::spec::{is_pain, Change, Source};
use crate::{try_parallel, PackSpec, Sources, PAIN};
use anyhow::{bail, ensure, Context, Result};
use gta_archive::Keys;
use gta_audio::Sound;
use gun_map::{Editable, Gun, GunMap, Others, SoundRef};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// The most samples the new sounds of a pack may have together: half an hour at
/// 48 kHz, as much as all of the game's own. A small file can ask for far more.
const MOST_SAMPLES: usize = 48_000 * 60 * 30;

#[derive(Clone, Debug)]
pub enum Action {
    Play(Arc<Sound>),
    /// The game's own sound, louder or quieter by this many dB.
    Gain(f32),
    Mute,
}

#[derive(Default)]
pub struct Plan {
    pub actions: BTreeMap<SoundRef, Action>,
    /// Which change of the pack an action comes from, by its place in the list.
    pub from: BTreeMap<SoundRef, usize>,
    /// Things the user should know, in plain words.
    pub notes: Vec<Note>,
    /// The pack changes `PAIN.rpf`, but there is no original of it to change.
    pub missing_pain: bool,
}

/// Decides which change gets a sound that several want. The first one wins,
/// and among equals the last change in the pack.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Shot,
    /// Headshots, ragdoll and footsteps.
    Hit,
    Reload,
    /// The rest of a gun's own sounds, and the layers a clean shot removes.
    UnderShot,
    Effect,
    /// The layers of an effect that is turned up, down or off. Another effect
    /// can have a new sound there.
    EffectLayer,
    /// Sounds picked one by one with `only`.
    Picked,
    /// Layers around a new sound that it replaces.
    Around,
    Others,
    File,
}

/// Each with the change it comes from, if that is a single one.
type Wishes = BTreeMap<Rank, Vec<(SoundRef, Action, Option<usize>)>>;

impl Plan {
    /// Gives sounds to the wishes of one rank, unless they are already taken.
    fn settle(&mut self, wishes: &mut Wishes, rank: Rank) {
        for (sound, action, from) in wishes.remove(&rank).into_iter().flatten().rev() {
            if self.actions.contains_key(&sound) {
                continue;
            }
            if let Some(from) = from {
                self.from.insert(sound.clone(), from);
            }
            self.actions.insert(sound, action);
        }
    }

    fn note(&mut self, kind: NoteKind, text: String) {
        self.notes.push(Note { kind, text });
    }
}

/// The sounds of a pack, by [`key`].
pub type Loaded = HashMap<String, Arc<Sound>>;

pub fn plan(spec: &PackSpec, map: &GunMap, originals: &Originals, keys: &Keys, sources: &Sources) -> Result<Plan> {
    plan_with(spec, map, originals, keys, &load(spec, sources, MOST_SAMPLES)?)
}

pub fn plan_with(spec: &PackSpec, map: &GunMap, originals: &Originals, keys: &Keys, loaded: &Loaded) -> Result<Plan> {
    let mut plan = Plan::default();
    let mut wishes = Wishes::new();
    let every = |file: &str| Ok(originals.file(file, keys)?.sounds());
    // Slots to silence because of a gun change. A sound placed there wins.
    let mut quiet = BTreeSet::new();
    let mut changed: BTreeMap<&str, &Gun> = BTreeMap::new();
    let mut clean: Vec<&Gun> = Vec::new();
    let mut others: Vec<(&Others, Action, usize)> = Vec::new();
    let mut trimmed: HashMap<(*const Sound, u32), Arc<Sound>> = HashMap::new();

    for (at, change) in spec.changes.iter().enumerate() {
        let sounds: Vec<&Arc<Sound>> = change.sounds.iter().map(|s| &loaded[&key(s)]).collect();
        let action = |i: usize| match (change.gain_db, sounds.len()) {
            (Some(db), _) => Action::Gain(db),
            (_, 0) => Action::Mute,
            (_, n) => Action::Play(sounds[i % n].clone()),
        };
        if let Some(slot) = &change.slot {
            if is_pain(slot) {
                plan.missing_pain |= !originals.has(PAIN);
                for file in originals.files(PAIN) {
                    let all =
                        every(&file)?.into_iter().map(|id| (SoundRef { file: file.clone(), id }, action(0), Some(at)));
                    wishes.entry(Rank::File).or_default().extend(all);
                }
                continue;
            }
            if let Some(o) = map.others.iter().find(|o| change.only.is_empty() && o.slot().eq_ignore_ascii_case(slot)) {
                others.retain(|(old, ..)| old.class != o.class);
                others.push((o, action(0), at));
                continue;
            }
            let target = Change::slot_target(slot, &change.only, map, &every)?;
            ensure!(
                sounds.is_empty() || !target.play.is_empty(),
                "{}: this can only be turned up, down or off",
                change.label()
            );
            let rank = rank_of(change);
            let around = if rank == Rank::Effect && sounds.is_empty() { Rank::EffectLayer } else { Rank::Around };
            let layer = || if sounds.is_empty() { action(0) } else { Action::Mute };
            let layers = target.quiet.into_iter().map(|s| (s, layer(), Some(at)));
            wishes.entry(around).or_default().extend(layers);
            wishes
                .entry(rank)
                .or_default()
                .extend(target.play.into_iter().enumerate().map(|(i, s)| (s, action(i), Some(at))));
            continue;
        }
        for gun in guns(change, map)? {
            for (i, slot) in gun.shot_slots.iter().enumerate() {
                let trim = gun.shot_trims.iter().find(|t| t.0 == *slot).map(|t| t.1);
                let action = match (action(i), trim) {
                    (Action::Play(sound), Some(db)) => Action::Play(
                        trimmed
                            .entry((Arc::as_ptr(&sound), db.to_bits()))
                            .or_insert_with(|| Arc::new(turned_down(&sound, db)))
                            .clone(),
                    ),
                    (action, _) => action,
                };
                wishes.entry(Rank::Shot).or_default().push((slot.clone(), action, Some(at)));
            }
            quiet.extend(gun.main_shot().into_iter().filter(|s| !gun.shot_slots.contains(s)));
            changed.insert(&gun.id, gun);
            if change.clean_shot {
                clean.push(gun);
            }
        }
    }

    for rank in [Rank::Shot, Rank::Hit, Rank::Reload] {
        plan.settle(&mut wishes, rank);
    }
    note_shared_reloads(&mut plan, spec, map, &every)?;

    // Never silence a slot that an unchanged gun needs for its own shot.
    let mut kept_for = BTreeSet::new();
    for slot in quiet {
        let needed: Vec<_> = map
            .guns
            .iter()
            .filter(|g| !changed.contains_key(g.id.as_str()) && g.shot_slots.contains(&slot))
            .map(|g| g.name.as_str())
            .collect();
        if needed.is_empty() {
            wishes.entry(Rank::UnderShot).or_default().push((slot, Action::Mute, None));
        } else if !plan.actions.contains_key(&slot) {
            kept_for.extend(needed);
        }
    }
    if !kept_for.is_empty() {
        let text =
            format!("Some original sound stays under your new shots, because these guns need it: {}.", join(kept_for));
        plan.note(NoteKind::Info, text);
    }
    plan.settle(&mut wishes, Rank::UnderShot);
    note_guns(&mut plan, map, &changed);

    if !clean.is_empty() {
        let layers = map.clean_layers(&clean);
        let others = map
            .guns
            .iter()
            .filter(|g| !clean.iter().any(|c| c.id == g.id))
            .filter(|g| g.sounds.values().flat_map(|r| r.values()).any(|s| !s.is_disjoint(&layers)))
            .count();
        let text = format!(
            "Clean shot silences {} shared layers. {others} other guns lose some of their sound, and so do other players' guns.",
            layers.len()
        );
        plan.note(NoteKind::Shared, text);
        wishes.entry(Rank::UnderShot).or_default().extend(layers.into_iter().map(|l| (l, Action::Mute, None)));
        plan.settle(&mut wishes, Rank::UnderShot);
    }

    // Where classes share a sound, the one that uses it most decides.
    let mut deciding: BTreeMap<&SoundRef, (f32, &Action, usize)> = BTreeMap::new();
    for (o, action, at) in &others {
        for (sound, share) in &o.sounds {
            if deciding.get(sound).is_none_or(|d| *share > d.0) {
                deciding.insert(sound, (*share, action, *at));
            }
        }
    }
    let decided = deciding.into_iter().map(|(s, (_, action, at))| (s.clone(), action.clone(), Some(at)));
    // Those picked with `only` are there already. They stay last, so they win.
    wishes.entry(Rank::Others).or_default().splice(0..0, decided);
    for rank in [Rank::Effect, Rank::EffectLayer, Rank::Picked, Rank::Around, Rank::Others, Rank::File] {
        plan.settle(&mut wishes, rank);
    }
    debug_assert!(wishes.is_empty());
    note_headshots(&mut plan, spec, map);
    // Leaving a sound as it is also counts: it keeps a wider change away.
    plan.actions.retain(|_, a| !matches!(a, Action::Gain(db) if *db == 0.0));
    Ok(plan)
}

fn rank_of(change: &Change) -> Rank {
    let slot = change.slot.as_deref().unwrap_or_default().to_lowercase();
    match slot.split('/').next().unwrap_or_default() {
        "headshot" | "ragdoll" | "footsteps" => Rank::Hit,
        "reload" => Rank::Reload,
        "effect" => Rank::Effect,
        "others" => Rank::Others,
        _ if change.only.is_empty() => Rank::File,
        _ => Rank::Picked,
    }
}

/// Two sources with the same key sound the same.
pub fn key(source: &Source) -> String {
    serde_json::to_string(source).unwrap_or_default()
}

/// Loads every sound of a pack, each one once. `most` is how many samples they
/// may have together.
fn load(spec: &PackSpec, sources: &Sources, most: usize) -> Result<Loaded> {
    let mut all: BTreeMap<String, (&Change, &Source)> = BTreeMap::new();
    for change in &spec.changes {
        for source in &change.sounds {
            all.entry(key(source)).or_insert((change, source));
        }
    }
    let all: Vec<_> = all.into_iter().collect();
    let used = AtomicUsize::new(0);
    let fits = |more: usize| {
        ensure!(
            used.fetch_add(more, Ordering::Relaxed) + more <= most,
            "the new sounds of this pack are over half an hour long together, which is more than the game has room \
             for. Use fewer or shorter ones"
        );
        Ok(())
    };
    let make = |(key, (change, source)): &(String, (&Change, &Source))| {
        // Nothing more is made once it is too much.
        fits(0)?;
        let clip = sources.for_pack(source, &spec.folder).with_context(|| change.label())?;
        fits(clip.samples.len())?;
        Ok((key.clone(), Arc::new(clip.to_sound())))
    };
    // After an edit most of them are ready, and those are faster without threads.
    let (ready, new): (Vec<_>, Vec<_>) = all.into_iter().partition(|(_, (_, s))| sources.ready(s, &spec.folder));
    let mut sounds = ready.iter().map(make).collect::<Result<Loaded>>()?;
    sounds.extend(try_parallel(&new, make)?);
    Ok(sounds)
}

fn note_shared_reloads(
    plan: &mut Plan,
    spec: &PackSpec,
    map: &GunMap,
    every: &dyn Fn(&str) -> Result<Vec<u32>>,
) -> Result<()> {
    let slots: Vec<&String> = spec.changes.iter().filter_map(|c| c.slot.as_ref()).collect();
    let mut set = BTreeSet::new();
    for slot in slots.iter().filter(|s| s.to_lowercase().starts_with("reload/")) {
        set.extend(Change::slot_target(slot, &[], map, every)?.play);
    }
    let also: BTreeSet<_> = map
        .reloads
        .iter()
        .filter(|r| !r.sounds.is_disjoint(&set) && !slots.iter().any(|s| s.eq_ignore_ascii_case(&r.slot())))
        .map(|r| r.label())
        .collect();
    if !also.is_empty() {
        let also: Vec<_> = also.into_iter().collect();
        plan.note(
            NoteKind::Shared,
            format!("These reload sounds are shared, so they change too: {}.", also.join(", ")),
        );
    }
    Ok(())
}

/// The game plays a body hit under every headshot, so a new one is heard there too.
fn note_headshots(plan: &mut Plan, spec: &PackSpec, map: &GunMap) {
    let slot = |c: &&Change, name: &str| c.slot.as_ref().is_some_and(|s| s.eq_ignore_ascii_case(name));
    let new = spec.changes.iter().rfind(|c| slot(c, "effect/body_hits")).is_some_and(|c| !c.sounds.is_empty());
    let hits = map.effects.iter().find(|e| e.slot == "effect/body_hits");
    let mut headshots = map.events.get("headshot").into_iter().flatten().flatten();
    if new
        && spec.changes.iter().any(|c| slot(&c, "headshot"))
        && headshots.any(|v| hits.is_some_and(|h| h.play.contains(&v.sound)))
    {
        let text =
            "The game also plays a body hit with every headshot, so your new body hits are heard under your headshots.";
        plan.note(NoteKind::Shared, text.into());
    }
}

/// What the game's way of sharing sounds between guns does to the new shots.
fn note_guns(plan: &mut Plan, map: &GunMap, changed: &BTreeMap<&str, &Gun>) {
    let names = |wanted: &dyn Fn(&Gun) -> bool| -> BTreeSet<&str> {
        changed.values().filter(|g| wanted(g)).map(|g| g.name.as_str()).collect()
    };
    let also: BTreeSet<_> = changed
        .values()
        .flat_map(|g| map.linked(g))
        .filter(|l| !changed.contains_key(l.id.as_str()))
        .filter(|l| l.fired.iter().any(|s| plan.actions.contains_key(s)))
        .map(|l| l.name.as_str())
        .collect();
    let end = names(&|g| g.shot_fit.plays_at_end);
    // Two changed guns can share a slot in a way no choice of slots avoids.
    let mixed = names(&|g| {
        let mut extra = g.fired.difference(&g.shot_slots);
        extra.any(|s| matches!(plan.actions.get(s), Some(Action::Play(_))))
    });
    let half = names(&|g| g.shot_fit.one_ear);
    for (kind, text, names) in [
        (NoteKind::Shared, "These guns share a sound, so they change too", also),
        (NoteKind::Info, "The game may play the shot once more when a burst ends", end),
        (
            NoteKind::Info,
            "Part of another gun's new shot also plays on these, so they may sound louder or mixed",
            mixed,
        ),
        (NoteKind::Info, "The game only plays these in one ear", half),
    ] {
        if !names.is_empty() {
            plan.note(kind, format!("{text}: {}.", join(names)));
        }
    }
}

pub(crate) fn guns<'a>(change: &Change, map: &'a GunMap) -> Result<Vec<&'a Gun>> {
    if let Some(name) = &change.gun {
        let gun = map.gun(name).with_context(|| format!("there is no gun called \"{name}\""))?;
        match gun.editable() {
            Editable::Yes => return Ok(vec![gun]),
            Editable::Dlc => bail!("{}: its shot is in a DLC file that a sound pack cannot replace", gun.name),
            Editable::SharedOnly => bail!("{}: it only uses sounds shared by many guns", gun.name),
            Editable::NoSound => bail!("{}: no shot sound was found for it", gun.name),
        }
    }
    let class = change.class.context("a change has no target")?;
    let found: Vec<_> = map.guns.iter().filter(|g| g.class == class && g.editable() == Editable::Yes).collect();
    ensure!(!found.is_empty(), "no {class:?} can be changed");
    Ok(found)
}

fn join(names: BTreeSet<&str>) -> String {
    names.into_iter().collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use sound_engine::Clip;
    use std::path::Path;

    #[test]
    fn all_sounds_together_have_a_limit() {
        let sources = Sources::new(Path::new(""));
        sources.serve("t:", Box::new(|n| Ok(Clip { rate: 48_000, samples: vec![0.1; n.parse()?] })));
        let spec = |sounds: &str| {
            let text = format!(r#"{{"name": "x", "changes": [{{"slot": "headshot", "sounds": [{sounds}]}}]}}"#);
            PackSpec::parse(&text, Path::new("")).unwrap()
        };
        // The same sound twice is only there once.
        let small = spec(r#""t:600", "t:600", "t:400""#);
        for _ in 0..2 {
            assert_eq!(load(&small, &sources, 1000).unwrap().len(), 2);
        }
        for most in [999, 599] {
            let e = load(&small, &sources, most).unwrap_err().to_string();
            assert!(e.contains("over half an hour long together"), "{e}");
        }
    }
}
