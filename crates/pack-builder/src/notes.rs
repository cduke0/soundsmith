//! Tells the player what happened to the new sounds, by what the pack changes
//! and not by the names of the game's files.

use crate::build::{silenced_instead, Job, Note, NoteKind};
use crate::plan::{guns, Plan};
use crate::{title, PackSpec};
use anyhow::Result;
use gun_map::{Gun, GunMap, SoundRef};
use std::collections::{BTreeMap, BTreeSet};

/// More gun names than this are only counted.
const MOST_NAMES: usize = 8;

/// Some of the sounds a pack changes.
#[derive(Clone, Default)]
struct Which<'a> {
    footsteps: bool,
    /// Like `reload`, to go before "sounds".
    kinds: BTreeSet<String>,
    guns: BTreeSet<&'a str>,
    /// Sounds of the game that the pack turns up or down.
    louder: bool,
}

/// What was done to a sound so that it fits.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Squeezed {
    lowered: bool,
    cut: bool,
}

impl<'a> Which<'a> {
    fn add(&mut self, other: Which<'a>) {
        self.footsteps |= other.footsteps;
        self.louder |= other.louder;
        self.kinds.extend(other.kinds);
        self.guns.extend(other.guns);
    }

    fn is_one_shot(&self) -> bool {
        self.guns.len() == 1 && !self.footsteps && !self.louder && self.kinds.is_empty()
    }

    /// Like `footsteps, reload sounds and shot of SMG`.
    fn text(&self, many: bool) -> String {
        let mut all = Vec::new();
        if self.footsteps {
            all.push("footsteps".to_string());
        }
        if !self.kinds.is_empty() {
            all.push(format!("{} sounds", and(self.kinds.iter().cloned().collect())));
        }
        if !self.guns.is_empty() {
            let mut names: Vec<String> = self.guns.iter().map(|g| g.to_string()).collect();
            if names.len() > MOST_NAMES + 1 {
                let more = names.split_off(MOST_NAMES).len();
                names.push(format!("{more} other guns"));
            }
            all.push(format!("{} of {}", if many || self.guns.len() > 1 { "shots" } else { "shot" }, and(names)));
        }
        let new = if all.is_empty() { "" } else { "new " };
        if self.louder {
            all.push("sounds you turned up or down".to_string());
        }
        format!("{new}{}", and(all))
    }
}

fn and(mut items: Vec<String>) -> String {
    match items.pop() {
        Some(last) if !items.is_empty() => format!("{} and {last}", items.join(", ")),
        last => last.unwrap_or_default(),
    }
}

/// What the change at `at` puts in some places of a file.
fn which<'a>(spec: &PackSpec, map: &'a GunMap, at: usize, places: &[SoundRef]) -> Result<Which<'a>> {
    let change = &spec.changes[at];
    let mut which = Which { louder: change.sounds.is_empty(), ..Default::default() };
    if which.louder {
        return Ok(which);
    }
    let names = |guns: Vec<&'a Gun>, plays: &dyn Fn(&Gun, &SoundRef) -> bool| {
        guns.into_iter().filter(|g| places.iter().any(|s| plays(g, s))).map(|g| g.name.as_str()).collect()
    };
    let Some(slot) = change.slot.as_ref().map(|s| s.to_lowercase()) else {
        which.guns = names(guns(change, map)?, &|g, s| g.shot_slots.contains(s));
        return Ok(which);
    };
    match slot.split('/').next().unwrap_or_default() {
        "footsteps" => which.footsteps = true,
        kind @ ("headshot" | "ragdoll" | "reload") => _ = which.kinds.insert(kind.into()),
        "effect" => {
            let label = map.effects.iter().find(|e| e.slot == slot).map(|e| e.label.clone());
            which.kinds.insert(format!("\"{}\"", label.filter(|l| !l.is_empty()).unwrap_or_else(|| title(&slot))));
        }
        "weapons_player" => which.guns = names(map.guns.iter().collect(), &|g, s| g.fired.contains(s)),
        _ => {}
    }
    if which.guns.is_empty() && which.kinds.is_empty() && !which.footsteps {
        which.kinds.insert(format!("\"{}\"", title(&slot)));
    }
    Ok(which)
}

