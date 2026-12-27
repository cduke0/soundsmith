//! Tells people what each sound in the pack files is.
//!
//! The best answer is the name its makers gave it. For the rest it is what
//! plays the sound: a gun, a surface, a shoe or a car door.

use crate::rel::{u32_at, GameItems, SoundTree, BOAT, CAR, CAR_ENGINE, CLOTHES, DOOR, EXPLOSION, HELICOPTER, MATERIAL};
use crate::rel::{MELEE, PAWS, PLANE, SHOES, TRAILER, TRAIN, VEHICLE_COLLISION, WEAPON, WEATHER};
use crate::{surfaces, Class, Effect, Gun, GunMap, Reload, Role, SoundRef, Who};
use gta_audio::{name_hash, sound_id};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Labels and the names of the sounds they are for.
const NAMED: &str = include_str!("sounds.txt");
/// The section in there with events instead of sounds.
const EVENTS: &str = "events";

/// Labels for the links in the game's items, by type and position. `{}` is the surface.
/// A sound gets the one most of its events have, and the first of those.
const USES: &[(u8, &[usize], &str)] = &[
    (MATERIAL, &[40, 44, 48], "Bullet hitting {}"),
    (MATERIAL, &[180, 184, 188, 204], "Shell landing on {}"),
    (MATERIAL, &[116, 296], "Footstep: {}"),
    (MATERIAL, &[300, 312, 316], "Foot scuff: {}"),
    (MATERIAL, &[56, 60], "Punching or kicking {}"),
    (MATERIAL, &[28, 32, 36], "Breaking: {}"),
    (MATERIAL, &[8, 12, 16], "Hit: {}"),
    (MATERIAL, &[20, 24], "Scrape: {}"),
    (MATERIAL, &[212, 240, 244, 284], "Rolling or falling: {}"),
    (MATERIAL, &[164, 168, 172, 176, 220, 288, 292], "Tires on {}"),
    (MATERIAL, &[320], "Moving on {}"),
    (MATERIAL, &[336], "Vehicle hitting {}"),
    (MATERIAL, &[216], "Rain on {}"),
    (MATERIAL, &[192, 196, 200, 208], "Slow motion shell"),
    (MATERIAL, &[340, 352], "Slow motion body hit"),
    (MELEE, &[4], "Melee swing"),
    (MELEE, &[12, 16, 20, 24, 28, 32, 36, 40], "Melee hit on a body"),
    (MELEE, &[8], "Melee hit"),
    (MELEE, &[44, 60, 68], "Slow motion melee hit"),
    (WEAPON, &[8, 16], "Vehicle weapon shot"),
    (WEAPON, &[12], "Suppressed shot"),
    (WEAPON, &[20], "Distant shot"),
    (WEAPON, &[36, 40], "Gun echo"),
    (WEAPON, &[100], "Indoor shot"),
    (WEAPON, &[104], "Reloading"),
    (WEAPON, &[44], "Shell landing"),
    (WEAPON, &[52], "Hitting something with a gun"),
    (WEAPON, &[56], "Hitting someone with a gun"),
    (WEAPON, &[60, 64, 68, 72, 76, 108, 112, 124], "Handling a gun"),
    (WEAPON, &[92], "Special weapon"),
    (WEAPON, &[136, 144, 148, 152, 156, 160, 208, 212, 216, 220, 224], "Slow motion shot"),
    (SHOES, &[4, 8, 20, 24, 44], "Footstep: shoes"),
    (SHOES, &[12, 28], "Footstep: creaky shoes"),
    (SHOES, &[16, 32], "Footstep: smooth floor"),
    (SHOES, &[36, 40], "Footstep: wet shoes"),
    (SHOES, &[52], "Landing on your feet"),
    (SHOES, &[72, 76], "Climbing a ladder"),
    (SHOES, &[80], "Kick"),
    (CLOTHES, &[8], "Body fall"),
    (CLOTHES, &[44], "Body hit"),
    (CLOTHES, &[12, 16, 20, 24, 28, 56, 60], "Clothes"),
    (VEHICLE_COLLISION, &[12, 16, 32, 184], "Vehicle crash"),
    (VEHICLE_COLLISION, &[20, 188], "Vehicle scraping"),
    (VEHICLE_COLLISION, &[132], "Vehicle glass breaking"),
    (VEHICLE_COLLISION, &[136], "Car parts after a crash"),
    (CAR, &[20], "Car door opening"),
    (CAR, &[24], "Car door closing"),
    (CAR, &[28], "Car trunk opening"),
    (CAR, &[32], "Car trunk closing"),
    (CAR, &[44, 48], "Suspension"),
    (CAR, &[80], "Vehicle landing"),
    (CAR, &[100, 104], "Turn signal"),
    (CAR, &[108], "Handbrake"),
    (CAR, &[128, 144, 148], "Car passing by"),
    (CAR, &[132], "Fire"),
    (CAR, &[160], "Car spoiler moving"),
    (CAR, &[168], "Siren or horn"),
    (CAR, &[208], "Tow truck"),
    (CAR, &[268], "Car roof opening or closing"),
    (CAR, &[272], "Rain on a car"),
    (CAR_ENGINE, &[24, 28, 32, 36, 52], "Engine"),
    (CAR_ENGINE, &[88], "Turbo"),
    (CAR_ENGINE, &[116], "Starting an engine"),
    (CAR_ENGINE, &[120], "Engine turning off"),
    (CAR_ENGINE, &[128, 228], "Exhaust pop"),
    (CAR_ENGINE, &[144, 176, 180], "Gear change"),
    (HELICOPTER, &[260], "Damaged helicopter"),
    (HELICOPTER, &[24, 160, 164, 168, 244, 248, 276, 280, 288], "Helicopter"),
    (PLANE, &[100, 104, 108, 112, 116], "Plane door"),
    (PLANE, &[120], "Starting a plane"),
    (PLANE, &[212, 216], "Plane bomb doors"),
    (PLANE, &[176, 228], "Plane crash"),
    (PLANE, &[16, 180, 200, 204, 208, 240, 264, 268, 324], "Plane"),
    (BOAT, &[56, 132, 140, 244], "Boat on the water"),
    (BOAT, &[88], "Boat horn"),
    (BOAT, &[92, 156], "Starting a boat"),
    (BOAT, &[184, 200, 204, 208, 220], "Boat hitting something"),
    (TRAIN, &[4, 12, 16, 20, 24, 28, 32, 36, 40, 44, 52, 56], "Train"),
    (TRAILER, &[4, 12], "Trailer"),
    (PAWS, &[4, 8], "Footstep: animal"),
    (DOOR, &[4], "Door"),
    (EXPLOSION, &[8, 36], "Explosion"),
    (WEATHER, &[24, 40, 44, 48, 52, 56], "Wind"),
];

