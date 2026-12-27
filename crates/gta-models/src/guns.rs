//! What each gun looks like: its model, the parts on it, and how it is held.

use crate::game::{Game, Told};
use anyhow::Result;
use roxmltree::{Document, Node};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Which of a gun's sets of animations is for aiming without looking through
/// the sights. That one is there for every gun.
const AIMING: &str = "FirstPersonRNG";
/// The most fitting first: reloading and shooting of this gun, then what it
/// shares with its class.
const SETS: [&str; 3] = ["WeaponClipSetStreamedHash", "WeaponClipSetHash", "MotionClipSetHash"];
/// How often one set of animations can point to another.
const MOST_STEPS: usize = 8;

/// The answer to `gun_look`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GunLook {
    /// For [`crate::Library::model`]. The one for close up when there is one.
    pub model: String,
    /// What is on it when it is new, the magazine first.
    pub parts: Vec<GunPart>,
    pub suppressor: Option<GunPart>,
    /// Animation dictionaries for the arms in first person, the most fitting
    /// first.
    pub hands: Vec<String>,
    /// The row of its colors.
    pub tint: usize,
    /// The bone where the shot comes out. With a suppressor on, that is the bone
    /// `Gun_SuMuzzle` of the suppressor.
    pub muzzle: String,
    pub first_person: FirstPerson,
}

/// Its `own_bone` goes where the `bone` of the gun is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GunPart {
    pub model: String,
    pub bone: String,
    pub own_bone: Option<String>,
}

/// Where the game moves the gun to in first person. Metres and degrees.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FirstPerson {
    /// How much one sees while aiming, in degrees.
    pub view: Option<f32>,
    /// The same through the sights.
    pub sights_view: Option<f32>,
    pub hip: Offset,
    pub aim: Offset,
    pub sights: Offset,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Offset {
    pub position: [f32; 3],
    pub rotation: [f32; 3],
}

/// Everything the game's settings say about guns.
#[derive(Default)]
pub struct Guns {
    looks: BTreeMap<String, Look>,
    components: HashMap<String, Component>,
    /// The animation sets of each gun.
    sets: HashMap<String, Vec<String>>,
    /// The dictionary of a set, and the set to use for what is not in it.
    clips: HashMap<String, (String, String)>,
}

struct Look {
    model: String,
    /// The bone, the component on it, and whether a new gun has it.
    places: Vec<(String, String, bool)>,
    first_person: FirstPerson,
}

struct Component {
    model: String,
    bone: Option<String>,
    suppressor: bool,
}

impl Guns {
    pub fn read(game: &Game, told: Told) -> Result<Self> {
        let mut out = Guns::default();
        let wanted = |n: &str| (n.starts_with("weapon") && n.ends_with(".meta")) || n == "clip_sets.xml";
        for file in game.settings(wanted, told)? {
            let text = String::from_utf8_lossy(&file);
            // The base game's list of animation sets is not text, and is not needed.
            if let Ok(doc) = Document::parse(text.trim_start_matches('\u{feff}').trim_start()) {
                out.add(&doc);
            }
        }
        Ok(out)
    }

    /// Later files replace what earlier ones say about the same thing.
    fn add(&mut self, doc: &Document) {
        for item in doc.descendants().filter(|n| n.has_tag_name("Item")) {
            match item.attribute("type").unwrap_or_default() {
                "CWeaponInfo" => _ = self.looks.insert(text(item, "Name").to_uppercase(), look(item)),
                "fwClipSet" => {
                    let set = (text(item, "clipDictionaryName"), text(item, "fallbackId"));
                    let name = item.attribute("key").unwrap_or_default().to_lowercase();
                    self.clips.insert(name, (set.0.to_lowercase(), set.1.to_lowercase()));
                }
                kind if kind.starts_with("CWeaponComponent") => {
                    let model = text(item, "Model").to_lowercase();
                    // Muzzle brakes are of the same type, but shots stay loud.
                    let suppressor = kind == "CWeaponComponentSuppressorInfo" && model.contains("supp");
                    let bone = Some(text(item, "AttachBone").to_string()).filter(|b| !b.is_empty());
                    self.components.insert(text(item, "Name").to_uppercase(), Component { model, bone, suppressor });
                }
                _ if item.attribute("key") == Some(AIMING) => {
                    for gun in child(item, "WeaponAnimations").into_iter().flat_map(|n| n.children()) {
                        let sets = SETS.map(|s| text(gun, s).to_lowercase());
                        let sets = sets.into_iter().filter(|s| !s.is_empty()).collect();
                        self.sets.insert(gun.attribute("key").unwrap_or_default().to_uppercase(), sets);
                    }
                }
                _ => {}
            }
        }
    }

