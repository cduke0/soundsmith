//! Finds models by name and gets them ready for the screen.

use crate::clip::{read_clips_where, Clip};
use crate::drawable::{self, LEVELS, START};
use crate::game::{each, Told};
use crate::guns::GunLook;
use crate::keep::{is_ped, SHARED};
use crate::pack::{Outside, Pack};
use crate::ped;
use crate::resource::Resource;
use crate::scan::Index;
use crate::texture::{self, Texture};
use crate::wire::{Body, Failed};
use anyhow::{bail, Context, Result};
use gta_archive::{Keys, Volume};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// Unpacked files that are kept for the next request.
const MOST_KEPT: usize = 256 << 20;
/// A larger side than this only helps when the gun fills a 4K screen.
const LARGEST: usize = 2048;

/// The game has nothing with this name.
#[derive(Debug)]
pub struct NotInGame(pub String);

impl std::fmt::Display for NotInGame {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "your game has no {}", self.0)
    }
}

impl std::error::Error for NotInGame {}

/// What to give of a model.
#[derive(Clone, Default, serde::Deserialize)]
pub struct Wish {
    /// One of `high`, `medium`, `low` and `verylow`. Without it, the model for
    /// close up is used when there is one.
    pub detail: Option<String>,
    /// The longest side of a texture.
    pub largest: Option<usize>,
    /// Only these parts of a person, like `uppr` or `uppr_001_u`.
    pub parts: Option<Vec<String>>,
}

/// Any number of threads can use one. No lock is held while a file is read.
pub struct Library {
    folder: PathBuf,
    index: Index,
    /// They stay open. That takes no memory, and opening one is slow.
    archives: Vec<OnceLock<Volume>>,
    kept: Mutex<Kept>,
}

/// Oldest first.
#[derive(Default)]
struct Kept {
    files: Vec<(String, Arc<Resource>)>,
    bytes: usize,
}

/// The files that one model is made of.
struct Plan {
    name: String,
    file: String,
    /// Where its bones are, when they are in another file.
    bones: Option<String>,
    sharp: Vec<String>,
    others: Vec<String>,
    level: usize,
}

type Files = HashMap<String, Arc<Resource>>;

impl Library {
    /// Looks through the whole game, which takes a while. The answer can be kept
    /// for [`Library::new`] until the game changes.
    pub fn scan(folder: &Path, keys: &Keys, told: Told) -> Result<Index> {
        Index::scan(folder, keys, told)
    }

    pub fn new(folder: PathBuf, index: Index) -> Self {
        let archives = index.archives.iter().map(|_| OnceLock::new()).collect();
        Library { folder, index, archives, kept: Mutex::default() }
    }

    pub fn index(&self) -> &Index {
        &self.index
    }

    pub fn has(&self, file: &str) -> bool {
        self.index.files.contains_key(file)
    }

    /// One model with its textures, see [`crate::wire::Model`].
    pub fn model(&self, name: &str, wish: &Wish) -> Result<Vec<u8>> {
        let plan = self.plan(name, wish)?;
        let files = self.files(plan.names())?;
        let dictionaries = dictionaries(&files)?;
        let mut pack = Pack::new(wish.largest.unwrap_or(LARGEST));
        let body = plan.body(&files, &dictionaries, &mut pack, wish)?;
        pack.finish(body)
    }

    /// Many models that share their textures, see [`crate::wire::Scene`].
    pub fn scene(&self, names: &[String], wish: &Wish) -> Result<Vec<u8>> {
        let mut failed = Vec::new();
        let mut fail =
            |name: &str, e: anyhow::Error| failed.push(Failed { name: name.into(), error: format!("{e:#}") });
        let mut plans = Vec::new();
        for name in names {
            match self.plan(name, wish) {
                Ok(plan) => plans.push(plan),
                Err(e) => fail(name, e),
            }
        }
        // A damaged file only costs the models that need it.
        let wanted: BTreeSet<&str> = plans.iter().flat_map(Plan::names).collect();
        let wanted: Vec<&str> = wanted.into_iter().collect();
        let read = each(&wanted, |name| Ok(self.file(name)))?;
        let mut files = Files::new();
        let mut broken = HashMap::new();
        for (name, read) in wanted.iter().zip(read) {
            match read {
                Ok(file) => _ = files.insert(name.to_string(), file),
                Err(e) => _ = broken.insert(*name, format!("{e:#}")),
            }
        }
        let dictionaries = dictionaries(&files)?;
        let mut pack = Pack::new(wish.largest.unwrap_or(LARGEST));
        let mut models = Vec::new();
        for plan in &plans {
            let needed = [Some(&plan.file), plan.bones.as_ref()];
            let missing = needed.into_iter().flatten().find_map(|f| broken.get(f.as_str()));
            let body = match missing {
                Some(e) => Err(anyhow::anyhow!("{e}")),
                None => plan.body(&files, &dictionaries, &mut pack, wish),
            };
            match body {
                Ok(body) => models.push(body),
                Err(e) => fail(&plan.name, e),
            }
        }
        pack.finish_all(models, failed)
    }

