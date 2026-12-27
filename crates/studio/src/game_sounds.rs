//! The sounds in the player's own game, for listening and for reuse.

use crate::library::{Item, Origin};
use crate::recent::lock;
use crate::Studio;
use anyhow::Result;
use gun_map::{GunMap, SoundRef};
use pack_builder::spec::Change;
use sound_engine::Kind;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// `resident/feet_materials` as the end of a name when nothing better is known.
fn file_words(file: &str) -> String {
    file.rsplit('/').next().unwrap_or(file).replace('_', " ")
}

/// What each sound is for. The slots know best, then the file it is in.
struct Kinds(HashMap<SoundRef, Kind>);

impl Kinds {
    fn new(map: &GunMap) -> Self {
        let mut kinds = HashMap::new();
        let mut add = |sounds: Vec<SoundRef>, kind| {
            for s in sounds {
                kinds.entry(s).or_insert(kind);
            }
        };
        // A sound that several slots share goes to the first one here.
        for (slot, kind) in [("headshot", Kind::Headshots), ("ragdoll", Kind::Ragdoll)] {
            if let Ok(t) = Change::slot_target(slot, &[], map, &|_| Ok(vec![])) {
                add(t.play, kind);
                add(t.quiet, kind);
            }
        }
        for r in &map.reloads {
            add(r.sounds.iter().cloned().collect(), Kind::Reloads);
        }
        for g in &map.guns {
            add(g.sounds.values().flat_map(|roles| roles.values().flatten().cloned()).collect(), Kind::Guns);
        }
        Kinds(kinds)
    }

    fn of(&self, sound: &SoundRef) -> Kind {
        if let Some(kind) = self.0.get(sound) {
            return *kind;
        }
        match sound.file.as_str() {
            "resident/weapons" => Kind::Guns,
            f if f.starts_with("weapons_player/") => Kind::Guns,
            "resident/collision" | "resident/collisions" | "resident/melee" => Kind::Hits,
            f if f.starts_with("resident/feet_") => Kind::Footsteps,
            _ => Kind::Other,
        }
    }
}

/// Numbers the names that are used more than once.
fn number(names: Vec<String>) -> Vec<String> {
    let mut all: HashMap<String, usize> = HashMap::new();
    for n in &names {
        *all.entry(n.clone()).or_default() += 1;
    }
    let several: HashSet<String> = all.into_iter().filter(|(_, n)| *n > 1).map(|(name, _)| name).collect();
    let mut used: HashMap<String, usize> = HashMap::new();
    let numbered = names.into_iter().map(|name| {
        if !several.contains(&name) {
            return name;
        }
        let n = used.entry(name.clone()).or_default();
        *n += 1;
        format!("{name} {n}")
    });
    numbered.collect()
}

impl Studio {
    pub(crate) fn game_sounds(&self) -> Result<Vec<Item>> {
        let all = self.all_game_sounds()?;
        let favourites = self.favourites();
        let fill = |item: &Item| Item {
            traits: self.known_traits(&item.id, None),
            favourite: favourites.contains(&item.id),
            ..item.clone()
        };
        Ok(all.iter().map(fill).collect())
    }

    fn all_game_sounds(&self) -> Result<Arc<Vec<Item>>> {
        let mut kept = lock(&self.game_sounds);
        if let Some(all) = &*kept {
            return Ok(all.clone());
        }
        let game = self.game()?;
        self.unlock_game_sounds()?;
        let keys = game.keys()?;
        let originals = self.sources.originals(&self.originals(&game)?, &keys)?;
        let mut sounds = Vec::new();
        for file in ["weapons_player", "resident"].iter().flat_map(|a| originals.files(a)) {
            sounds.extend(
                originals.file(&file, &keys)?.sounds().into_iter().map(|id| SoundRef { file: file.clone(), id }),
            );
        }
        let kinds = Kinds::new(&game.map);
        let names = sounds.iter().map(|s| game.map.describe(s).unwrap_or_else(|| file_words(&s.file))).collect();
        let items = sounds.iter().zip(number(names)).map(|(s, name)| {
            let id = format!("game:{}/{:08X}", s.file, s.id);
            Item {
                name,
                kind: kinds.of(s),
                group: None,
                source: Origin::Game,
                from: s.file.clone(),
                sounds: vec![id.clone()],
                traits: None,
                favourite: false,
                id,
            }
        });
        Ok(kept.insert(Arc::new(items.collect())).clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_repeated_names_get_a_number() {
        let names = ["Echo", "Pistol shot", "Echo"].map(String::from).to_vec();
        assert_eq!(number(names), ["Echo 1", "Pistol shot", "Echo 2"]);
    }

    #[test]
    fn kinds_come_from_the_slots_first() {
        let kinds = Kinds::new(&GunMap::default());
        let sound = |file: &str, name: &str| SoundRef { file: file.into(), id: gta_audio::sound_id(name) };
        assert_eq!(kinds.of(&sound("resident/collision", "BREAK_4")), Kind::Headshots);
        assert_eq!(kinds.of(&sound("resident/collision", "BODY_5")), Kind::Ragdoll);
        assert_eq!(kinds.of(&sound("resident/collision", "SOMETHING")), Kind::Hits);
        assert_eq!(kinds.of(&sound("resident/feet_materials", "X")), Kind::Footsteps);
        assert_eq!(kinds.of(&sound("weapons_player/ptl_pistol", "X")), Kind::Guns);
        assert_eq!(kinds.of(&sound("resident/weather", "X")), Kind::Other);
    }
}