    /// Every model that a gun can need.
    pub fn models(&self) -> HashSet<&str> {
        let parts = self.looks.values().flat_map(|l| &l.places).filter_map(|p| self.components.get(&p.1));
        self.looks.values().map(|l| l.model.as_str()).chain(parts.map(|c| c.model.as_str())).collect()
    }

    /// Guns whose model is in the game. `has` says whether a file is.
    pub fn finish(&self, has: &dyn Fn(&str) -> bool) -> BTreeMap<String, GunLook> {
        let best = |model: &str| {
            let close = format!("{model}_hi");
            let there = |m: &String| !model.is_empty() && (has(&format!("{m}.ydr")) || has(&format!("{m}.yft")));
            [close, model.to_string()].into_iter().find(there)
        };
        let part = |bone: &str, c: &Component| {
            Some(GunPart { model: best(&c.model)?, bone: bone.to_string(), own_bone: c.bone.clone() })
        };
        let look = |(name, look): (&String, &Look)| {
            let model = best(&look.model)?;
            let places = look.places.iter().filter_map(|(b, c, new)| Some((b.as_str(), self.components.get(c)?, *new)));
            let mut parts: Vec<_> = places.clone().filter(|p| p.2).filter_map(|(b, c, _)| part(b, c)).collect();
            parts.sort_by_key(|p| !p.bone.starts_with("WAPClip"));
            let suppressor = places.filter(|p| p.1.suppressor).find_map(|(b, c, _)| part(b, c));
            let hands = self.hands(name, has);
            let muzzle = "Gun_Muzzle".to_string();
            let first_person = look.first_person.clone();
            Some((name.clone(), GunLook { model, parts, suppressor, hands, tint: 0, muzzle, first_person }))
        };
        self.looks.iter().filter_map(look).collect()
    }

    fn hands(&self, gun: &str, has: &dyn Fn(&str) -> bool) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for first in self.sets.get(gun).into_iter().flatten() {
            let mut set = first.as_str();
            for _ in 0..MOST_STEPS {
                let (dictionary, next) = match self.clips.get(set) {
                    Some((dictionary, next)) => (Some(dictionary.clone()), next.as_str()),
                    None => (own_dictionary(set, has), ""),
                };
                // Others are of the gun itself, or of people seen from outside.
                let fits = |d: &String| d.contains("first_person") && has(&format!("{d}.ycd")) && !out.contains(d);
                out.extend(dictionary.filter(fits));
                set = next;
            }
        }
        out
    }
}

/// The base game's sets are named after their dictionary, nearly.
fn own_dictionary(set: &str, has: &dyn Fn(&str) -> bool) -> Option<String> {
    let short = set.strip_suffix("@w_fire").unwrap_or(set);
    [set.to_string(), short.to_string(), format!("{short}@")].into_iter().find(|d| has(&format!("{d}.ycd")))
}

fn child<'a>(of: Node<'a, 'a>, tag: &str) -> Option<Node<'a, 'a>> {
    of.children().find(|c| c.has_tag_name(tag))
}

fn text<'a>(of: Node<'a, 'a>, tag: &str) -> &'a str {
    child(of, tag).and_then(|c| c.text()).unwrap_or_default().trim()
}