/// Labels for the sounds of an effect whose names are not known.
const EFFECTS: &[(&str, &str)] = &[
    ("effect/body_hits", "Body hit"),
    ("effect/melee_hits", "Punch or kick"),
    ("effect/bullet_whizz", "Bullet flying past"),
];

/// Names every sound in `map.used` that something is known about.
pub(crate) fn labels(
    map: &GunMap,
    tree: &SoundTree,
    items: &GameItems,
    file: impl Fn(u32) -> String,
) -> BTreeMap<SoundRef, String> {
    let named = named();
    let mut uses = uses(tree, items, &file);
    for ((section, event), label) in &named {
        if *section == EVENTS {
            for (c, id) in events_in(tree, *event).flat_map(|e| tree.sounds(e)) {
                uses.entry(SoundRef { file: file(c), id }).or_insert(label.to_string());
            }
        }
    }
    let guns = users(map);
    let label = |s: &SoundRef| {
        let name = named.get(&(&s.file[..], s.id)).map(|l| l.to_string());
        let gun = || s.file.contains("weapons").then(|| gun_label(&map.reloads, guns.get(s)?, s)).flatten();
        name.or_else(gun).or_else(|| effect_label(&map.effects, s)).or_else(|| uses.get(s).cloned())
    };
    map.used.iter().filter_map(|s| Some((s.clone(), label(s)?))).collect()
}