    /// Animations of a dictionary, all or only those with these names.
    pub fn clips(&self, dictionary: &str, names: Option<&[String]>) -> Result<Vec<Clip>> {
        let name = format!("{}.ycd", dictionary.to_lowercase());
        let file = self.raw(&name)?;
        let wanted = |n: &str| names.is_none_or(|all| all.iter().any(|a| a.eq_ignore_ascii_case(n)));
        read_clips_where(&file, wanted).with_context(|| format!("could not read {name}"))
    }

    /// `None` when the game has no such gun, or no model for it.
    pub fn gun(&self, id: &str) -> Option<&GunLook> {
        self.index.guns.get(&id.to_uppercase())
    }

    fn plan(&self, name: &str, wish: &Wish) -> Result<Plan> {
        let name = name.to_lowercase();
        let level = match &wish.detail {
            Some(d) => LEVELS.iter().position(|l| l == d).with_context(|| format!("there is no detail called {d}"))?,
            None => 0,
        };
        let base = name.strip_suffix("_hi").unwrap_or(&name);
        let close = wish.detail.is_none().then(|| format!("{base}_hi.ydr"));
        let single = close.into_iter().chain([format!("{name}.ydr"), format!("{name}.yft")]).find(|f| self.has(f));
        let (file, bones) = match single {
            // A person's `.yft` only has the bones.
            _ if self.has(&format!("{name}.ydd")) => (format!("{name}.ydd"), Some(format!("{name}.yft"))),
            // Some people have a file for every part, which are not read here.
            Some(file) if !is_ped(&name) => (file, None),
            _ => bail!(NotInGame(format!("model called {name}"))),
        };
        let own = self.index.dictionaries.get(base).into_iter().flatten();
        let there = |all: Vec<String>| all.into_iter().filter(|f| self.has(f)).collect();
        let sharp = there(["hidr", "hifr"].map(|kind| format!("{base}+{kind}.ytd")).into());
        let others = [base].into_iter().chain(own.map(String::as_str));
        let others = others.flat_map(|d| [format!("{d}+hi.ytd"), format!("{d}.ytd")]);
        let others = there(others.chain([format!("{SHARED}.ytd")]).collect());
        Ok(Plan { name, file, bones: bones.filter(|b| self.has(b)), sharp, others, level })
    }

    /// Reads several files at once, those that are not in memory.
    fn files<'n>(&self, names: impl Iterator<Item = &'n str>) -> Result<Files> {
        let names: Vec<&str> = names.collect();
        let files = each(&names, |name| self.file(name))?;
        Ok(names.iter().map(|n| n.to_string()).zip(files).collect())
    }

    fn file(&self, name: &str) -> Result<Arc<Resource>> {
        if let Some(file) = self.lock().get(name) {
            return Ok(file);
        }
        let file = Resource::open(&self.raw(name)?).with_context(|| format!("could not read {name}"))?;
        let file = Arc::new(file);
        self.lock().put(name, file.clone());
        Ok(file)
    }

    fn raw(&self, name: &str) -> Result<Vec<u8>> {
        let Some(spot) = self.index.files.get(name) else { bail!(NotInGame(format!("file called {name}"))) };
        let slot = self.archives.get(spot.archive()).context("the list of models is damaged")?;
        let archive = match slot.get() {
            Some(open) => open,
            None => {
                let open = Volume::unlisted(&self.folder.join(&self.index.archives[spot.archive()]))?;
                slot.get_or_init(|| open)
            }
        };
        archive.read_resource(spot.place()).with_context(|| format!("could not read {name}"))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Kept {
    fn get(&mut self, name: &str) -> Option<Arc<Resource>> {
        let at = self.files.iter().position(|(n, _)| n == name)?;
        let found = self.files.remove(at);
        let file = found.1.clone();
        self.files.push(found);
        Some(file)
    }

    fn put(&mut self, name: &str, file: Arc<Resource>) {
        if self.files.iter().any(|(n, _)| n == name) {
            return;
        }
        self.bytes += file.len();
        self.files.push((name.to_string(), file));
        while self.bytes > MOST_KEPT {
            self.bytes -= self.files.remove(0).1.len();
        }
    }
}

type Dictionaries<'a> = HashMap<&'a str, Vec<Texture<'a>>>;

fn dictionaries(files: &Files) -> Result<Dictionaries<'_>> {
    let all = files.iter().filter(|(name, _)| name.ends_with(".ytd"));
    all.map(|(name, file)| Ok((name.as_str(), texture::read(&file.view(), START)?))).collect()
}

