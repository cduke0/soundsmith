//! Groups of sounds that belong to one kind of moment: a bullet hitting a
//! body, a shell landing, a car crash.
//!
//! The game's settings say which event each of those plays. A new sound goes in
//! the slots where it plays once per moment, and the layers around it go quiet.

use crate::pick::{Picker, Use};
use crate::places::Places;
use crate::rel::{u32_at, Mode, Node, Play, SoundTree, CLOTHES, MATERIAL, MELEE, VEHICLE_COLLISION, WEAPON};
use crate::scan::Weapons;
use crate::takes::{Cue, Player};
use crate::{surfaces, Effect, Gun, Role, SoundRef, Take};
use gta_audio::name_hash;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};

type Id = (u32, u32);

/// What a bullet plays when it hits a person, by body part.
pub(crate) const BODY_SET: u32 = 0x2F91_D046;
/// Concrete and glass have bullet sounds that breaking things use up to this
/// many times as often. Without them, most walls would keep the old sound.
const BULLET_SHARE: f32 = 2.5;
/// A new sound would lose its start in a slot that fades in for longer than this.
const SLOWEST: f32 = 0.2;
/// Deeper than any real event.
const MAX_DEPTH: usize = 24;
const COLLISION: &str = "resident/collision";
const COLLISIONS: &str = "resident/collisions";
const FISTS: &str = "resident/melee";
const WEAPONS: &str = "resident/weapons";

/// Where each event sits in the game's items. Names in the DLC files tell what
/// they are, like `MACHETE_HIT_BODY` or `Bullet_Impact_Polystyrene_Sign_Master`.
mod at {
    /// Surfaces: single shots, automatic fire and shotguns.
    pub const BULLETS: [usize; 3] = [40, 44, 48];
    /// Surfaces: pistol, rifle and other metal shells, then shotgun shells.
    pub const SHELLS: [usize; 4] = [180, 184, 188, 204];
    /// Melee weapons: the blow, and what the body adds to it.
    pub const BLOW: usize = 12;
    pub const BODY: usize = 16;
    /// Guns: hitting a person with one.
    pub const WHIP: usize = 56;
    pub const GUN_SHELL: usize = 44;
    pub const SUPPRESSED: [usize; 1] = [12];
    pub const REPORT: [usize; 1] = [20];
    /// Normal and with a suppressor.
    pub const ECHO: [usize; 2] = [36, 40];
    pub const INDOOR: [usize; 1] = [100];
    /// Clothes: walking, running, sprinting, in and out of cover, landing, throwing a punch.
    pub const RUSTLE: [usize; 7] = [12, 16, 20, 24, 28, 56, 60];
    /// Vehicles: a bump, a crash, and one vehicle hitting another.
    pub const CRASH: [usize; 3] = [12, 16, 184];
    /// Vehicles: metal bending and parts falling, on top of a crash.
    pub const WRECK: [usize; 2] = [124, 136];
}

pub(crate) struct Finder<'a> {
    pub tree: &'a SoundTree,
    pub places: &'a Places,
    pub player: &'a Player<'a>,
    pub guns: &'a [(&'a Gun, Weapons<'a>)],
    /// Sounds that other slots set, such as new shots and reloads. Each effect adds its own.
    pub taken: BTreeSet<SoundRef>,
}

/// Which sounds of an event may be set.
struct Pool<'a> {
    /// Starts of the names of files a new sound may go in.
    files: &'a [&'a str],
    /// Files with layers that only go quiet.
    layers: &'a [&'a str],
    /// Leave out sounds that are used more for other things than for these events.
    mostly: Option<&'a [u32]>,
    /// How much more is still fine for a new sound: 1 is as often for other things.
    most: f32,
}

struct Text {
    slot: &'static str,
    label: &'static str,
    about: &'static str,
}

