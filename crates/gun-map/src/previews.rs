//! Takes of everything a pack can change, to hear it without the game.

use crate::effects::BODY_SET;
use crate::pick::fired;
use crate::places::Places;
use crate::rel::{u32_at, Node, Play, SoundTree, MATERIAL, SHOES};
use crate::scan::{Weapons, RELOAD_STEPS};
use crate::takes::{Cue, Part, Player};
use crate::{surfaces, Gun, Held, Others, Reload, Role, SoundRef, Take, Who};
use std::collections::BTreeMap;

/// Where the events of a weapon item are.
const FIRE: usize = 8;
const AUTO: usize = 16;
const SUPPRESSED: usize = 12;
const REPORT: usize = 20;
/// Level of the report in dB, and how many milliseconds it is late.
const REPORT_LEVEL: usize = 24;
const REPORT_DELAY: usize = 28;
const ECHO: usize = 36;
const INDOOR: usize = 100;
const RELOAD: usize = 104;

/// A body falling. People and most clothes play it.
pub(crate) const RAGDOLL: u32 = 0x7FC3_3F57;
/// Shoes with rubber soles. They sound the same on every hard floor.
const TRAINERS: u32 = 0xBE6F_6E26;
const SHOE_WALK: usize = 4;
/// Where a surface has its own steps.
const STEPS: usize = 116;
/// Surfaces with steps, as we and the game call them. On concrete you hear the shoe.
pub(crate) const FLOORS: [(&str, &str); 11] = [
    ("concrete", "CONCRETE"),
    ("grass", "GRASS"),
    ("gravel", "GRAVEL_SMALL"),
    ("wood", "WOOD_SOLID_MEDIUM"),
    ("metal", "METAL_SOLID_MEDIUM"),
    ("dirt", "DIRT_TRACK"),
    ("sand", "SAND_LOOSE"),
    ("mud", "MUD_SOFT"),
    ("water", "WATER"),
    ("carpet", "CARPET_SOLID"),
    ("leaves", "LEAVES"),
];

/// How many ways to play each part of held-down fire are kept.
const STARTS: usize = 6;
const REST: usize = 3;
/// How deep a burst can be inside an event.
const MAX_DEPTH: usize = 8;

pub(crate) struct Previews<'a> {
    pub tree: &'a SoundTree,
    pub player: &'a Player<'a>,
}