/// Labels by section, which is usually a file, and hash.
fn named() -> BTreeMap<(&'static str, u32), &'static str> {
    let mut out = BTreeMap::new();
    let mut file = "";
    for line in NAMED.lines() {
        if let Some(name) = line.strip_prefix('[') {
            file = name.trim_end_matches(']');
        } else if let Some((label, names)) = line.split_once(" = ").filter(|_| !line.starts_with('#')) {
            for name in names.split(' ').flat_map(numbered) {
                let hash = if file == EVENTS { name_hash(&name) } else { sound_id(&name) };
                out.entry((file, hash)).or_insert(label);
            }
        }
    }
    out
}

/// `A_{01-03}` as `A_01`, `A_02` and `A_03`.
fn numbered(name: &str) -> Vec<String> {
    let range = || {
        let (start, rest) = name.split_once('{')?;
        let (range, end) = rest.split_once('}')?;
        let (first, last) = range.split_once('-')?;
        let numbers = first.parse::<u32>().ok()?..=last.parse().ok()?;
        Some(numbers.map(|n| format!("{start}{n:0width$}{end}", width = first.len())).collect())
    };
    range().unwrap_or_else(|| vec![name.to_string()])
}

fn effect_label(effects: &[Effect], sound: &SoundRef) -> Option<String> {
    let label = |slot: &str| EFFECTS.iter().find(|e| e.0 == slot).map(|e| e.1.to_string());
    effects.iter().filter(|e| e.play.contains(sound) || e.quiet.contains(sound)).find_map(|e| label(&e.slot))
}

type Users<'a> = BTreeMap<(Who, Role), Vec<&'a Gun>>;

/// The guns that use each sound, by when.
fn users(map: &GunMap) -> HashMap<&SoundRef, Users<'_>> {
    let mut out: HashMap<&SoundRef, Users> = HashMap::new();
    for gun in &map.guns {
        for (who, role, sounds) in gun.sounds.iter().flat_map(|(w, roles)| roles.iter().map(|(r, s)| (*w, *r, s))) {
            // The general single shot of automatic guns never plays.
            let sounds = if (who, role) == (Who::You, Role::Shot) { &gun.fired } else { sounds };
            for s in sounds {
                out.entry(s).or_default().entry((who, role)).or_default().push(gun);
            }
        }
    }
    out
}

/// What a sound does for the guns that use it.
fn gun_label(reloads: &[Reload], users: &Users, sound: &SoundRef) -> Option<String> {
    let steps: Vec<_> = reloads.iter().filter(|r| r.sounds.contains(sound)).collect();
    if let Some(step) = steps.first() {
        let part = step.slot().rsplit('/').next().unwrap_or("").replace('_', " ");
        let classes = classes(steps.iter().map(|r| r.class));
        return Some(if steps.len() == 1 { format!("{classes} {part}") } else { format!("Gun {part}: {classes}") });
    }
    let (&(who, role), guns) = users.iter().rev().max_by_key(|u| u.1.len())?;
    let own = sound.file.starts_with("weapons_player/");
    let users = if own { gun_names(guns.clone(), sound) } else { classes(guns.iter().map(|g| g.class)) };
    Some(match (who, role) {
        (_, Role::SlowMotion) => "Slow motion shot".into(),
        (_, Role::Reload) => format!("Reloading: {users}"),
        (Who::Others, _) => format!("Other players: {users}"),
        (_, Role::Shot) if own => format!("{users} shot"),
        (_, Role::Shot) => format!("Shot layer: {users}"),
        (_, Role::Suppressed) => format!("Suppressed shot: {users}"),
        (_, Role::Report) => format!("Distant shot: {users}"),
        (_, Role::Echo) => format!("Gun echo: {users}"),
        (_, Role::Indoor) => format!("Indoor shot: {users}"),
    })
}

