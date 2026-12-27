//! The player's packs. Each is a `pack.json` in `packs`, named by its id.

use crate::files::{self, read_json, write_json};
use crate::places::{inside, Places};
use crate::recent::lock;
use crate::Studio;
use anyhow::{ensure, Context, Result};
use pack_builder::PackSpec;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

const FIRST_NAME: &str = "My sound pack";

/// A pack as the screens write it. The changes are only checked when they are
/// used, so half-finished work can always be saved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    pub name: String,
    #[serde(default)]
    pub changes: Vec<Value>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PackInfo {
    pub id: String,
    pub name: String,
    pub changes: usize,
    pub modified: u64,
    pub installed: bool,
}

#[derive(Serialize)]
pub struct Open {
    pub id: String,
    pub spec: Spec,
}

#[derive(Deserialize)]
pub struct ById {
    pub id: String,
}

#[derive(Deserialize)]
pub struct SavePack {
    id: String,
    spec: Spec,
}

#[derive(Deserialize)]
pub struct CreatePack {
    name: String,
    #[serde(default)]
    changes: Vec<Value>,
}

#[derive(Deserialize)]
pub struct ByPath {
    pub path: PathBuf,
}

#[derive(Deserialize)]
pub struct Export {
    pub id: String,
    pub path: PathBuf,
}

impl Spec {
    /// For the builder. Fails when a change has a mistake in it.
    pub fn parse(&self) -> Result<PackSpec> {
        PackSpec::parse(&serde_json::to_string(self)?, Path::new("")).context("the pack has a mistake in it")
    }

    /// Changes when the pack's changes do. The name does not count.
    pub fn hash(&self) -> u64 {
        files::hash(Value::from(self.changes.clone()).to_string().as_bytes())
    }

    /// Runs `f` on every sound id in the pack.
    pub fn each_sound(&mut self, f: &mut dyn FnMut(&mut String)) {
        for change in &mut self.changes {
            for source in change.get_mut("sounds").and_then(Value::as_array_mut).into_iter().flatten() {
                each_id(source, f);
            }
        }
    }

    /// Every sound id in the pack.
    pub fn sounds(&self) -> Vec<String> {
        let mut all = Vec::new();
        self.clone().each_sound(&mut |id| all.push(id.clone()));
        all
    }

    /// Whether a library item is in the pack. A set also counts by its parts.
    pub fn uses(&self, item: &str) -> bool {
        let mut found = false;
        self.clone().each_sound(&mut |id| found |= part_of(id, item).is_some());
        found
    }
}

/// Runs `f` on the ids in one source: a plain id, one with an edit, or layers.
pub fn each_id(source: &mut Value, f: &mut dyn FnMut(&mut String)) {
    match source {
        Value::String(id) => f(id),
        Value::Object(o) => {
            if let Some(Value::String(id)) = o.get_mut("file") {
                f(id);
            }
            o.get_mut("layers").and_then(Value::as_array_mut).into_iter().flatten().for_each(|l| each_id(l, f));
        }
        _ => {}
    }
}