impl Previews<'_> {
    pub fn gun(&self, gun: &mut Gun, weapons: &Weapons) {
        let Some(weapon) = weapons.iter().find(|w| w.0 == Who::You).map(|w| w.1) else { return };
        let takes = |what: &str, cues: Vec<Cue>| self.player.takes(&format!("{} {what}", gun.id), &[cues]);
        let mut found = BTreeMap::new();
        if let Some(shot) = self.shot(weapon) {
            found.insert(Role::Shot, takes("shot", vec![Cue::new(shot)]));
            gun.held.extend(self.held(&gun.id, shot).map(|h| (Role::Shot, h)));
        }
        for (role, what, at) in [
            (Role::Suppressed, "suppressed", SUPPRESSED),
            (Role::Report, "report", REPORT),
            (Role::Echo, "echo", ECHO),
            (Role::Indoor, "indoor", INDOOR),
        ] {
            let mut cue = Cue::new(u32_at(weapon, at).unwrap_or(0));
            if role == Role::Report {
                cue.delay = report_delay(weapon);
            }
            let mut cues = vec![cue];
            if let Some(held) = self.held(&format!("{} {what}", gun.id), cue.event) {
                // One pull of the trigger is the first shot and then the end of the burst.
                cues.push(Cue { part: Part::End, delay: held.every, ..cue });
                gun.held.insert(role, held);
            }
            let some = takes(what, cues);
            if !some.is_empty() {
                found.insert(role, some);
            }
        }
        gun.takes = found;
    }

    fn held(&self, seed: &str, event: u32) -> Option<Held> {
        let (every, most) = self.again(event, 0)?;
        let part = |what: &str, part, count| {
            self.player.many(&format!("{seed} {what}"), Cue { part, length: every, ..Cue::new(event) }, count)
        };
        Some(Held {
            every,
            most,
            first: part("held", Part::First, REST),
            later: part("later", Part::Later, STARTS),
            end: part("end", Part::End, REST),
        })
    }

    /// The burst inside an event: its seconds between two starts, and how many
    /// there can be. With several side by side it is the slowest.
    fn again(&self, event: u32, depth: usize) -> Option<(f32, Option<u32>)> {
        let (node, _, play) = self.tree.playing(event).filter(|_| depth < MAX_DEPTH)?;
        match (node, play) {
            (Node::Burst(_), Play::Again { every, most }) => Some((*every, *most)).filter(|b| b.0 > 0.0),
            (Node::Group(_, inside), Play::Only(i)) => self.again(*inside.get(*i)?, depth + 1),
            (Node::Group(_, inside), _) => {
                let all = inside.iter().filter_map(|e| self.again(*e, depth + 1));
                all.reduce(|a, b| if b.0 > a.0 { b } else { a })
            }
            _ => None,
        }
    }

    /// The event of one shot. Automatic guns have a general single shot first,
    /// then their own. The one a gun does not use is empty or silent.
    fn shot(&self, weapon: &[u8]) -> Option<u32> {
        let both = [FIRE, AUTO].map(|at| u32_at(weapon, at).unwrap_or(0));
        fired(self.tree, &both).into_iter().rev().find(|e| !self.player.takes("", &[vec![Cue::new(*e)]]).is_empty())
    }

    /// The step as the gun plays it that has the most of the usual sounds. The
    /// sounds of a few steps are only in the guns of other players.
    pub fn reload(&self, reload: &mut Reload, guns: &[(&Gun, Weapons)]) {
        let steps = RELOAD_STEPS.iter().filter(|s| s.0 == reload.part).flat_map(|s| s.1);
        let steps: Vec<&str> = steps.copied().collect();
        let usual = |event: &u32| self.sounds(*event).iter().filter(|s| reload.sounds.contains(s)).count();
        let mut best: (usize, Vec<Vec<Cue>>) = Default::default();
        for who in [Who::You, Who::Others] {
            let users = guns.iter().filter(|(g, _)| g.class == reload.class && reload.guns.contains(&g.name));
            let weapons = users.flat_map(|(_, weapons)| weapons).filter(|w| w.0 == who);
            for set in weapons.filter_map(|w| u32_at(w.1, RELOAD)) {
                let events: Vec<u32> =
                    steps.iter().filter_map(|s| self.tree.named(set, s)).filter(|e| usual(e) > 0).collect();
                let score = events.iter().map(usual).sum();
                if score > best.0 {
                    best = (score, events.into_iter().map(|e| vec![Cue::new(e)]).collect());
                }
            }
            if best.0 > 0 {
                break;
            }
        }
        reload.takes = self.player.takes(&reload.slot(), &best.1);
    }

    /// A shot of the gun that is most like the others in its class, with the
    /// part of it that carries far.
    pub fn others(&self, others: &mut Others, guns: &[(&Gun, Weapons)]) {
        let shots = |weapons: &Weapons| -> Vec<Vec<Cue>> {
            let theirs = weapons.iter().filter(|w| w.0 == Who::Others);
            let cues = theirs.filter_map(|(_, weapon)| {
                let report = Cue {
                    delay: report_delay(weapon),
                    db: u32_at(weapon, REPORT_LEVEL).map_or(0.0, f32::from_bits),
                    ..Cue::new(u32_at(weapon, REPORT)?)
                };
                Some(vec![Cue::new(self.shot(weapon)?), report])
            });
            cues.collect()
        };
        let usual = |cues: &[Vec<Cue>]| {
            let sounds: Vec<SoundRef> = cues.iter().flatten().flat_map(|c| self.sounds(c.event)).collect();
            let shares: f32 = sounds.iter().filter_map(|s| others.sounds.get(s)).sum();
            shares / sounds.len().max(1) as f32
        };
        let options = guns.iter().filter(|g| g.0.class == others.class).map(|g| shots(&g.1));
        let best = options.map(|cues| (usual(&cues), cues)).reduce(|a, b| if b.0 > a.0 { b } else { a });
        others.takes = self.player.takes(&others.slot(), &best.unwrap_or_default().1);
    }

    fn sounds(&self, event: u32) -> Vec<SoundRef> {
        let sounds = self.tree.sounds(event).into_iter();
        sounds.map(|(c, id)| SoundRef { file: (self.player.name)(c), id }).collect()
    }

    /// Moments that are not part of a gun or an effect.
    pub fn events(&self, places: &Places) -> BTreeMap<String, Vec<Take>> {
        let mut out = BTreeMap::new();
        let mut add = |name: &str, event: Option<u32>| -> Vec<Take> {
            let takes = event.map_or(vec![], |e| self.player.takes(name, &[vec![Cue::new(e)]]));
            if !takes.is_empty() {
                out.insert(name.to_string(), takes.clone());
            }
            takes
        };
        add("headshot", self.tree.named(BODY_SET, "head"));
        add("ragdoll", Some(RAGDOLL));
        let mut steps = Vec::new();
        for (name, surface) in FLOORS {
            let own = places.named(MATERIAL, surfaces::item(surface), STEPS, "walk");
            let event = own.or_else(|| places.event(SHOES, TRAINERS, SHOE_WALK));
            steps.extend(add(&format!("footsteps/{name}"), event).into_iter().take(1));
        }
        if !steps.is_empty() {
            out.insert("footsteps".into(), steps);
        }
        out
    }
}

/// How long after the shot the far part starts, in seconds.
fn report_delay(weapon: &[u8]) -> f32 {
    u32_at(weapon, REPORT_DELAY).unwrap_or(0).min(1000) as f32 / 1000.0
}
