//! Works out, from the game's own files, which sounds each gun plays.

mod effects;
mod labels;
mod names;
pub mod pick;
mod places;
mod previews;
pub mod rel;
mod scan;
mod stamp;
mod surfaces;
mod takes;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub use scan::scan;
pub use stamp::{fingerprint, FORMAT};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Pistols,
    Smgs,
    Rifles,
    Shotguns,
    Snipers,
    MachineGuns,
    Heavy,
}

/// Whose gun is making the sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    You,
    Others,
}

/// When a sound plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Shot,
    Suppressed,
    /// The far-off part of a shot.
    Report,
    Echo,
    Indoor,
    Reload,
    SlowMotion,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SoundRef {
    /// Lower case, like `weapons_player/ptl_pistol`.
    pub file: String,
    pub id: u32,
}

impl SoundRef {
    /// Whether the sound is in one of the two files a pack replaces.
    pub fn in_pack(&self) -> bool {
        self.file.starts_with("weapons_player/") || self.file.starts_with("resident/")
    }
}

/// One sound of an event as the game would play it, for previews.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Voice {
    pub sound: SoundRef,
    pub side: rel::Side,
    /// The same as `side` in detail, from -1 for all left to 1 for all right.
    /// Some layers are only a little to one side.
    #[serde(default)]
    pub pan: f32,
    /// Total volume change from every level of the tree.
    pub db: f32,
    /// Pitch change in cents.
    pub cents: f32,
    /// Seconds after the event starts.
    pub delay: f32,
    /// Low-pass filter in Hz, when the game sets one.
    pub low_pass: Option<f32>,
    /// High-pass filter in Hz, when the game sets one.
    #[serde(default)]
    pub high_pass: Option<f32>,
    /// Seconds into the recording where it starts.
    #[serde(default)]
    pub start: f32,
    /// Seconds to fade in.
    #[serde(default)]
    pub fade_in: f32,
    /// When the game stops it early, counted from when the sound starts.
    #[serde(default)]
    pub cut: Option<Cut>,
}

/// Where the game cuts a sound short.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cut {
    /// Seconds at full volume.
    pub after: f32,
    /// Seconds to fade out after that.
    pub fade: f32,
}

/// Everything that plays at once for one event, with the random choices made.
pub type Take = Vec<Voice>;

/// A group of sounds that is set as one: body hits, bullet impacts and so on.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Effect {
    /// Name in a pack file, like `effect/body_hits`.
    pub slot: String,
    /// For people, like `Body hits`.
    #[serde(default)]
    pub label: String,
    /// One line on what it covers and what else changes with it.
    #[serde(default)]
    pub about: String,
    /// Where a new sound goes. Only one of them plays at a time.
    pub play: BTreeSet<SoundRef>,
    /// Layers around it that a new sound replaces. Volume changes move these too.
    pub quiet: BTreeSet<SoundRef>,
    /// Slots of other effects that use some of the same sounds.
    #[serde(default)]
    pub linked: Vec<String>,
    /// A few examples of how the game plays it.
    pub takes: Vec<Take>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Gun {
    /// Game name, like `WEAPON_PISTOL`.
    pub id: String,
    pub name: String,
    pub class: Class,
    pub seconds_between_shots: f32,
    pub clip_size: u32,
    pub sounds: BTreeMap<Who, BTreeMap<Role, BTreeSet<SoundRef>>>,
    /// Everything that plays when you fire. Smaller than the `Shot` role, which
    /// can include a generic shot the gun does not use.
    pub fired: BTreeSet<SoundRef>,
    /// The slots a new shot goes in, chosen so it plays once per trigger
    /// pull in each ear. Some are in the shared layers. The rest of [`Gun::main_shot`] has to be silenced.
    pub shot_slots: BTreeSet<SoundRef>,
    /// Slots to turn down, in dB, so both ears are equally loud.
    pub shot_trims: Vec<(SoundRef, f32)>,
    pub shot_fit: pick::Fit,
    /// A few different takes of each event of your gun, for previews.
    pub takes: BTreeMap<Role, Vec<Take>>,
    /// The events that go on for as long as the trigger is held.
    #[serde(default)]
    pub held: BTreeMap<Role, Held>,
}