fn look(item: Node) -> Look {
    let number = |n: Node, name: &str| n.attribute(name).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite());
    let value = |tag: &str| child(item, tag).and_then(|n| number(n, "value"));
    let vector = |tag: String| {
        let node = child(item, &tag);
        ["x", "y", "z"].map(|axis| node.and_then(|n| number(n, axis)).unwrap_or(0.0))
    };
    let offset = |kind: &str| Offset {
        position: vector(format!("FirstPerson{kind}Offset")),
        rotation: vector(format!("FirstPerson{kind}RotationOffset")),
    };
    let points = child(item, "AttachPoints").into_iter().flat_map(|n| n.children());
    let places = points.flat_map(|point| {
        let all = child(point, "Components").into_iter().flat_map(|n| n.children()).filter(|n| n.is_element());
        all.map(move |c| {
            let new = child(c, "Default").and_then(|d| d.attribute("value")) == Some("true");
            (text(point, "AttachBone").to_string(), text(c, "Name").to_uppercase(), new)
        })
    });
    Look {
        model: text(item, "Model").to_lowercase(),
        places: places.collect(),
        first_person: FirstPerson {
            view: value("CameraFov"),
            sights_view: value("FirstPersonScopeFov"),
            hip: offset("RNG"),
            aim: offset("LT"),
            sights: offset("Scope"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEAPONS: &str = r#"<CWeaponInfoBlob><Infos>
        <Item type="CWeaponInfo"><Name>WEAPON_TEST</Name><Model>W_AR_TEST</Model>
            <CameraFov value="35.0"/><FirstPersonRNGOffset x="0.5" y="0" z="nan"/>
            <AttachPoints>
                <Item><AttachBone>WAPSupp</AttachBone><Components>
                    <Item><Name>COMPONENT_BRAKE</Name><Default value="false"/></Item>
                    <Item><Name>COMPONENT_SUPP</Name><Default value="false"/></Item></Components></Item>
                <Item><AttachBone>WAPBarrel</AttachBone><Components>
                    <Item><Name>COMPONENT_BARREL</Name><Default value="true"/></Item></Components></Item>
                <Item><AttachBone>WAPClip</AttachBone><Components>
                    <Item><Name>COMPONENT_MAG</Name><Default value="true"/></Item>
                    <Item><Name>COMPONENT_LONG_MAG</Name><Default value="false"/></Item></Components></Item>
            </AttachPoints></Item>
        <Item type="CWeaponInfo"><Name>WEAPON_GONE</Name><Model>w_gone</Model></Item>
    </Infos></CWeaponInfoBlob>"#;
    const COMPONENTS: &str = r#"<Data>
        <Item type="CWeaponComponentClipInfo"><Name>COMPONENT_MAG</Name><Model>w_mag</Model><AttachBone>AAPClip</AttachBone></Item>
        <Item type="CWeaponComponentClipInfo"><Name>COMPONENT_LONG_MAG</Name><Model>w_long</Model></Item>
        <Item type="CWeaponComponentInfo"><Name>COMPONENT_BARREL</Name><Model>w_barrel</Model><AttachBone /></Item>
        <Item type="CWeaponComponentSuppressorInfo"><Name>COMPONENT_BRAKE</Name><Model>w_at_muzzle_1</Model></Item>
        <Item type="CWeaponComponentSuppressorInfo"><Name>COMPONENT_SUPP</Name><Model>w_at_ar_supp</Model></Item>
    </Data>"#;
    const ANIMATIONS: &str = r#"<Data><Item key="FirstPersonRNG"><Fallback>Default</Fallback><WeaponAnimations>
        <Item key="WEAPON_TEST">
            <WeaponClipSetStreamedHash>new_set</WeaponClipSetStreamedHash>
            <WeaponClipSetHash>weapons@first_person@test@w_fire</WeaponClipSetHash>
            <MotionClipSetHash>weapons@first_person@shared@core</MotionClipSetHash>
        </Item></WeaponAnimations></Item></Data>"#;
    const CLIP_SETS: &str = r#"<Data>
        <Item type="fwClipSet" key="New_Set"><fallbackId>round</fallbackId><clipDictionaryName>weapons@first_person@str</clipDictionaryName></Item>
        <Item type="fwClipSet" key="round"><fallbackId>new_set</fallbackId><clipDictionaryName>weapons@rifle@</clipDictionaryName></Item>
    </Data>"#;
    const FILES: [&str; 11] = [
        "w_ar_test.ydr",
        "w_ar_test_hi.ydr",
        "w_mag.ydr",
        "w_long.ydr",
        "w_barrel.ydr",
        "w_at_muzzle_1.ydr",
        "w_at_ar_supp.ydr",
        "weapons@first_person@str.ycd",
        "weapons@first_person@test@.ycd",
        "weapons@first_person@shared@core.ycd",
        "weapons@rifle@.ycd",
    ];

    #[test]
    fn puts_a_gun_together() {
        let mut guns = Guns::default();
        for text in [WEAPONS, COMPONENTS, ANIMATIONS, CLIP_SETS] {
            guns.add(&Document::parse(text).unwrap());
        }
        let looks = guns.finish(&|file| FILES.contains(&file));
        assert_eq!(looks.keys().collect::<Vec<_>>(), ["WEAPON_TEST"]);
        let look = &looks["WEAPON_TEST"];
        let parts: Vec<_> = look.parts.iter().map(|p| (&p.model[..], &p.bone[..], p.own_bone.as_deref())).collect();
        assert_eq!(look.model, "w_ar_test_hi");
        assert_eq!(parts, [("w_mag", "WAPClip", Some("AAPClip")), ("w_barrel", "WAPBarrel", None)]);
        assert_eq!(look.suppressor.as_ref().unwrap().model, "w_at_ar_supp");
        // The first set points round in a circle, and one of them is of the gun.
        let hands = ["str", "test@", "shared@core"].map(|d| format!("weapons@first_person@{d}"));
        assert_eq!(look.hands, hands);
        assert_eq!((look.first_person.view, look.first_person.hip.position), (Some(35.0), [0.5, 0.0, 0.0]));
        assert!(guns.models().contains("w_long"));
    }
}
