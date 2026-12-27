//! Works out where everything is that the Range can ask for.

use crate::game::{counted, each, Found, Game, Told};
use crate::guns::{GunLook, Guns};
use crate::keep::{keep, Keep, INTERIORS};
use crate::resource::checked;
use anyhow::Result;
use gta_archive::{Keys, Place};
use rage_formats::{parse_txd_relationships, parse_ytyp, rage_joaat, Ytyp};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// How many texture dictionaries can stand behind each other.
const MOST_PARENTS: usize = 8;

/// How far a scan is when all archives are open, and when the settings of the
/// guns are read. By how often each part goes to the disk, which is what takes
/// long the first time: about 3500, 300 and 50 times.
const OPENED: f32 = 0.88;
const GUNS: f32 = 0.96;

/// Where everything is. It is kept on the disk, because working it out takes
/// a while.
#[derive(Default, Serialize, Deserialize)]
pub struct Index {
    /// From the game's folder, with `/`.
    pub archives: Vec<String>,
    /// How large each of them is.
    sizes: Vec<u64>,
    /// By name in lower case.
    pub files: BTreeMap<String, Spot>,
    /// The texture dictionaries that a model uses, for those that do not only
    /// use one with their own name. The first counts most.
    pub dictionaries: BTreeMap<String, Vec<String>>,
    /// By their id, like `WEAPON_PISTOL`.
    pub guns: BTreeMap<String, GunLook>,
}

/// An archive, and a [`Place`] in it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot(usize, u64, u32, u32, u32);

impl Spot {
    fn new(f: &Found) -> Self {
        Spot(f.archive, f.place.offset, f.place.stored, f.place.flags[0], f.place.flags[1])
    }

    pub fn archive(&self) -> usize {
        self.0
    }

    pub fn place(&self) -> Place {
        Place { offset: self.1, stored: self.2, flags: [self.3, self.4] }
    }
}

/// Models that nothing asked for yet, by the hash of their name. That is how
/// interiors name what they are made of.
#[derive(Default)]
struct Others<'a>(HashMap<u32, Vec<Found<'a>>>);

impl Others<'_> {
    fn take(&mut self, name: u32, index: &mut Index, folders: &mut HashSet<String>) {
        for f in self.0.remove(&name).unwrap_or_default() {
            folders.insert(f.folder.to_string());
            index.files.insert(f.name.to_string(), Spot::new(&f));
        }
    }
}

impl Index {
    pub fn scan(folder: &Path, keys: &Keys, told: Told) -> Result<Self> {
        let game = Game::open(folder, keys, &|done| told(done * OPENED))?;
        let sizes = game.names.iter().map(|n| Ok(folder.join(n).metadata()?.len())).collect::<Result<_>>()?;
        let mut index = Index { archives: game.names.clone(), sizes, ..Default::default() };
        let mut others = Others::default();
        // Lists of what models need. They are next to those models.
        let mut lists: HashMap<&str, Vec<Spot>> = HashMap::new();
        let mut folders = HashSet::new();
        for f in game.resources() {
            if f.name.ends_with(".ytyp") {
                lists.entry(f.folder).or_default().push(Spot::new(&f));
            }
            match keep(f.folder, f.name) {
                Keep::Yes => {
                    index.files.insert(f.name.to_string(), Spot::new(&f));
                    folders.insert(f.folder.to_string());
                }
                Keep::IfNeeded => {
                    let stem = f.name.split(['.', '+']).next().unwrap_or_default();
                    others.0.entry(rage_joaat(stem)).or_default().push(f);
                }
                Keep::No => {}
            }
        }
        for spot in INTERIORS.iter().filter_map(|i| lists.get(i)).flatten() {
            for mlo in types(&game, spot)?.mlos {
                let sets = mlo.entity_sets.iter().flat_map(|s| &s.entities);
                mlo.entities.iter().chain(sets).for_each(|e| others.take(e.archetype_hash, &mut index, &mut folders));
            }
        }
        let guns = Guns::read(&game, &|done| told(OPENED + done * (GUNS - OPENED)))?;
        for model in guns.models() {
            others.take(rage_joaat(model), &mut index, &mut folders);
        }
        index.guns = guns.finish(&|file| index.files.contains_key(file));

        lists.retain(|folder, _| folders.contains(*folder));
        let lists: Vec<Spot> = lists.into_values().flatten().collect();
        let told = |done: f32| told(GUNS + done * (1.0 - GUNS));
        let lists = each(&lists, counted(lists.len(), &told, |spot| types(&game, spot)))?;
        let wanted = index.wanted_dictionaries(&lists, &parents(&game)?);
        wanted.values().flatten().for_each(|d| others.take(*d, &mut index, &mut folders));

        let names = index.files.keys().filter_map(|n| n.strip_suffix(".ytd"));
        let names: HashMap<u32, &str> = names.map(|n| (rage_joaat(n), n)).collect();
        for (model, all) in wanted {
            let all: Vec<String> = all.iter().filter_map(|d| names.get(d)).map(|n| n.to_string()).collect();
            if !all.is_empty() && all != [model.as_str()] {
                index.dictionaries.insert(model, all);
            }
        }
        Ok(index)
    }

    /// Whether the archives still are what they were. Another size means that
    /// everything in them can have moved.
    pub fn fits(&self, folder: &Path) -> bool {
        let same = |(name, size): (&String, &u64)| folder.join(name).metadata().is_ok_and(|m| m.len() == *size);
        self.archives.len() == self.sizes.len() && self.archives.iter().zip(&self.sizes).all(same)
    }

    /// The dictionaries of each model, and those that stand behind them.
    fn wanted_dictionaries(&self, lists: &[Ytyp], parents: &HashMap<u32, u32>) -> BTreeMap<String, Vec<u32>> {
        let models = self.files.keys().filter_map(|n| n.strip_suffix(".ydr").or_else(|| n.strip_suffix(".yft")));
        let models: HashMap<u32, &str> = models.map(|m| (rage_joaat(m), m)).collect();
        let types = lists.iter().flat_map(|l| &l.archetypes).filter(|a| a.texture_dict_hash != 0);
        let known = types.filter_map(|a| {
            let model = models.get(&a.asset_name_hash).or_else(|| models.get(&a.name_hash))?;
            let all = std::iter::successors(Some(a.texture_dict_hash), |of| parents.get(of).copied());
            Some((model.to_string(), all.take(MOST_PARENTS).collect()))
        });
        known.collect()
    }
}

fn types(game: &Game, spot: &Spot) -> Result<Ytyp> {
    parse_ytyp(checked(&game.resource(spot.archive(), spot.place())?)?)
}

/// Which texture dictionary stands behind another.
fn parents(game: &Game) -> Result<HashMap<u32, u32>> {
    let mut out = HashMap::new();
    for file in game.settings(|n| n.contains("gtxd") && (n.ends_with(".ymt") || n.ends_with(".meta")), &|_| {})? {
        let pairs = parse_txd_relationships(&file)?;
        out.extend(pairs.iter().map(|p| (rage_joaat(&p.child), rage_joaat(&p.parent))));
    }
    Ok(out)
}