/// How an event sounds while the trigger is held. The game starts it again and
/// again at a speed of its own, which is not the speed of the bullets: the
/// Assault Rifle fires every 158 ms and is heard every 77.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Held {
    /// Seconds from one start to the next.
    pub every: f32,
    /// The most starts. The echo of a burst has a limit.
    pub most: Option<u32>,
    pub first: Vec<Take>,
    pub later: Vec<Take>,
    /// What plays when the trigger is let go.
    pub end: Vec<Take>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Editable {
    /// Has its own main sound in the pack files.
    Yes,
    /// Only uses sounds from the general weapons file.
    SharedOnly,
    /// The main shot is in a DLC archive, which a pack cannot replace.
    Dlc,
    NoSound,
}

impl Gun {
    pub fn get(&self, who: Who, role: Role) -> impl Iterator<Item = &SoundRef> {
        self.sounds.get(&who).and_then(|r| r.get(&role)).into_iter().flatten()
    }

    pub fn editable(&self) -> Editable {
        let shot: Vec<_> = self.get(Who::You, Role::Shot).collect();
        if shot.iter().any(|s| !s.in_pack()) {
            Editable::Dlc
        } else if shot.iter().any(|s| s.file.starts_with("weapons_player/")) {
            Editable::Yes
        } else if shot.is_empty() {
            Editable::NoSound
        } else {
            Editable::SharedOnly
        }
    }

    /// Every sound in this gun's own files that is part of your shot. Empty unless [`Editable::Yes`].
    pub fn main_shot(&self) -> BTreeSet<SoundRef> {
        if self.editable() != Editable::Yes {
            return BTreeSet::new();
        }
        self.get(Who::You, Role::Shot).filter(|s| s.file.starts_with("weapons_player/")).cloned().collect()
    }
}

/// A step of a reload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReloadPart {
    MagOut,
    MagIn,
    Action,
}

/// One reload step for a class of guns. Guns share these sounds so widely
/// that they cannot be set one gun at a time.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reload {
    pub class: Class,
    pub part: ReloadPart,
    pub sounds: BTreeSet<SoundRef>,
    /// Names of the guns in the class that use it.
    pub guns: Vec<String>,
    pub takes: Vec<Take>,
}

impl Reload {
    /// For messages, like `pistols mag out`.
    pub fn label(&self) -> String {
        self.slot().replacen("reload/", "", 1).replace(['/', '_'], " ").replace("smgs", "SMGs")
    }

    /// Name in a pack file, like `reload/pistols/mag_out`.
    pub fn slot(&self) -> String {
        let part = match self.part {
            ReloadPart::MagOut => "mag_out",
            ReloadPart::MagIn => "mag_in",
            ReloadPart::Action => "action",
        };
        format!("reload/{}/{part}", self.class.key())
    }
}

impl Class {
    /// Its name in pack files.
    pub fn key(self) -> &'static str {
        match self {
            Class::Pistols => "pistols",
            Class::Smgs => "smgs",
            Class::Rifles => "rifles",
            Class::Shotguns => "shotguns",
            Class::Snipers => "snipers",
            Class::MachineGuns => "machine_guns",
            Class::Heavy => "heavy",
        }
    }
}

/// What other players' guns of one class play. Classes share many of these
/// sounds with each other and with the layers under your own shots.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Others {
    pub class: Class,
    /// Each sound, and the share of the class's guns that use it.
    #[serde(with = "pairs")]
    pub sounds: BTreeMap<SoundRef, f32>,
    /// Classes that lose or gain a good part of their sound along with this one.
    pub linked: Vec<Class>,
    pub takes: Vec<Take>,
}