impl Plan {
    fn names(&self) -> impl Iterator<Item = &str> {
        let main = [Some(&self.file), self.bones.as_ref()].into_iter().flatten();
        main.chain(&self.sharp).chain(&self.others).map(String::as_str)
    }

    fn body<'a>(
        &self,
        files: &'a Files,
        dictionaries: &Dictionaries<'a>,
        pack: &mut Pack<'a>,
        wish: &Wish,
    ) -> Result<Body> {
        let pick =
            |names: &[String]| names.iter().filter_map(|n| dictionaries.get(n.as_str())).map(Vec::as_slice).collect();
        let outside = Outside { sharp: pick(&self.sharp), others: pick(&self.others) };
        let file = files.get(&self.file).context("the model was not read")?.view();
        let read = || -> Result<(Vec<ped::Named>, _)> {
            if self.file.ends_with(".ydd") {
                let parts = ped::parts(&file, wish.parts.as_deref())?;
                let bones = self.bones.as_ref().and_then(|b| files.get(b));
                let bones = bones.map(|b| drawable::read_fragment(&b.view())).transpose()?;
                return Ok((parts, bones.map(|b| b.bones).unwrap_or_default()));
            }
            let mut model =
                if self.file.ends_with(".yft") { drawable::read_fragment(&file)? } else { drawable::read(&file)? };
            let bones = std::mem::take(&mut model.bones);
            Ok((vec![(None, model)], bones))
        };
        let (parts, bones) = read().with_context(|| format!("could not read {}", self.file))?;
        let mut body = Body {
            name: self.name.clone(),
            bones: bones.iter().map(Into::into).collect(),
            meshes: vec![],
            lights: vec![],
        };
        for (part, model) in &parts {
            pack.add(&mut body, model, self.level, part.as_deref(), &outside)
                .with_context(|| format!("could not read {}", self.file))?;
        }
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_the_game_does_not_have() {
        let library = Library::new(PathBuf::from("no such folder"), Index::default());
        let wish = Wish::default();
        for e in [library.model("Nope", &wish).unwrap_err(), library.clips("nope", None).unwrap_err()] {
            assert!(e.is::<NotInGame>() && e.to_string().contains("nope"), "{e}");
        }
        assert!(library.gun("WEAPON_NOPE").is_none());
        let scene = library.scene(&["a".into(), "b".into()], &wish).unwrap();
        let length = u32::from_le_bytes(scene[4..8].try_into().unwrap()) as usize;
        let scene: serde_json::Value = serde_json::from_slice(&scene[8..8 + length]).unwrap();
        assert_eq!((scene["models"].as_array().unwrap().len(), scene["failed"].as_array().unwrap().len()), (0, 2));
        assert_eq!(scene["failed"][1]["name"], "b");
        let wrong = Wish { detail: Some("best".into()), ..wish };
        assert!(library.model("a", &wrong).unwrap_err().to_string().contains("best"));
    }

    #[test]
    fn forgets_the_oldest_files_when_there_are_too_many() {
        let file = |size: usize| Arc::new(Resource::of(vec![0; size]));
        let mut kept = Kept::default();
        kept.put("a", file(MOST_KEPT / 2));
        kept.put("b", file(MOST_KEPT / 2));
        assert!(kept.get("a").is_some());
        kept.put("c", file(10));
        assert!(kept.get("b").is_none() && kept.get("a").is_some() && kept.get("c").is_some());
        assert_eq!(kept.bytes, MOST_KEPT / 2 + 10);
    }
}
