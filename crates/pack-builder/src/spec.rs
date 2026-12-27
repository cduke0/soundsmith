//! The `pack.json` description of a sound pack.

use anyhow::{bail, ensure, Context, Result};
use gta_audio::sound_id;
use gun_map::{Class, GunMap, SoundRef};
use serde::de::value::MapAccessDeserializer;
use serde::de::{Error, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use sound_engine::Edit;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackSpec {
    pub name: String,
    #[serde(default)]
    pub changes: Vec<Change>,
    /// Folder that sound paths are relative to. Set when loading.
    #[serde(skip)]
    pub folder: PathBuf,
}

/// Version of the pack file. Only `.soundpack` files say it so far.
pub(crate) const FORMAT: u32 = 1;

/// How a pack is written in a file.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PackFile {
    #[serde(default)]
    pub format: u32,
    pub name: String,
    #[serde(default)]
    pub changes: Vec<Change>,
}

/// One change. Exactly one of `gun`, `class` and `slot` says what it is for.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Change {
    /// Name such as `Combat Pistol` or `WEAPON_COMBATPISTOL`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gun: Option<String>,
    /// Every gun of a kind, such as `pistols`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<Class>,
    /// `headshot`, `ragdoll`, `footsteps`, `reload/<class>/<mag_out|mag_in|action>`,
    /// `effect/<name>` for the groups in [`GunMap::effects`],
    /// `others/<class>` for other players' guns (`mute` or `gain_db` only),
    /// `ARCHIVE/file` such as `RESIDENT/weapons`,
    /// or `PAIN` for every scream and groan (`mute` or `gain_db` only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    /// Limits a `slot` to these sounds: names, or ids like `0x108FBF4A`. In a
    /// whole file, these win over changes to the file itself.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<String>,
    /// Several sounds are spread across the slots in turn.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sounds: Vec<Source>,
    #[serde(skip_serializing_if = "is_off")]
    pub mute: bool,
    /// Keeps the game's own sounds but makes a `slot` louder or quieter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gain_db: Option<f32>,
    /// Also silences the vanilla layers under a gun's shot. Nearly all guns
    /// share those layers, so other guns lose them too.
    #[serde(skip_serializing_if = "is_off")]
    pub clean_shot: bool,
}

fn is_off(on: &bool) -> bool {
    !on
}

/// A sound, alone, with edits, or made of several layers. `file` is one of:
///
/// - a path, relative to the pack file or complete
/// - `builtin:guns/Name`, or `builtin:footsteps/Name/2` for one take of a set
/// - `popular:guns/Name`, the same for sounds out of well-known packs
/// - `forge:{...}`, a [`sound_forge::Recipe`] as JSON
/// - `game:resident/weapons/108FBF4A`, a sound out of the player's own game
/// - `my:headshots/Coin.wav`, a file in the player's library
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Source {
    File(String),
    Edited {
        file: String,
        edit: Edit,
    },
    Layered {
        layers: Vec<Layer>,
        /// Applied to the finished mix.
        edit: Edit,
    },
}

/// Written out by hand, because the usual way only says that nothing fits. This
/// way a misspelt word is named, also one inside an `edit`.
impl<'de> Deserialize<'de> for Source {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Written {
            file: Option<String>,
            layers: Option<Vec<Layer>>,
            #[serde(default)]
            edit: Edit,
        }

        struct Either;
        impl<'de> Visitor<'de> for Either {
            type Value = Source;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a sound id, or a sound with `file` or `layers`")
            }
            fn visit_str<E: Error>(self, id: &str) -> Result<Source, E> {
                Ok(Source::File(id.to_string()))
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Source, A::Error> {
                let written = Written::deserialize(MapAccessDeserializer::new(map))?;
                match (written.file, written.layers) {
                    (Some(file), None) => Ok(Source::Edited { file, edit: written.edit }),
                    (None, Some(layers)) => Ok(Source::Layered { layers, edit: written.edit }),
                    _ => Err(A::Error::custom("a sound needs either `file` or `layers`")),
                }
            }
        }
        from.deserialize_any(Either)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub file: String,
    #[serde(default)]
    pub edit: Edit,
    /// Seconds after the sound starts.
    #[serde(default)]
    pub at: f32,
}

