//! Sounds made from nothing, and the ready-made packs.

use crate::Studio;
use anyhow::Result;
use gun_map::{Editable, GunMap};
use pack_builder::spec::Change;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sound_forge::{Builtin, Recipe};

#[derive(Deserialize)]
pub struct Random {
    model: String,
    seed: u32,
}

#[derive(Serialize)]
pub struct KitInfo {
    name: &'static str,
    about: &'static str,
    /// Someone's well-known pack, and not one made of built-in sounds.
    popular: bool,
    changes: Vec<Value>,
}

/// The ids of a built-in sound: one, or one for each take of a set.
pub fn builtin_ids(b: &Builtin) -> Vec<String> {
    let id = format!("builtin:{}/{}", b.kind.key(), b.name);
    match b.takes.len() {
        0 | 1 => vec![id],
        n => (1..=n).map(|i| format!("{id}/{i}")).collect(),
    }
}

impl Studio {
    pub(crate) fn forge_random(&self, a: Random) -> Result<Recipe> {
        sound_forge::random(&a.model, a.seed)
    }

    /// Without a game the kits still show, with every sound in them.
    pub(crate) fn kits(&self) -> Vec<KitInfo> {
        let game = self.game().ok();
        let map = game.as_ref().map(|g| &*g.map);
        let popular = popular_sounds::packs().iter().map(|p| KitInfo {
            name: &p.name,
            about: &p.about,
            popular: true,
            changes: p.changes.iter().filter(|c| map.is_none_or(|m| has_place(c, m))).cloned().collect(),
        });
        let own = sound_forge::kits().into_iter().map(|k| KitInfo {
            name: k.name,
            about: k.about,
            popular: false,
            changes: changes(&k.sounds, sound_forge::builtins(), map),
        });
        popular.chain(own).collect()
    }
}

/// Leaves out what this game has no place for.
fn changes(sounds: &[(&str, &str)], builtins: &[Builtin], map: Option<&GunMap>) -> Vec<Value> {
    let change = |(target, name): &(&str, &str)| {
        // Two kinds can share a name, so the target decides between them.
        let named: Vec<_> = builtins.iter().filter(|b| b.name == *name).collect();
        let builtin = named.iter().find(|b| fits(b, target)).or(named.first())?;
        if map.is_some_and(|m| !exists(target, m)) {
            return None;
        }
        let ids = builtin_ids(builtin);
        Some(match target.strip_prefix("class:") {
            Some(class) => json!({ "class": class, "sounds": ids }),
            None if target.starts_with("WEAPON_") => json!({ "gun": target, "sounds": ids }),
            None => json!({ "slot": target, "sounds": ids }),
        })
    };
    sounds.iter().filter_map(change).collect()
}

/// The same question for a finished change.
fn has_place(change: &Value, map: &GunMap) -> bool {
    match (change["gun"].as_str(), change["class"].as_str(), change["slot"].as_str()) {
        (Some(gun), ..) => exists(gun, map),
        (_, Some(class), _) => exists(&format!("class:{class}"), map),
        (.., Some(slot)) => exists(slot, map),
        _ => false,
    }
}

fn fits(b: &Builtin, target: &str) -> bool {
    let kind = b.kind.key();
    match target.split(['/', ':']).next().unwrap_or_default() {
        "headshot" => kind == "headshots",
        "ragdoll" => kind == "ragdoll",
        "footsteps" => kind == "footsteps",
        "reload" => kind == "reloads",
        "effect" => kind == "hits",
        _ => kind == "guns",
    }
}

fn exists(target: &str, map: &GunMap) -> bool {
    if let Some(class) = target.strip_prefix("class:") {
        return map.guns.iter().any(|g| g.class.key() == class && g.editable() == Editable::Yes);
    }
    if target.starts_with("WEAPON_") {
        return map.gun(target).is_some_and(|g| g.editable() == Editable::Yes);
    }
    // Whole files are not looked up here, the builder says if one is missing.
    Change::slot_target(target, &[], map, &|_| Ok(vec![])).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gun_map::{Class, Reload, ReloadPart};
    use sound_engine::Kind;

    fn builtin(kind: Kind, name: &'static str, takes: usize) -> Builtin {
        let recipe = Recipe { model: "x".into(), seed: 1, values: Default::default() };
        Builtin { kind, group: None, name, about: "", takes: vec![recipe; takes] }
    }

    #[test]
    fn kits_become_changes() {
        let all =
            [builtin(Kind::Guns, "Deep", 1), builtin(Kind::Reloads, "Deep", 1), builtin(Kind::Footsteps, "Boots", 3)];
        let map = GunMap {
            reloads: vec![Reload {
                class: Class::Rifles,
                part: ReloadPart::MagIn,
                sounds: Default::default(),
                guns: vec![],
                takes: vec![],
            }],
            ..Default::default()
        };
        let kit = [
            ("reload/rifles/mag_in", "Deep"),
            ("reload/heavy/mag_in", "Deep"),
            ("footsteps", "Boots"),
            ("class:pistols", "Deep"),
            ("headshot", "Missing"),
        ];
        let got = changes(&kit, &all, Some(&map));
        assert_eq!(
            got,
            [
                json!({ "slot": "reload/rifles/mag_in", "sounds": ["builtin:reloads/Deep"] }),
                json!({ "slot": "footsteps", "sounds": ["builtin:footsteps/Boots/1", "builtin:footsteps/Boots/2", "builtin:footsteps/Boots/3"] }),
            ]
        );
        // Without a game, nothing is known to be missing.
        assert_eq!(changes(&kit, &all, None).len(), 4);
        assert_eq!(changes(&kit, &all, None)[3], json!({ "class": "pistols", "sounds": ["builtin:guns/Deep"] }));
    }

    #[test]
    fn every_kit_uses_sounds_that_exist() {
        for k in sound_forge::kits() {
            assert_eq!(changes(&k.sounds, sound_forge::builtins(), None).len(), k.sounds.len(), "{}", k.name);
        }
    }
}