/// The event itself, or every event of a sound set.
fn events_in(tree: &SoundTree, event: u32) -> impl Iterator<Item = u32> + '_ {
    tree.set(event).iter().map(|e| e.1).chain([event]).filter(|e| tree.node(*e).is_some())
}

/// `Pistol`, `Pistol and Revolver` or `Pistol (+4 guns)`. The guns that have
/// the sound as their main shot come first.
fn gun_names(mut guns: Vec<&Gun>, sound: &SoundRef) -> String {
    guns.sort_by_key(|g| (!g.shot_slots.contains(sound), g.name.len()));
    match &guns[..] {
        [one] => one.name.clone(),
        [one, two] => format!("{} and {}", one.name, two.name),
        [one, rest @ ..] => format!("{} (+{} guns)", one.name, rest.len()),
        [] => String::new(),
    }
}

fn classes(classes: impl Iterator<Item = Class>) -> String {
    let classes: BTreeSet<Class> = classes.collect();
    let names: Vec<&str> = classes
        .iter()
        .map(|c| match c {
            Class::Pistols => "Pistols",
            Class::Smgs => "SMGs",
            Class::Rifles => "Rifles",
            Class::Shotguns => "Shotguns",
            Class::Snipers => "Sniper rifles",
            Class::MachineGuns => "Machine guns",
            Class::Heavy => "Heavy weapons",
        })
        .collect();
    if names.len() > 3 {
        "Many guns".into()
    } else {
        names.join(", ")
    }
}

/// Labels from what plays each sound.
fn uses(tree: &SoundTree, items: &GameItems, file: &impl Fn(u32) -> String) -> HashMap<SoundRef, String> {
    let words = surfaces::words();
    // The surfaces of each event, by row of the table.
    let mut events: HashMap<(usize, u32), BTreeSet<&str>> = HashMap::new();
    for kind in USES.iter().map(|u| u.0).collect::<BTreeSet<_>>() {
        let rows: Vec<_> = USES.iter().enumerate().filter(|(_, u)| u.0 == kind).collect();
        for (item, data) in items.of(kind) {
            let word = words.get(&item);
            for (row, (_, fields, _)) in &rows {
                for event in fields.iter().filter_map(|at| u32_at(data, *at)) {
                    for event in events_in(tree, event) {
                        events.entry((*row, event)).or_default().extend(word);
                    }
                }
            }
        }
    }
    // For every sound, the rows that use it: how often, and with which words.
    type Uses<'a> = BTreeMap<usize, (usize, BTreeSet<&'a str>)>;
    let mut sounds: HashMap<(u32, u32), Uses> = HashMap::new();
    let mut in_pack: HashMap<u32, bool> = HashMap::new();
    for ((row, event), words) in events {
        for sound in tree.sounds(event) {
            // Most of the others are in DLC files.
            if !*in_pack.entry(sound.0).or_insert_with(|| SoundRef { file: file(sound.0), id: 0 }.in_pack()) {
                continue;
            }
            let used = sounds.entry(sound).or_default().entry(row).or_default();
            used.0 += 1;
            used.1.extend(&words);
        }
    }
    let label = |rows: Uses| {
        let (row, (_, words)) = rows.into_iter().rev().max_by_key(|r| r.1 .0)?;
        let words: Vec<&str> = words.into_iter().collect();
        let on = match words.len() {
            0 => "an object".into(),
            1..=3 => words.join(", "),
            _ => "many surfaces".into(),
        };
        Some(USES[row].2.replace("{}", &on))
    };
    sounds.into_iter().filter_map(|((c, id), rows)| Some((SoundRef { file: file(c), id }, label(rows)?))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_list_of_names() {
        assert_eq!(numbered("A_{09-11}_L"), ["A_09_L", "A_10_L", "A_11_L"]);
        assert_eq!(numbered("A.L"), ["A.L"]);
        let named = named();
        assert_eq!(named[&("resident/collision", sound_id("BODY_12"))], "Body fall");
        assert_eq!(named[&("resident/vehicles", sound_id("GRASS_TYRE_BUMP_1"))], "Tire bump: grass");
    }
}