impl Source {
    /// The sounds it is made of.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        let (one, layers) = match self {
            Source::File(file) | Source::Edited { file, .. } => (Some(file), &[][..]),
            Source::Layered { layers, .. } => (None, &layers[..]),
        };
        one.into_iter().chain(layers.iter().map(|l| &l.file)).map(String::as_str)
    }

    pub(crate) fn ids_mut(&mut self) -> impl Iterator<Item = &mut String> {
        let (one, layers) = match self {
            Source::File(file) | Source::Edited { file, .. } => (Some(file), &mut [][..]),
            Source::Layered { layers, .. } => (None, &mut layers[..]),
        };
        one.into_iter().chain(layers.iter_mut().map(|l| &mut l.file))
    }
}

/// The game sounds behind a slot.
#[derive(Debug, Default, PartialEq)]
pub struct SlotTarget {
    /// Where a new sound goes. Only one of them plays at a time.
    pub play: Vec<SoundRef>,
    /// Layers around it that a new sound replaces, so they go silent.
    pub quiet: Vec<SoundRef>,
}

/// The sounds that play when a bullet hits a head: `head` in the sound set all
/// clothing uses for bullets (`2F91D046`). The other `BREAK` sounds are bones
/// breaking in fights. They are silenced with these because the file has a
/// size limit, and that leaves room for longer headshots.
const HEADSHOTS: [u32; 3] = [4, 8, 11];
/// All the `BREAK` sounds, which finished packs usually fill.
pub(crate) const HEADSHOT_SLOTS: std::ops::RangeInclusive<u32> = 1..=11;

/// Bodies landing on something. These are `BODY_5` to `BODY_13` in the event
/// `7FC33F57`, which body and clothing materials use. Sound packs also fill
/// `BODY_4`, so it is included.
const RAGDOLL: std::ops::RangeInclusive<u32> = 4..=13;

impl PackSpec {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| format!("could not read {}", path.display()))?;
        Self::parse(&text, path.parent().unwrap_or(Path::new("")))
            .with_context(|| format!("{} is not a valid pack file", path.display()))
    }

    /// `folder` is what sound paths are relative to.
    pub fn parse(text: &str, folder: &Path) -> Result<Self> {
        #[derive(Deserialize)]
        struct Version {
            #[serde(default)]
            format: u32,
        }
        // Some editors put an invisible mark at the start.
        let text = text.trim_start_matches('\u{feff}');
        // Look at this first: a newer file can have parts this version does not know.
        let version: Version = serde_json::from_str(text)?;
        ensure!(
            version.format <= FORMAT,
            "this pack was made with a newer version of the app. Update the app to open it"
        );
        let file: PackFile = serde_json::from_str(text)?;
        for c in &file.changes {
            c.check()?;
        }
        Ok(PackSpec { name: file.name, changes: file.changes, folder: folder.to_path_buf() })
    }
}

impl PackSpec {
    /// The game files this pack needs a backup of: both sound archives, and
    /// `PAIN.rpf` if it changes screams.
    pub fn archives(&self) -> Vec<&'static str> {
        let pain = self.changes.iter().any(|c| c.slot.as_deref().is_some_and(is_pain));
        crate::MANAGED.into_iter().filter(|n| *n != crate::PAIN || pain).collect()
    }
}

/// Whether a slot is in `PAIN.rpf`.
pub(crate) fn is_pain(slot: &str) -> bool {
    slot.eq_ignore_ascii_case("pain")
}