impl Finder<'_> {
    pub fn find(&mut self) -> Vec<Effect> {
        let mut out = vec![self.body_hits(), self.melee_hits(), self.bullet_impacts(), self.bullet_whizz()];
        out.extend([self.shell_casings(), self.echo(), self.distance(), self.indoor(), self.suppressed()]);
        out.extend([self.clothing(), self.vehicle_impacts()]);
        let mut out: Vec<Effect> = out.into_iter().flatten().collect();
        for i in 0..out.len() {
            let sounds = |e: &Effect| -> BTreeSet<SoundRef> { e.play.union(&e.quiet).cloned().collect() };
            let mine = sounds(&out[i]);
            let shared = out.iter().filter(|o| o.slot != out[i].slot && !sounds(o).is_disjoint(&mine));
            out[i].linked = shared.map(|o| o.slot.clone()).collect();
        }
        out
    }

    fn body_hits(&mut self) -> Option<Effect> {
        let events = ["torso", "arms", "legs"].map(|part| self.tree.named(BODY_SET, part));
        let events = unique(events.into_iter().flatten());
        let text = Text {
            slot: "effect/body_hits",
            label: "Body hits",
            about: "A bullet hitting someone's body. Headshots and punches share a few of its layers.",
        };
        let takes = self.takes(&text, events.iter().map(|e| vec![*e]));
        self.effect(text, &events, Pool { files: &[COLLISION], layers: &[FISTS], mostly: None, most: 1.0 }, takes)
    }

    fn melee_hits(&mut self) -> Option<Effect> {
        // Plain thuds: fists, kicks and blunt things. Blades and bats have more on
        // top, which stays. The machete is the one blade with only melee sounds.
        let machete = self.places.event(MELEE, name_hash("MELEE_COMBAT_MACHETE"), at::BLOW);
        let plain = |e: &u32| Some(*e) != machete && self.tree.sounds(*e).iter().all(|s| self.sound(*s).file == FISTS);
        let blows: Vec<u32> = self.places.of(MELEE, &[at::BLOW]).into_iter().filter(plain).collect();
        let whips = self.guns.iter().flat_map(|g| &g.1).filter_map(|w| u32_at(w.1, at::WHIP));
        let whips = unique(whips.filter(|e| !self.tree.sounds(*e).is_empty()));
        let bodies = |blow: u32| -> Vec<u32> {
            self.places.items(MELEE, at::BLOW, blow).filter_map(|i| self.places.event(MELEE, i, at::BODY)).collect()
        };
        let text = Text {
            slot: "effect/melee_hits",
            label: "Punches and kicks",
            about: "Hitting someone with your fists, your feet or the back of a gun.",
        };
        let blow = |b: &u32| [Some(*b), bodies(*b).first().copied()].into_iter().flatten().collect();
        let takes = self.takes(&text, blows.iter().map(blow).chain(whips.iter().map(|e| vec![*e])));
        let mut events = [&blows[..], &whips].concat();
        let play = self.slots(&events, &Pool { files: &[FISTS], layers: &[], mostly: None, most: 1.0 }).play;
        events.extend(blows.iter().flat_map(|b| bodies(*b)));
        self.build(text, play, &unique(events), takes, |s| s.file == FISTS)
    }

    fn bullet_impacts(&mut self) -> Option<Effect> {
        let flesh = unique(self.tree.set(BODY_SET).iter().map(|e| e.1));
        let meat: BTreeSet<Id> = flesh.iter().flat_map(|e| self.tree.sounds(*e)).collect();
        // Animals and meat use the layers of a body hit.
        let hard = |e: &u32| self.tree.sounds(*e).iter().all(|s| !meat.contains(s));
        let surfaces = surfaces::words();
        let common = |e: &u32| {
            let items = at::BULLETS.into_iter().flat_map(|at| self.places.items(MATERIAL, at, *e));
            items.into_iter().any(|item| surfaces.contains_key(&item))
        };
        let events = self.places.of(MATERIAL, &at::BULLETS).into_iter().filter(|e| hard(e) && common(e));
        let events: Vec<u32> = events.collect();
        let text = Text {
            slot: "effect/bullet_impacts",
            label: "Bullet impacts",
            about: "Bullets hitting walls, roads, metal, wood, glass and vehicles. Grass, sand and gravel keep \
                    the game's sound, because things that fall on them use it too.",
        };
        let on = ["CONCRETE", "METAL_SOLID_MEDIUM", "WOOD_SOLID_MEDIUM", "CAR_METAL", "GLASS_SHOOT_THROUGH", "TARMAC"];
        let takes = self.takes(&text, on.iter().filter_map(|m| self.surface(m, at::BULLETS[0])).map(|e| vec![e]));
        // Props such as road cones count too when deciding what is a bullet sound.
        let all = self.places.of(MATERIAL, &at::BULLETS);
        let pool = Pool { files: &[COLLISION, COLLISIONS], layers: &[], mostly: Some(&all), most: BULLET_SHARE };
        self.effect(text, &events, pool, takes)
    }

    fn bullet_whizz(&mut self) -> Option<Effect> {
        let events = unique(self.tree.set(name_hash("BULLET_BYS_SOUNDSET")).iter().map(|e| e.1));
        let text = Text {
            slot: "effect/bullet_whizz",
            label: "Bullets flying past",
            about: "The crack and whizz of a bullet that just misses you.",
        };
        let takes = self.takes(&text, events.iter().map(|e| vec![*e]));
        self.effect(text, &events, Pool { files: &[WEAPONS], layers: &[], mostly: None, most: 1.0 }, takes)
    }

    fn shell_casings(&mut self) -> Option<Effect> {
        let events = [self.places.of(MATERIAL, &at::SHELLS), self.places.of(WEAPON, &[at::GUN_SHELL])].concat();
        let text = Text {
            slot: "effect/shell_casings",
            label: "Shell casings",
            about: "Empty shells landing after a shot. A new sound replaces the first bounce, and the others go quiet.",
        };
        let on = [("CONCRETE", 180), ("CONCRETE", 204), ("METAL_SOLID_MEDIUM", 184), ("GRASS", 180)];
        let takes = self.takes(&text, on.iter().filter_map(|(m, at)| self.surface(m, *at)).map(|e| vec![e]));
        let events = unique(events);
        let bounce = events.iter().filter_map(|e| match self.tree.playing(*e) {
            Some((Node::Group(_, bounces), _, Play::InTurn)) => bounces.first().copied(),
            _ => Some(*e),
        });
        let play = self.slots(&unique(bounce), &Pool { files: &[WEAPONS], layers: &[], mostly: None, most: 1.0 }).play;
        self.build(text, play, &events, takes, |s| s.file == WEAPONS)
    }

    fn echo(&mut self) -> Option<Effect> {
        let text = Text {
            slot: "effect/echo",
            label: "Gun echo",
            about: "The echo of your own shots outdoors. Nearly all guns share it.",
        };
        self.gun_part(text, &at::ECHO, Role::Echo)
    }

    fn distance(&mut self) -> Option<Effect> {
        let text = Text {
            slot: "effect/distance",
            label: "Distant gunfire",
            about: "The rumble of a shot from far away. It is also the tail of your own shots.",
        };
        self.gun_part(text, &at::REPORT, Role::Report)
    }

    fn indoor(&mut self) -> Option<Effect> {
        let text = Text {
            slot: "effect/indoor",
            label: "Shots indoors",
            about: "What a room adds to your shots. Nearly all guns share it.",
        };
        self.gun_part(text, &at::INDOOR, Role::Indoor)
    }

    fn suppressed(&mut self) -> Option<Effect> {
        let text = Text {
            slot: "effect/suppressed",
            label: "Suppressed shots",
            about: "Shots with a suppressor. Guns share its layers, and on some rifles the game plays them higher \
                    and thinner.",
        };
        self.gun_part(text, &at::SUPPRESSED, Role::Suppressed)
    }

    fn clothing(&mut self) -> Option<Effect> {
        let events = self.places.of(CLOTHES, &at::RUSTLE);
        let text =
            Text { slot: "effect/clothing", label: "Clothes", about: "Clothes and gear rustling as people move." };
        let pool = Pool { files: &["resident/movement"], layers: &[], mostly: Some(&events), most: 1.0 };
        let slots = self.slots(&events, &pool).play;
        let heard = events.iter().filter(|e| self.tree.sounds(**e).iter().any(|s| slots.contains(&self.sound(*s))));
        let heard: Vec<u32> = heard.copied().collect();
        // Spread out, because neighbours are often the same clothes.
        let some = heard.iter().step_by((heard.len() / 6).max(1)).take(6);
        let takes = self.takes(&text, some.map(|e| vec![*e]));
        self.effect(text, &events, pool, takes)
    }

    fn vehicle_impacts(&mut self) -> Option<Effect> {
        let events = self.places.of(VEHICLE_COLLISION, &at::CRASH);
        let text = Text {
            slot: "effect/vehicle_impacts",
            label: "Vehicle crashes",
            about: "Vehicles hitting things. Big metal objects that fall use some of the same sounds.",
        };
        // The item that most vehicles use has the most common crash.
        let usual = |at: usize| {
            let events = self.places.of(VEHICLE_COLLISION, &[at]);
            events.into_iter().max_by_key(|e| self.places.items(VEHICLE_COLLISION, at, *e).count())
        };
        let [bump, crash, other] = at::CRASH.map(usual);
        let wreck: Vec<u32> = crash.into_iter().chain(at::WRECK.into_iter().filter_map(usual)).collect();
        let options = [bump.into_iter().collect(), wreck, other.into_iter().collect()];
        let takes = self.takes(&text, options.into_iter());
        let files = &[COLLISION, COLLISIONS];
        let play = self.slots(&events, &Pool { files, layers: &[], mostly: None, most: 1.0 }).play;
        let all = [events, self.places.of(VEHICLE_COLLISION, &at::WRECK)].concat();
        self.build(text, play, &all, takes, |s| files.contains(&&s.file[..]))
    }

    /// One part of a gunshot, for all guns together.
    fn gun_part(&mut self, text: Text, fields: &[usize], role: Role) -> Option<Effect> {
        let events = self.places.of(WEAPON, fields);
        let mut classes = BTreeSet::new();
        let guns = self.guns.iter().map(|g| g.0).filter(|g| g.takes.contains_key(&role) && classes.insert(g.class));
        let takes = guns.filter_map(|g| g.takes[&role].first().cloned()).collect();
        let pool = Pool { files: &[WEAPONS, "weapons_player/"], layers: &[], mostly: Some(&events), most: 1.0 };
        self.effect(text, &events, pool, takes)
    }

    /// The event of a surface, by the name the game has for it.
    fn surface(&self, name: &str, at: usize) -> Option<u32> {
        self.places.event(MATERIAL, surfaces::item(name), at)
    }

    /// Takes with one option for each list of events that play together.
    fn takes(&self, text: &Text, options: impl Iterator<Item = Vec<u32>>) -> Vec<Take> {
        let mut seen = BTreeSet::new();
        let options: Vec<Vec<Cue>> = options
            .filter(|o| !o.is_empty() && seen.insert(o.clone()))
            .map(|o| o.into_iter().map(Cue::new).collect())
            .collect();
        self.player.takes(text.slot, &options)
    }

    fn effect(&mut self, text: Text, events: &[u32], pool: Pool, takes: Vec<Take>) -> Option<Effect> {
        let slots = self.slots(events, &pool);
        self.build(text, slots.play, events, takes, |s| slots.quiet.contains(s))
    }

    /// `quiet` tells which of the other sounds of the events to turn off.
    fn build(
        &mut self,
        text: Text,
        play: BTreeSet<SoundRef>,
        events: &[u32],
        takes: Vec<Take>,
        quiet: impl Fn(&SoundRef) -> bool,
    ) -> Option<Effect> {
        let all = events.iter().flat_map(|e| self.tree.sounds(*e)).map(|s| self.sound(s));
        let quiet = all.filter(|s| !play.contains(s) && !self.taken.contains(s) && quiet(s)).collect();
        self.taken.extend(play.iter().cloned());
        let Text { slot, label, about } = text;
        (!play.is_empty()).then(|| Effect {
            slot: slot.into(),
            label: label.into(),
            about: about.into(),
            play,
            quiet,
            linked: vec![],
            takes,
        })
    }

    fn sound(&self, id: Id) -> SoundRef {
        SoundRef { file: (self.player.name)(id.0), id: id.1 }
    }

    /// Chooses slots so that a new sound plays once for each of `events`.
    fn slots(&self, events: &[u32], pool: &Pool) -> Slots {
        let within = |file: &str, files: &[&str]| {
            files.iter().any(|f| if f.ends_with('/') { file.starts_with(f) } else { file == *f })
        };
        let mine = pool.mostly.unwrap_or(events);
        let mut here: HashMap<Id, usize> = HashMap::new();
        for id in mine.iter().flat_map(|e| self.tree.sounds(*e)) {
            *here.entry(id).or_default() += 1;
        }
        let mut fades: HashMap<SoundRef, f32> = HashMap::new();
        for v in events.iter().flat_map(|e| self.player.every(*e)) {
            let fade = fades.entry(v.sound).or_insert(v.fade_in);
            *fade = fade.min(v.fade_in);
        }
        let mut users = HashMap::new();
        let mut quiet = BTreeSet::new();
        for id in events.iter().flat_map(|e| self.tree.sounds(*e)).collect::<BTreeSet<_>>() {
            let sound = self.sound(id);
            let others: BTreeSet<usize> =
                self.places.players(id).filter(|e| !mine.contains(e)).map(|e| e as usize).collect();
            let share = if pool.mostly.is_some() { others.len() as f32 / here[&id] as f32 } else { 0.0 };
            if self.taken.contains(&sound) {
                continue;
            }
            let clear = fades.get(&sound).is_some_and(|f| *f <= SLOWEST);
            if clear && share <= pool.most && within(&sound.file, pool.files) {
                users.insert(id, others);
            }
            if share <= 1.0 && (within(&sound.file, pool.files) || within(&sound.file, pool.layers)) {
                quiet.insert(sound);
            }
        }
        let tree = self.tree.only(events, |id| users.contains_key(&id));
        // Many things have their own copy of the same event. How many shows how common it is.
        let mut each: BTreeMap<u64, (u32, usize)> = BTreeMap::new();
        for e in events {
            each.entry(shape(&tree, *e, 0)).or_insert((*e, 0)).1 += self.places.count(*e).max(1);
        }
        let each: Vec<_> = each.into_values().collect();
        let play = Picker { tree: &tree, usage: &|_| Use::Own, users }.cover(&each);
        let play: BTreeSet<SoundRef> = play.into_iter().map(|id| self.sound(id)).collect();
        Slots { quiet: quiet.difference(&play).cloned().collect(), play }
    }
}