/// What comes after `item` in `id`: nothing, or `/1.wav` for a sound of a set.
pub fn part_of<'a>(id: &'a str, item: &str) -> Option<&'a str> {
    id.strip_prefix(item).filter(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// `Loud pack!` becomes `loud-pack-x7k2`.
fn new_id(name: &str) -> String {
    let plain: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let words: Vec<_> = plain.split('-').filter(|w| !w.is_empty()).collect();
    let slug: String = words.join("-").chars().take(32).collect();
    let slug = slug.trim_end_matches('-');
    format!("{}-{}", if slug.is_empty() { "pack" } else { slug }, files::token(5))
}

/// Ids become file names, so anything unusual is refused.
fn is_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn missing() -> anyhow::Error {
    anyhow::anyhow!("that pack is not there any more")
}

/// Reads a pack the player made with the first version of the app. Paths in it
/// are made complete, and those in the player's library become library ids.
fn read_file(path: &Path, places: &Places) -> Result<Spec> {
    let mut spec: Spec = read_json(path)?.with_context(|| format!("there is no {}", path.display()))?;
    let folder = path.parent().unwrap_or(Path::new("")).to_path_buf();
    spec.each_sound(&mut |id| {
        let has_prefix = id.split_once(':').is_some_and(|(p, _)| p.len() > 1);
        if !has_prefix {
            *id = library_id(&folder.join(&*id), places);
        }
    });
    Ok(spec)
}

fn library_id(path: &Path, places: &Places) -> String {
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let depth = places.mine().components().count();
    if inside(&full, &places.mine()) {
        let parts: Vec<_> = full.components().skip(depth).map(|c| c.as_os_str().to_string_lossy()).collect();
        return format!("my:{}", parts.join("/"));
    }
    full.to_string_lossy().into_owned()
}

impl Studio {
    fn pack_file(&self, id: &str) -> Result<PathBuf> {
        ensure!(is_id(id), missing());
        Ok(self.places.packs().join(format!("{id}.json")))
    }

    pub(crate) fn read_pack(&self, id: &str) -> Result<Spec> {
        read_json(&self.pack_file(id)?)?.ok_or_else(missing)
    }

    fn pack_info(&self, id: &str, installed: Option<&str>) -> Result<PackInfo> {
        let meta = std::fs::metadata(self.pack_file(id)?).map_err(|_| missing())?;
        // A damaged file stays in the list, so it does not seem to be gone.
        let (name, changes) = match self.read_pack(id) {
            Ok(spec) => (spec.name, spec.changes.len()),
            Err(_) => (format!("{id} (damaged)"), 0),
        };
        Ok(PackInfo {
            name,
            changes,
            modified: files::millis(meta.modified()?),
            installed: installed == Some(id),
            id: id.to_string(),
        })
    }

    /// Newest first.
    pub(crate) fn packs(&self) -> Result<Vec<PackInfo>> {
        let installed = self.installed_pack();
        let mut all: Vec<_> = files::list(&self.places.packs())
            .iter()
            .filter(|p| p.is_file() && files::ending(p) == "json")
            .filter_map(|p| self.pack_info(&files::stem(p), installed.as_deref()).ok())
            .collect();
        all.sort_by_key(|p| std::cmp::Reverse(p.modified));
        Ok(all)
    }

    /// The pack to show when the app starts. Makes one when there is none.
    pub(crate) fn first_pack(&self) -> Result<Open> {
        let _changing = lock(&self.packs);
        let last = self.settings().last_pack;
        let all = self.packs()?;
        if all.is_empty() {
            let spec = self.old_pack(last.as_deref());
            let spec = spec.unwrap_or(Spec { name: FIRST_NAME.into(), changes: vec![] });
            let id = self.new_pack(&spec)?;
            let old = self.places.old_autosave();
            let _ = std::fs::rename(&old, old.with_file_name("autosave.imported.json"));
            self.note_down(|s| s.last_pack = Some(id.clone()));
            return Ok(Open { id, spec });
        }
        let ids = last.into_iter().chain(all.into_iter().map(|p| p.id));
        for id in ids {
            if let Ok(spec) = self.read_pack(&id) {
                return Ok(Open { id, spec });
            }
        }
        let spec = Spec { name: FIRST_NAME.into(), changes: vec![] };
        Ok(Open { id: self.new_pack(&spec)?, spec })
    }

    /// Work from the first version of the app: what was being edited, or else
    /// the file that was open.
    fn old_pack(&self, last: Option<&str>) -> Option<Spec> {
        let autosave = self.places.old_autosave();
        let files = std::iter::once(autosave.as_path()).chain(last.map(Path::new));
        files.filter_map(|f| read_file(f, &self.places).ok()).find(|s| !s.changes.is_empty())
    }

    /// Call with `packs` locked.
    fn new_pack(&self, spec: &Spec) -> Result<String> {
        let id = new_id(&spec.name);
        write_json(&self.pack_file(&id)?, spec)?;
        Ok(id)
    }

    /// Saves a new pack. Its name gets a number when another pack has it.
    pub(crate) fn add_pack(&self, mut spec: Spec) -> Result<PackInfo> {
        let _changing = lock(&self.packs);
        let names: Vec<_> = self.packs()?.into_iter().map(|p| p.name).collect();
        let wanted = if spec.name.trim().is_empty() { FIRST_NAME } else { spec.name.trim() };
        spec.name = files::free_name(wanted, &|n| names.iter().any(|t| t.eq_ignore_ascii_case(n)));
        self.pack_info(&self.new_pack(&spec)?, None)
    }

    /// Makes it the pack to show at the next start. `read_pack` only looks.
    pub(crate) fn open_pack(&self, a: ById) -> Result<Spec> {
        let spec = self.read_pack(&a.id)?;
        self.note_down(|s| s.last_pack = Some(a.id));
        Ok(spec)
    }

    pub(crate) fn save_pack(&self, a: SavePack) -> Result<()> {
        let _changing = lock(&self.packs);
        let path = self.pack_file(&a.id)?;
        // A late save must not bring a deleted pack back.
        ensure!(path.is_file(), missing());
        if self.read_pack(&a.id).ok().as_ref() != Some(&a.spec) {
            write_json(&path, &a.spec)?;
        }
        Ok(())
    }

    pub(crate) fn create_pack(&self, a: CreatePack) -> Result<PackInfo> {
        self.add_pack(Spec { name: a.name, changes: a.changes })
    }

    pub(crate) fn duplicate_pack(&self, a: ById) -> Result<PackInfo> {
        let spec = self.read_pack(&a.id)?;
        self.add_pack(Spec { name: format!("{} copy", spec.name), ..spec })
    }

    /// The file is only moved, so a mistake can be undone by hand.
    pub(crate) fn delete_pack(&self, a: ById) -> Result<()> {
        let _changing = lock(&self.packs);
        let path = self.pack_file(&a.id)?;
        ensure!(path.is_file(), missing());
        let folder = self.places.deleted_packs();
        std::fs::create_dir_all(&folder)?;
        std::fs::rename(&path, folder.join(format!("{}.json", a.id))).context("could not delete the pack")?;
        if self.settings().last_pack.as_ref() == Some(&a.id) {
            self.note_down(|s| s.last_pack = None);
        }
        Ok(())
    }

    /// Names a saved pack that uses a library item.
    pub(crate) fn pack_using(&self, item: &str) -> Result<Option<String>> {
        let ids = self.packs()?.into_iter().map(|p| p.id);
        Ok(ids.filter_map(|id| self.read_pack(&id).ok()).find(|s| s.uses(item)).map(|s| s.name))
    }

    /// A saved pack with the same name and the same changes.
    pub(crate) fn same_pack(&self, spec: &Spec) -> Result<Option<PackInfo>> {
        let named = self.packs()?.into_iter().filter(|p| p.name == spec.name);
        Ok(named.into_iter().find(|p| self.read_pack(&p.id).is_ok_and(|s| s.changes == spec.changes)))
    }

    /// Points saved packs at an item's new name.
    pub(crate) fn rename_in_packs(&self, from: &str, to: &str) -> Result<()> {
        let _changing = lock(&self.packs);
        for info in self.packs()? {
            let Ok(mut spec) = self.read_pack(&info.id) else { continue };
            let (mut changed, before) = (false, spec.hash());
            spec.each_sound(&mut |id| {
                if let Some(rest) = part_of(id, from) {
                    *id = format!("{to}{rest}");
                    changed = true;
                }
            });
            if changed {
                write_json(&self.pack_file(&info.id)?, &spec)?;
                // It still sounds the same as the one in the game.
                self.installed_is_now(&info.id, before, &spec)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{call, fails, Temp};
    use serde_json::json;

    fn change(sound: &str) -> Value {
        json!({ "slot": "headshot", "sounds": [sound] })
    }

    #[test]
    fn ids_are_safe_and_differ() {
        let id = new_id("Løud pack! / 2");
        assert!(id.starts_with("l-ud-pack-2-") && is_id(&id), "{id}");
        assert!(new_id("???").starts_with("pack-"));
        assert_ne!(new_id("a"), new_id("a"));
        for bad in ["", "../a", "A", "a.json", "a/b", "c:a"] {
            assert!(!is_id(bad), "{bad}");
        }
    }

    #[test]
    fn there_is_always_a_pack() {
        let t = Temp::new();
        let s = t.studio();
        let first = s.first_pack().unwrap();
        assert_eq!(first.spec.name, FIRST_NAME);
        assert_eq!(s.first_pack().unwrap().id, first.id);
        call(&s, "delete_pack", json!({ "id": first.id }));
        assert!(t.path(&format!("packs/deleted/{}.json", first.id)).is_file());
        assert_ne!(s.first_pack().unwrap().id, first.id);
        assert_eq!(s.packs().unwrap().len(), 1);
    }

    #[test]
    fn the_life_of_a_pack() {
        let t = Temp::new();
        let s = t.studio();
        let made = call(&s, "create_pack", json!({ "name": "Mine", "changes": [change("a.wav")] }));
        let id = made["id"].as_str().unwrap();
        assert_eq!((made["name"].as_str(), made["changes"].as_u64()), (Some("Mine"), Some(1)));
        let spec = json!({ "name": "Mine", "changes": [change("a.wav"), change("b.wav")] });
        call(&s, "save_pack", json!({ "id": id, "spec": spec }));
        assert_eq!(call(&s, "read_pack", json!({ "id": id })), spec);
        assert_eq!(s.settings().last_pack, None);
        assert_eq!(call(&s, "open_pack", json!({ "id": id })), spec);
        assert_eq!(s.settings().last_pack.as_deref(), Some(id));
        let copy = call(&s, "duplicate_pack", json!({ "id": id }));
        assert_eq!((copy["name"].as_str(), copy["changes"].as_u64()), (Some("Mine copy"), Some(2)));
        assert_eq!(call(&s, "create_pack", json!({ "name": "mine" }))["name"], "mine 2");
        assert_eq!(call(&s, "packs", json!({})).as_array().unwrap().len(), 3);

        call(&s, "delete_pack", json!({ "id": id }));
        assert_eq!(s.settings().last_pack, None);
        assert!(fails(&s, "save_pack", json!({ "id": id, "spec": spec })).contains("not there"));
        assert!(fails(&s, "open_pack", json!({ "id": "../settings" })).contains("not there"));
        assert!(fails(&s, "open_pack", json!({})).contains("id"));
    }

    #[test]
    fn work_from_the_first_version_is_kept() {
        let t = Temp::new();
        let sound = t.path("presets/headshots/Coin.wav");
        let spec = json!({ "name": "Old", "changes": [change(&sound.to_string_lossy()), change("D:\\x\\y.wav")] });
        t.write("autosave.json", spec.to_string().as_bytes());
        t.write("settings.json", br#"{ "last_pack": "D:\\none.json" }"#);
        let s = t.studio();
        let open = s.first_pack().unwrap();
        assert_eq!(open.spec.name, "Old");
        assert_eq!(open.spec.changes[0]["sounds"][0], "my:headshots/Coin.wav");
        assert_eq!(open.spec.changes[1]["sounds"][0], "D:\\x\\y.wav");
        assert_eq!(s.settings().last_pack, Some(open.id));
        assert!(!t.path("autosave.json").exists() && t.path("autosave.imported.json").exists());
    }

    #[test]
    fn the_last_opened_file_is_the_second_choice() {
        let t = Temp::new();
        let folder = t.other_folder("old");
        let layers =
            json!({ "slot": "ragdoll", "sounds": [{ "layers": [{ "file": "a.wav" }, { "file": "builtin:guns/X" }] }] });
        std::fs::write(folder.join("p.json"), json!({ "name": "File", "changes": [layers] }).to_string()).unwrap();
        t.write("autosave.json", br#"{ "name": "Empty", "changes": [] }"#);
        t.write("settings.json", json!({ "last_pack": folder.join("p.json") }).to_string().as_bytes());
        let open = t.studio().first_pack().unwrap();
        assert_eq!(open.spec.name, "File");
        let layers = &open.spec.changes[0]["sounds"][0]["layers"];
        assert_eq!(layers[0]["file"], json!(folder.join("a.wav")));
        assert_eq!(layers[1]["file"], "builtin:guns/X");
    }

    #[test]
    fn a_damaged_pack_stays_in_the_list() {
        let t = Temp::new();
        t.write("packs/broken-1.json", b"{");
        let s = t.studio();
        assert_eq!(s.packs().unwrap()[0].name, "broken-1 (damaged)");
        assert_eq!(s.first_pack().unwrap().spec.name, FIRST_NAME);
        assert_eq!(std::fs::read(t.path("packs/broken-1.json")).unwrap(), b"{");
    }

    #[test]
    fn shared_packs_bring_their_sounds() {
        let t = Temp::new();
        let folder = t.other_folder("shared");
        for name in ["ding.wav", "1.wav", "2.wav"] {
            std::fs::write(folder.join(name), crate::testing::wav(if name == "2.wav" { 0.2 } else { 0.1 })).unwrap();
        }
        let steps =
            json!({ "slot": "footsteps", "sounds": ["1.wav", { "file": "2.wav", "edit": { "volume_db": 3.0 } }] });
        let pack = json!({ "name": "Shared", "changes": [change("ding.wav"), steps] });
        std::fs::write(folder.join("Loud.json"), pack.to_string()).unwrap();
        let s = t.studio();
        for _ in 0..2 {
            let info = call(&s, "import_pack", json!({ "path": folder.join("Loud.json") }));
            assert_eq!(info["name"], "Shared");
            let spec = call(&s, "open_pack", json!({ "id": info["id"] }));
            assert_eq!(spec["changes"][0]["sounds"][0], "my:headshots/ding (Loud).wav");
            assert_eq!(spec["changes"][1]["sounds"][0], "my:footsteps/Loud steps/1.wav");
            assert_eq!(spec["changes"][1]["sounds"][1]["file"], "my:footsteps/Loud steps/2.wav");
        }
        // Importing it again did not save the sounds twice, or make a second pack.
        assert_eq!(s.packs().unwrap().len(), 1);
        assert_eq!(files::list(&t.path("presets/headshots")).len(), 1);

        let id = s.packs().unwrap()[0].id.clone();
        let file = folder.join("Out.soundpack");
        call(&s, "export_pack", json!({ "id": id, "path": file }));
        call(&s, "import_pack", json!({ "path": file }));
        assert!(fails(&s, "import_pack", json!({ "path": folder.join("ding.wav") })).contains("not a .soundpack"));
        std::fs::write(
            folder.join("Far.json"),
            json!({ "name": "x", "changes": [change("\\\\evil\\share\\a.wav")] }).to_string(),
        )
        .unwrap();
        assert!(fails(&s, "import_pack", json!({ "path": folder.join("Far.json") })).contains("not on this PC"));
    }

    #[test]
    fn sets_count_by_their_parts() {
        let spec =
            Spec { name: "a".into(), changes: vec![json!({ "sounds": [{ "file": "my:footsteps/Boots/2.wav" }] })] };
        assert!(spec.uses("my:footsteps/Boots"));
        assert!(!spec.uses("my:footsteps/Boot"));
    }
    #[test]
    fn a_failed_import_leaves_nothing_behind() {
        let t = Temp::new();
        let s = t.studio();
        let folder = t.other_folder("shared");
        std::fs::write(folder.join("ding.wav"), crate::testing::wav(0.1)).unwrap();
        let changes = json!([change("ding.wav"), change("gone.wav")]);
        std::fs::write(folder.join("Half.json"), json!({ "name": "Half", "changes": changes }).to_string()).unwrap();
        fails(&s, "import_pack", json!({ "path": folder.join("Half.json") }));
        assert!(files::list(&t.path("presets/headshots")).is_empty());
        assert!(s.packs().unwrap().is_empty());
    }
}