impl Change {
    /// For messages.
    pub fn label(&self) -> String {
        match (&self.gun, &self.class, &self.slot) {
            (Some(g), ..) => g.clone(),
            (_, Some(c), _) => format!("all {c:?}"),
            (_, _, Some(s)) => s.clone(),
            _ => "a change".into(),
        }
    }

    fn check(&self) -> Result<()> {
        let targets = self.gun.is_some() as u8 + self.class.is_some() as u8 + self.slot.is_some() as u8;
        ensure!(targets == 1, "each change needs exactly one of gun, class or slot");
        let label = self.label();
        let kinds = !self.sounds.is_empty() as u8 + self.mute as u8 + self.gain_db.is_some() as u8;
        ensure!(kinds == 1, "{label} needs exactly one of sounds, mute or gain_db");
        if let Some(db) = self.gain_db {
            ensure!(self.slot.is_some(), "{label}: `gain_db` needs a slot");
            ensure!((-60.0..=24.0).contains(&db), "{label}: `gain_db` must be between -60 and 24");
        }
        let others = self.slot.as_ref().is_some_and(|s| s.to_lowercase().starts_with("others/"));
        ensure!(!others || self.sounds.is_empty(), "{label}: other players' guns can only be turned up, down or off");
        let pain = self.slot.as_deref().is_some_and(is_pain);
        ensure!(!pain || self.sounds.is_empty(), "{label}: screams can only be turned up, down or off");
        ensure!(!pain || self.only.is_empty(), "{label}: screams can only be changed all at once");
        ensure!(self.only.is_empty() || self.slot.is_some(), "{label}: `only` needs a slot");
        ensure!(!self.clean_shot || self.slot.is_none(), "{label}: `clean_shot` is only for guns");
        Ok(())
    }

    /// `every` lists the sounds in a file.
    pub fn slot_target(
        slot: &str,
        only: &[String],
        map: &GunMap,
        every: &dyn Fn(&str) -> Result<Vec<u32>>,
    ) -> Result<SlotTarget> {
        let refs = |file: &str, ids: &[u32]| -> Vec<SoundRef> {
            ids.iter().map(|id| SoundRef { file: file.to_string(), id: *id }).collect()
        };
        let slot = slot.to_lowercase();
        let file = match slot.as_str() {
            "headshot" | "ragdoll" => "resident/collision",
            "footsteps" => "resident/feet_materials",
            s if s.starts_with("resident/") || s.starts_with("weapons_player/") => s,
            s if s.starts_with("reload/") || s.starts_with("others/") => "resident/weapons",
            s if s.starts_with("effect/") => "",
            _ => bail!("unknown slot \"{slot}\""),
        };
        let effect = |s: &str| {
            let effect = map.effects.iter().find(|e| e.slot.eq_ignore_ascii_case(s));
            effect.with_context(|| format!("there is no effect called \"{s}\""))
        };
        if !only.is_empty() {
            let ids = only.iter().map(|s| parse_id(s)).collect::<Result<Vec<_>>>()?;
            if file.is_empty() {
                // An effect can use several files, so its own list says which.
                let effect = effect(&slot)?;
                let all = effect.play.iter().chain(&effect.quiet);
                return Ok(SlotTarget { play: all.filter(|s| ids.contains(&s.id)).cloned().collect(), quiet: vec![] });
            }
            return Ok(SlotTarget { play: refs(file, &ids), quiet: vec![] });
        }
        Ok(match slot.as_str() {
            "headshot" => {
                let bones = |wanted: bool| -> Vec<u32> {
                    let numbers = HEADSHOT_SLOTS.filter(|n| HEADSHOTS.contains(n) == wanted);
                    numbers.map(|n| sound_id(&format!("BREAK_{n}"))).collect()
                };
                SlotTarget { play: refs(file, &bones(true)), quiet: refs(file, &bones(false)) }
            }
            "ragdoll" => {
                let ids: Vec<u32> = RAGDOLL.map(|n| sound_id(&format!("BODY_{n}"))).collect();
                SlotTarget { play: refs(file, &ids), quiet: vec![] }
            }
            // The extra layers are mostly creaks.
            "footsteps" => SlotTarget {
                play: refs(file, &every(file)?),
                quiet: refs("resident/feet_resident", &every("resident/feet_resident")?),
            },
            s if s.starts_with("reload/") => {
                let step = map.reloads.iter().find(|r| r.slot() == s);
                let step = step.with_context(|| format!("there is no reload sound called \"{s}\""))?;
                SlotTarget { play: step.sounds.iter().cloned().collect(), quiet: vec![] }
            }
            s if s.starts_with("others/") => {
                let class = map.others.iter().find(|o| o.slot() == s);
                let class = class.with_context(|| format!("there is no class called \"{s}\""))?;
                SlotTarget { play: class.sounds.keys().cloned().collect(), quiet: vec![] }
            }
            s if s.starts_with("effect/") => {
                let effect = effect(s)?;
                SlotTarget {
                    play: effect.play.iter().cloned().collect(),
                    quiet: effect.quiet.iter().cloned().collect(),
                }
            }
            _ => SlotTarget { play: refs(file, &every(file)?), quiet: vec![] },
        })
    }
}