impl Others {
    /// Name in a pack file, like `others/pistols`.
    pub fn slot(&self) -> String {
        format!("others/{}", self.class.key())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GunMap {
    pub guns: Vec<Gun>,
    pub reloads: Vec<Reload>,
    pub others: Vec<Others>,
    pub effects: Vec<Effect>,
    /// Examples of events that are not one gun's: `headshot`, `ragdoll`, a
    /// single step on each surface as `footsteps/concrete`, and `footsteps`
    /// with one step from each of those.
    #[serde(default)]
    pub events: BTreeMap<String, Vec<Take>>,
    /// What each sound in the pack files is, for people.
    #[serde(default, with = "pairs")]
    pub names: BTreeMap<SoundRef, String>,
    /// Every sound in the pack files that the game can play. The files also
    /// hold a few that nothing uses.
    pub used: BTreeSet<SoundRef>,
    /// Shared layers that only play in one ear.
    pub one_sided: BTreeSet<SoundRef>,
}

impl GunMap {
    /// What a sound is, for people, like `Combat Pistol shot`.
    pub fn describe(&self, sound: &SoundRef) -> Option<String> {
        self.names.get(sound).cloned()
    }

    pub fn gun(&self, id: &str) -> Option<&Gun> {
        self.guns.iter().find(|g| g.id.eq_ignore_ascii_case(id) || g.name.eq_ignore_ascii_case(id))
    }

    /// Everything that plays a sound.
    pub fn users<'a>(&'a self, sound: &'a SoundRef) -> impl Iterator<Item = (&'a Gun, Who, Role)> {
        self.guns.iter().flat_map(move |g| {
            g.sounds.iter().flat_map(move |(who, roles)| {
                roles.iter().filter(|(_, s)| s.contains(sound)).map(move |(role, _)| (g, *who, *role))
            })
        })
    }

    /// Other reload steps that share a sound with this one.
    pub fn linked_reloads(&self, reload: &Reload) -> Vec<&Reload> {
        let other = |r: &&Reload| (r.class, r.part) != (reload.class, reload.part);
        self.reloads.iter().filter(other).filter(|r| !r.sounds.is_disjoint(&reload.sounds)).collect()
    }

    /// Other guns whose own shot changes when this gun's does.
    pub fn linked(&self, gun: &Gun) -> Vec<&Gun> {
        let main: BTreeSet<_> = gun.main_shot().union(&gun.shot_slots).cloned().collect();
        self.guns.iter().filter(|g| g.id != gun.id && !g.fired.is_disjoint(&main)).collect()
    }

    /// Guns that share this gun's own shot, not only a layer under it. This was
    /// checked in the game with a pack where each shot says a number.
    pub fn same_shot(&self, gun: &Gun) -> Vec<&Gun> {
        let own = |g: &Gun| -> BTreeSet<SoundRef> {
            g.shot_slots.iter().filter(|s| s.file.starts_with("weapons_player/")).cloned().collect()
        };
        let mine = own(gun);
        self.guns.iter().filter(|g| g.id != gun.id && !own(g).is_disjoint(&mine)).collect()
    }

    /// Extra layers under your shot that can be muted for `guns` without
    /// changing any other gun, or how other players sound.
    pub fn private_layers(&self, guns: &[&Gun]) -> BTreeSet<SoundRef> {
        let ids: BTreeSet<_> = guns.iter().map(|g| &g.id).collect();
        guns.iter()
            .flat_map(|g| {
                let main = g.main_shot();
                SHOT_LAYERS
                    .iter()
                    .flat_map(|r| g.get(Who::You, *r))
                    .filter(move |s| s.file == "resident/weapons" && !main.contains(s))
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .filter(|s| {
                self.users(s).all(|(g, who, role)| {
                    ids.contains(&g.id) && who == Who::You && (SHOT_LAYERS.contains(&role) || role == Role::SlowMotion)
                })
            })
            .collect()
    }

    /// Layers to silence for a clean shot. Left and right halves stay if a gun
    /// outside `guns` needs them, or that gun would play in one ear.
    pub fn clean_layers(&self, guns: &[&Gun]) -> BTreeSet<SoundRef> {
        let mut layers = self.all_layers(guns);
        for g in self.guns.iter().filter(|g| !guns.iter().any(|c| c.id == g.id)) {
            for s in g.fired.iter().filter(|s| self.one_sided.contains(s)) {
                layers.remove(s);
            }
        }
        layers
    }

    /// Every extra layer under your shot, whoever else uses it.
    pub fn all_layers(&self, guns: &[&Gun]) -> BTreeSet<SoundRef> {
        guns.iter()
            .flat_map(|g| SHOT_LAYERS.iter().flat_map(|r| g.get(Who::You, *r)))
            .filter(|s| s.file == "resident/weapons")
            .cloned()
            .collect()
    }
}

/// JSON keys have to be text, so these maps are stored as a list of pairs.
mod pairs {
    use super::*;
    use serde::{de::DeserializeOwned, Deserializer, Serializer};

    pub fn serialize<S: Serializer, V: Serialize>(map: &BTreeMap<SoundRef, V>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(map)
    }

    pub fn deserialize<'de, D: Deserializer<'de>, V: DeserializeOwned>(
        d: D,
    ) -> Result<BTreeMap<SoundRef, V>, D::Error> {
        Ok(Vec::<(SoundRef, V)>::deserialize(d)?.into_iter().collect())
    }
}

const SHOT_LAYERS: [Role; 4] = [Role::Shot, Role::Report, Role::Echo, Role::Indoor];
