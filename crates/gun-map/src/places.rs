//! Finds where the game's settings start an event: which weapon, surface or
//! piece of clothing it belongs to, and for what.

use crate::rel::{u32_at, GameItems, SoundTree, CLOTHES, MATERIAL, MELEE, MOMENTS, WEAPON};
use gta_audio::name_hash;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// One use of an event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    /// Type and name hash of the item.
    pub kind: u8,
    pub item: u32,
    /// Where in the item the link is, which tells what it is for.
    pub at: usize,
    /// Name hash inside a sound set, when the link goes to one.
    pub entry: Option<u32>,
}

impl Place {
    /// Slow motion plays the same moments with stretched sounds.
    pub fn in_slow_motion(&self) -> bool {
        match (self.kind, self.at) {
            (WEAPON, 136 | 148 | 156 | 208 | 216 | 224) => true,
            (MELEE, 44 | 60 | 68) => true,
            (MATERIAL, 192 | 196 | 200 | 208) => true,
            (CLOTHES, 44) => {
                let names = ["headslowmo", "torsoslowmo", "armsslowmo", "legsslowmo"];
                names.iter().any(|n| self.entry == Some(name_hash(n)))
            }
            _ => false,
        }
    }
}

pub(crate) struct Places {
    events: BTreeMap<u32, Vec<Place>>,
    /// Events that play each sound.
    players: HashMap<(u32, u32), BTreeSet<u32>>,
}

impl Places {
    /// Every link in these items is a name hash at a multiple of four bytes, so
    /// any value there that names an event is one.
    pub fn new(tree: &SoundTree, items: &GameItems) -> Self {
        let mut events: BTreeMap<u32, Vec<Place>> = BTreeMap::new();
        for kind in MOMENTS {
            for (item, data) in items.of(kind) {
                for at in (4..data.len()).step_by(4) {
                    let Some(event) = u32_at(data, at).filter(|e| tree.node(*e).is_some()) else { continue };
                    let place = Place { kind, item, at, entry: None };
                    let inside = tree.set(event);
                    if inside.is_empty() {
                        events.entry(event).or_default().push(place);
                    }
                    for (name, event) in inside {
                        events.entry(*event).or_default().push(Place { entry: Some(*name), ..place });
                    }
                }
            }
        }
        let mut players: HashMap<_, BTreeSet<u32>> = HashMap::new();
        events.retain(|event, places| {
            let sounds = tree.sounds(*event);
            if !places.iter().all(Place::in_slow_motion) {
                sounds.iter().for_each(|s| {
                    players.entry(*s).or_default().insert(*event);
                });
            }
            !sounds.is_empty()
        });
        Places { events, players }
    }

    /// The events in some fields of one type of item, in a fixed order.
    pub fn of(&self, kind: u8, fields: &[usize]) -> Vec<u32> {
        let fits = |p: &Place| p.kind == kind && fields.contains(&p.at);
        self.events.iter().filter(|(_, places)| places.iter().any(fits)).map(|(e, _)| *e).collect()
    }

    /// The event in one field of one item.
    pub fn event(&self, kind: u8, item: u32, at: usize) -> Option<u32> {
        let fits = |p: &Place| (p.kind, p.item, p.at) == (kind, item, at);
        self.events.iter().find(|(_, places)| places.iter().any(fits)).map(|(e, _)| *e)
    }

    /// The event under a name in the sound set of one field.
    pub fn named(&self, kind: u8, item: u32, at: usize, name: &str) -> Option<u32> {
        let place = Place { kind, item, at, entry: Some(name_hash(name)) };
        self.events.iter().find(|(_, places)| places.contains(&place)).map(|(e, _)| *e)
    }

    /// The items that have an event in a field.
    pub fn items(&self, kind: u8, at: usize, event: u32) -> impl Iterator<Item = u32> + '_ {
        let places = self.events.get(&event).into_iter().flatten();
        places.filter(move |p| p.kind == kind && p.at == at).map(|p| p.item)
    }

    /// How many places use an event.
    pub fn count(&self, event: u32) -> usize {
        self.events.get(&event).map_or(0, Vec::len)
    }

    /// Events that play a sound, other than in slow motion.
    pub fn players(&self, sound: (u32, u32)) -> impl Iterator<Item = u32> + '_ {
        self.players.get(&sound).into_iter().flatten().copied()
    }
}