fn parse_id(s: &str) -> Result<u32> {
    match s.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).with_context(|| format!("bad sound id {s}")),
        None => Ok(sound_id(s)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gun_map::{Effect, Reload, ReloadPart};

    fn change(json: &str) -> Result<Change> {
        let c: Change = serde_json::from_str(json)?;
        c.check()?;
        Ok(c)
    }

    #[test]
    fn slots_resolve() {
        let sound = |file: &str, id| SoundRef { file: file.into(), id };
        let map = GunMap {
            guns: vec![],
            reloads: vec![Reload {
                class: Class::MachineGuns,
                part: ReloadPart::MagIn,
                sounds: [sound("resident/weapons", 5)].into(),
                guns: vec![],
                takes: vec![],
            }],
            effects: vec![Effect {
                slot: "effect/body_hits".into(),
                play: [sound("resident/collision", 7)].into(),
                quiet: [sound("resident/melee", 8)].into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let get = |slot: &str, only: &[String]| Change::slot_target(slot, only, &map, &|_| Ok(vec![1, 2]));
        let t = get("headshot", &[]).unwrap();
        assert_eq!((t.play.len(), t.quiet.len()), (3, 8));
        assert_eq!(t.play[0], sound("resident/collision", sound_id("BREAK_4")));
        let t = get("ragdoll", &[]).unwrap();
        assert_eq!((t.play.len(), t.quiet.len()), (10, 0));
        assert_eq!(t.play[0], sound("resident/collision", sound_id("BODY_4")));
        let t = get("footsteps", &[]).unwrap();
        assert_eq!((t.play.len(), t.quiet.len()), (2, 2));
        let t = get("RESIDENT/weapons", &["0x10".into(), "BREAK_1".into()]).unwrap();
        assert_eq!(t.play, [sound("resident/weapons", 0x10), sound("resident/weapons", sound_id("break_1"))]);
        assert_eq!(get("reload/machine_guns/mag_in", &[]).unwrap().play, [sound("resident/weapons", 5)]);
        assert!(get("reload/pistols/mag_in", &[]).is_err());
        assert!(get("nope", &[]).is_err());
        let t = get("effect/Body_Hits", &[]).unwrap();
        assert_eq!((t.play, t.quiet), (vec![sound("resident/collision", 7)], vec![sound("resident/melee", 8)]));
        assert_eq!(get("effect/body_hits", &["0x8".into()]).unwrap().play, [sound("resident/melee", 8)]);
        assert!(get("effect/nope", &[]).is_err());
    }

    #[test]
    fn packs_come_back_from_text_as_they_were() {
        let text = r#"{"name":"x","changes":[{"slot":"PAIN","mute":true},{"gun":"Pistol","sounds":["a.wav",{"layers":[{"file":"b.wav","at":0.5}]}]}]}"#;
        let spec = PackSpec::parse(text, Path::new("here")).unwrap();
        assert_eq!(spec.folder, Path::new("here"));
        assert_eq!(spec.archives(), crate::MANAGED);
        let again = PackSpec::parse(&serde_json::to_string(&spec).unwrap(), Path::new("")).unwrap();
        assert_eq!(again.changes, spec.changes);
        assert_eq!(PackSpec::parse(r#"{"name":"x"}"#, Path::new("")).unwrap().archives(), crate::ARCHIVES);
    }

    #[test]
    fn a_mark_at_the_start_of_the_file_is_no_problem() {
        let path = std::env::temp_dir().join(format!("soundsmith-mark-{}.json", std::process::id()));
        std::fs::write(&path, "\u{feff}{\"name\": \"x\"}").unwrap();
        let spec = PackSpec::load(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(spec.unwrap().name, "x");
    }

    #[test]
    fn misspelt_words_in_a_sound_are_named() {
        for (sound, word) in [
            (r#"{"file":"a.wav","edits":{"pitch":2}}"#, "`edits`"),
            (r#"{"file":"a.wav","edit":{"ptch":2}}"#, "`ptch`"),
            (r#"{"layers":[{"file":"a.wav","delay":1}]}"#, "`delay`"),
            (r#"{"layers":[{"file":"a.wav","edit":{"volume":1}}]}"#, "`volume`"),
            (r#"{"layers":[{"file":"a.wav"}],"at":1}"#, "`at`"),
            (r#"{"file":"a.wav","layers":[]}"#, "either `file` or `layers`"),
            (r#"{"edit":{}}"#, "either `file` or `layers`"),
            ("5", "a sound id"),
        ] {
            let text = format!(r#"{{"name":"x","changes":[{{"slot":"headshot","sounds":[{sound}]}}]}}"#);
            let e = format!("{:#}", PackSpec::parse(&text, Path::new("")).unwrap_err());
            assert!(e.contains(word), "{sound}: {e}");
        }
        let plain: Source = serde_json::from_str(r#"{"file":"a.wav"}"#).unwrap();
        assert_eq!(plain, Source::Edited { file: "a.wav".into(), edit: Edit::default() });
    }

    #[test]
    fn mistakes_are_rejected() {
        for good in [
            r#"{"gun":"Pistol","sounds":["a.wav"]}"#,
            r#"{"class":"smgs","sounds":[{"file":"a.wav","edit":{"pitch":2}}],"clean_shot":true}"#,
            r#"{"slot":"headshot","mute":true}"#,
            r#"{"slot":"footsteps","gain_db":6}"#,
            r#"{"slot":"effect/echo","mute":true}"#,
            r#"{"slot":"PAIN","gain_db":-6}"#,
        ] {
            change(good).unwrap();
        }
        for bad in [
            r#"{"sounds":["a.wav"]}"#,
            r#"{"gun":"Pistol","slot":"headshot","mute":true}"#,
            r#"{"gun":"Pistol"}"#,
            r#"{"gun":"Pistol","gain_db":6}"#,
            r#"{"slot":"footsteps","gain_db":90}"#,
            r#"{"slot":"PAIN","sounds":["a.wav"]}"#,
            r#"{"slot":"PAIN","only":["0x1"],"mute":true}"#,
            r#"{"slot":"others/rifles","sounds":["a.wav"]}"#,
            r#"{"slot":"footsteps","gain_db":6,"mute":true}"#,
            r#"{"gun":"Pistol","mute":true,"sounds":["a.wav"]}"#,
            r#"{"gun":"Pistol","mute":true,"volume":3}"#,
            r#"{"slot":"headshot","mute":true,"clean_shot":true}"#,
            r#"{"gun":"Pistol","sounds":[{"file":"a.wav","edit":{"ptch":2}}]}"#,
        ] {
            assert!(change(bad).is_err(), "{bad}");
        }
    }
}