/// Sounds of a group of events, by what a new sound does with them.
struct Slots {
    play: BTreeSet<SoundRef>,
    quiet: BTreeSet<SoundRef>,
}

/// The same number for events that play the same sounds in the same way. Levels
/// are not part of it.
fn shape(tree: &SoundTree, event: u32, depth: usize) -> u64 {
    let hash = |v: &dyn Fn(&mut DefaultHasher)| {
        let mut h = DefaultHasher::new();
        v(&mut h);
        h.finish()
    };
    let inside = |events: &[u32]| -> Vec<u64> {
        events.iter().map(|e| shape(tree, *e, depth + 1)).filter(|s| *s != 0).collect()
    };
    match tree.node(event).filter(|_| depth < MAX_DEPTH) {
        None => 0,
        Some(Node::Simple(container, id, side)) => hash(&|h| (container, id, *side as u8).hash(h)),
        Some(Node::Burst(parts)) => hash(&|h| inside(parts).hash(h)),
        Some(Node::Group(mode, events)) => {
            let mut inside = inside(events);
            inside.sort_unstable();
            if *mode == Mode::OneOf {
                inside.dedup();
            }
            match inside[..] {
                [] => 0,
                [one] => one,
                _ => hash(&|h| (*mode == Mode::OneOf, &inside).hash(h)),
            }
        }
    }
}

/// Sorted and without repeats.
fn unique(events: impl IntoIterator<Item = u32>) -> Vec<u32> {
    events.into_iter().collect::<BTreeSet<_>>().into_iter().collect()
}