/// Which sounds are in some of the game's files, like `footsteps and shots of SMG`.
pub(crate) fn sounds_in(files: &[&str], map: &GunMap) -> String {
    let mut which = Which::default();
    for file in files {
        let kinds: &[&str] = match *file {
            "resident/feet_materials" | "resident/feet_resident" => {
                which.footsteps = true;
                continue;
            }
            "resident/collision" => &["headshot", "ragdoll"],
            "resident/weapons" => &["reload", "shared gun"],
            f if f.starts_with("pain/") => &["scream"],
            _ => &[],
        };
        which.kinds.extend(kinds.iter().map(|k| k.to_string()));
        let guns = map.guns.iter().filter(|g| kinds.is_empty() && g.fired.iter().any(|s| s.file == *file));
        let before = which.guns.len();
        which.guns.extend(guns.map(|g| g.name.as_str()));
        if kinds.is_empty() && which.guns.len() == before {
            which.kinds.insert(format!("\"{}\"", title(file)));
        }
    }
    which.text(false).trim_start_matches("new ").to_string()
}

pub(crate) fn notes(spec: &PackSpec, map: &GunMap, jobs: &[Job], plan: Plan) -> Result<Vec<Note>> {
    // Which sounds, by what was done and by length in hundredths of a second.
    let mut squeezed: BTreeMap<Squeezed, BTreeMap<u32, Which>> = BTreeMap::new();
    let (mut loops, mut looping) = (Which::default(), 0);
    for job in jobs {
        let mut found: BTreeMap<usize, (Squeezed, Vec<SoundRef>, Vec<SoundRef>)> = BTreeMap::new();
        for stream in &job.original.awc.streams {
            let Some(action) = job.actions.get(&stream.id) else { continue };
            let place = SoundRef { file: job.name.clone(), id: stream.id };
            let Some(at) = plan.from.get(&place) else { continue };
            let (how, small, silent) = found.entry(*at).or_default();
            if silenced_instead(stream, Some(action)) {
                silent.push(place);
                continue;
            }
            let (lowered, cut) = job.fit.done_to(stream, action)?;
            if lowered || cut {
                how.lowered |= lowered;
                how.cut |= cut;
                small.push(place);
            }
        }
        for (at, (how, small, silent)) in found {
            if !silent.is_empty() {
                loops.add(which(spec, map, at, &silent)?);
                looping += silent.len();
            }
            if !small.is_empty() {
                let length = job.fit.most.filter(|_| how.cut).map_or(0, |m| (m.1 * 100.0).round() as u32);
                squeezed.entry(how).or_default().entry(length).or_default().add(which(spec, map, at, &small)?);
            }
        }
    }

    let mut notes = plan.notes;
    for (how, lengths) in squeezed {
        let lowered = if how.lowered { "stored at 24 kHz" } else { "" };
        let both = if how.lowered && how.cut { " and " } else { "" };
        let seconds = |length: &u32| format!("{:.2} seconds", *length as f32 / 100.0);
        let text = if let (1, Some((length, which))) = (lengths.len(), lengths.first_key_value()) {
            let cut = if how.cut { format!("cut to {}", seconds(length)) } else { String::new() };
            let (are, them) = if which.is_one_shot() { ("is", "it") } else { ("are", "them") };
            let what = which.text(false);
            format!("The {what} {are} {lowered}{both}{cut}, because the game has little room for {them}.")
        } else {
            let one = |(length, which): (&u32, &Which)| {
                format!("{} ({})", which.text(false).trim_start_matches("new "), seconds(length))
            };
            let each = lengths.iter().map(one).collect::<Vec<_>>().join(", ");
            format!("These sounds are {lowered}{both}cut short, because the game has little room for them: {each}.")
        };
        notes.push(Note { kind: NoteKind::Size, text });
    }
    if looping > 0 {
        let what = if looping == 1 { "repeats in a loop, so it is" } else { "repeat in a loop, so they are" };
        let text = format!("{looping} of the {} {what} silenced instead of replaced.", loops.text(true));
        notes.push(Note { kind: NoteKind::Info, text });
    }
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sounds_in_plain_words() {
        let mut which = Which { guns: ["Micro SMG"].into(), ..Default::default() };
        assert!(which.is_one_shot());
        assert_eq!(which.text(false), "new shot of Micro SMG");
        assert_eq!(which.text(true), "new shots of Micro SMG");
        which.add(Which { guns: ["SMG"].into(), ..Default::default() });
        assert_eq!(which.text(false), "new shots of Micro SMG and SMG");
        which.add(Which { footsteps: true, kinds: ["headshot".into(), "ragdoll".into()].into(), ..Default::default() });
        assert_eq!(which.text(false), "new footsteps, headshot and ragdoll sounds and shots of Micro SMG and SMG");
        assert_eq!(Which { louder: true, ..Default::default() }.text(false), "sounds you turned up or down");
        let many = Which { guns: ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"].into(), ..Default::default() };
        assert_eq!(many.text(false), "new shots of a, b, c, d, e, f, g, h and 2 other guns");
    }
}
