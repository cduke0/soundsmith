//! The list of sounds to pick from: built-in ones, the player's own, folders
//! that are only read, and what the first version of the app took out of packs.

use crate::files::{self, allowed_name, ending, file_name, list, natural, safe_name, stem};
use crate::forge::builtin_ids;
use crate::places::inside;
use crate::sounds::Source;
use crate::Studio;
use anyhow::{bail, ensure, Context, Result};
use pack_builder::share::SOUND_FILES;
use serde::{Deserialize, Serialize};
use sound_engine::{Kind, Traits};
use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

const MAX_SOUNDS: usize = 10_000;
const MAX_DEPTH: usize = 6;
/// Folder names in packs taken apart by the first version, and what is in them.
const FOLDERS: [(&str, Kind); 8] = [
    ("headshots", Kind::Headshots),
    ("footsteps", Kind::Footsteps),
    ("ragdoll", Kind::Ragdoll),
    ("reloads", Kind::Reloads),
    ("hits", Kind::Hits),
    ("guns", Kind::Guns),
    ("gunshots", Kind::Guns),
    ("other", Kind::Other),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Mine,
    Popular,
    Builtin,
    Folder,
    Game,
}

#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// Built-in guns and reload parts are sorted further, such as `shotguns`.
    pub group: Option<String>,
    pub source: Origin,
    pub from: String,
    pub sounds: Vec<String>,
    pub traits: Option<Traits>,
    pub favourite: bool,
}

#[derive(Deserialize)]
pub struct AddSounds {
    kind: Kind,
    files: Vec<PathBuf>,
    #[serde(default)]
    set: Option<String>,
}

#[derive(Deserialize)]
pub struct SaveSound {
    kind: Kind,
    name: String,
    sources: Vec<Source>,
}

#[derive(Deserialize)]
pub struct ById {
    id: String,
}

#[derive(Deserialize)]
pub struct Rename {
    id: String,
    name: String,
}

/// Videos can be opened too, but only as clips.
fn is_sound(path: &Path) -> bool {
    SOUND_FILES.contains(&ending(path).as_str())
}

/// `my:headshots/Coin.wav`, or `my:footsteps/Boots` for a set.
fn my_id(kind: Kind, name: &str) -> String {
    format!("my:{}/{name}", kind.key())
}

/// Splits `my:headshots/Coin.wav`. Refuses anything that could point outside
/// the library.
fn split_id(id: &str) -> Result<(Kind, &str)> {
    let refuse = || format!("{id} is not one of your own sounds");
    let (kind, name) = id.strip_prefix("my:").and_then(|r| r.split_once('/')).with_context(refuse)?;
    let kind = Kind::ALL.into_iter().find(|k| k.key() == kind).with_context(refuse)?;
    let mut parts = Path::new(name).components();
    let plain = matches!(parts.next(), Some(Component::Normal(_))) && parts.next().is_none() && !name.contains(':');
    ensure!(plain && allowed_name(name) == name, refuse());
    Ok((kind, name))
}

/// What a sound in a folder is for, from the names around it.
fn guess(path: &Path) -> Kind {
    let p = path.to_string_lossy().to_lowercase();
    // The first folder decides, because packs are often named after a sound.
    let known = FOLDERS.iter().find(|(folder, _)| Path::new(&p).starts_with(folder));
    if let Some((_, kind)) = known.filter(|_| !p.contains("other gun sounds")) {
        return *kind;
    }
    let has = |words: &[&str]| words.iter().any(|w| p.contains(w));
    if has(&["other gun sounds"]) {
        Kind::Other
    } else if has(&["ragdoll"]) {
        Kind::Ragdoll
    } else if has(&["footstep"]) {
        Kind::Footsteps
    } else if has(&["headshot"]) && !has(&["gunshot"]) {
        Kind::Headshots
    } else if has(&["reload"]) {
        Kind::Reloads
    } else if has(&["gunshot"]) {
        Kind::Guns
    } else {
        Kind::Other
    }
}

struct Found {
    path: PathBuf,
    kind: Kind,
    /// Folder it is in, which is usually the pack it came from.
    from: String,
    stamp: String,
}

fn walk(root: &Path, folder: &Path, depth: usize, out: &mut Vec<Found>) {
    for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if out.len() >= MAX_SOUNDS {
            return;
        }
        let path = item.path();
        let Ok(meta) = item.metadata() else { continue };
        if meta.is_dir() {
            if depth < MAX_DEPTH {
                walk(root, &path, depth + 1, out);
            }
        } else if is_sound(&path) {
            let kind = guess(path.strip_prefix(root).unwrap_or(&path));
            out.push(Found { kind, from: file_name(folder), stamp: files::stamp(&meta), path });
        }
    }
}

impl Studio {
    pub(crate) fn library(&self) -> Vec<Item> {
        let favourites = self.favourites();
        let mut all = self.my_items();
        all.extend(sound_forge::builtins().iter().map(|b| {
            let sounds = builtin_ids(b);
            Item {
                id: format!("builtin:{}/{}", b.kind.key(), b.name),
                name: b.name.to_string(),
                kind: b.kind,
                group: b.group.map(String::from),
                source: Origin::Builtin,
                from: b.about.to_string(),
                traits: self.known_traits(&sounds[0], None),
                sounds,
                favourite: false,
            }
        }));
        all.extend(self.popular_items());
        all.extend(self.folder_items());
        for item in &mut all {
            item.favourite = favourites.contains(&item.id);
        }
        all.sort_by(|a, b| {
            (a.kind, a.source).cmp(&(b.kind, b.source)).then_with(|| {
                // Built-ins say how they sound there, which is no order.
                let from =
                    if a.source == Origin::Folder { natural(&a.from, &b.from) } else { std::cmp::Ordering::Equal };
                from.then_with(|| natural(&a.name, &b.name))
            })
        });
        all
    }

    fn my_items(&self) -> Vec<Item> {
        let mut out = Vec::new();
        for kind in Kind::ALL {
            for path in list(&self.places.mine().join(kind.key())) {
                out.extend(self.my_item(kind, &path));
            }
        }
        out
    }

    fn popular_items(&self) -> impl Iterator<Item = Item> + '_ {
        let all = popular_sounds::packs().iter().flat_map(|p| p.sounds.iter().map(move |s| (p, s)));
        all.map(|(pack, s)| {
            let sounds = s.ids();
            Item {
                id: s.id(),
                name: s.name.clone(),
                kind: s.kind,
                group: s.group.clone(),
                source: Origin::Popular,
                from: pack.name.clone(),
                traits: self.known_traits(&sounds[0], None),
                sounds,
                favourite: false,
            }
        })
    }

    /// `None` when there is no sound in it.
    fn my_item(&self, kind: Kind, path: &Path) -> Option<Item> {
        let id = my_id(kind, &file_name(path));
        let (name, sounds) = if path.is_dir() {
            let takes = list(path).into_iter().filter(|p| p.is_file() && is_sound(p));
            (file_name(path), takes.map(|p| format!("{id}/{}", file_name(&p))).collect())
        } else {
            (stem(path), Vec::from_iter(is_sound(path).then(|| id.clone())))
        };
        let traits = self.known_traits(sounds.first()?, None);
        Some(Item {
            id,
            name,
            kind,
            group: None,
            source: Origin::Mine,
            from: "Your sounds".into(),
            sounds,
            traits,
            favourite: false,
        })
    }

    fn folder_items(&self) -> Vec<Item> {
        let mut found = Vec::new();
        for folder in std::iter::once(self.places.extracted()).chain(self.settings().folders) {
            walk(&folder, &folder, 0, &mut found);
        }
        let mut seen = HashSet::new();
        let new = found.into_iter().filter(|f| seen.insert(f.path.clone()));
        new.map(|f| {
            let id = f.path.to_string_lossy().into_owned();
            Item {
                name: stem(&f.path),
                kind: f.kind,
                group: None,
                source: Origin::Folder,
                from: f.from,
                sounds: vec![id.clone()],
                traits: self.known_traits(&id, Some(&f.stamp)),
                favourite: false,
                id,
            }
        })
        .collect()
    }

    /// Where a library id or path is on the disk.
    pub(crate) fn path_of(&self, id: &str) -> Option<PathBuf> {
        if let Some(rest) = id.strip_prefix("my:") {
            let safe = Path::new(rest).components().all(|c| matches!(c, Component::Normal(_))) && !rest.contains(':');
            return safe.then(|| self.places.mine().join(rest));
        }
        let path = Path::new(id);
        path.is_absolute().then(|| path.to_path_buf())
    }

    pub(crate) fn add_sounds(&self, a: AddSounds) -> Result<Vec<Item>> {
        ensure!(!a.files.is_empty(), "there is no sound to add");
        // Everything is checked first, so a bad file does not leave half a set.
        for f in &a.files {
            if !is_sound(f) {
                bail!("{} is not a WAV, MP3, OGG, FLAC, M4A or AIFF file. Open videos on the Clips page", file_name(f));
            }
            sound_engine::load(f)?;
        }
        let copy = |from: &Path, to: &Path| {
            std::fs::copy(from, to).map(|_| ()).with_context(|| format!("could not copy {}", file_name(from)))
        };
        let folder = self.places.mine().join(a.kind.key());
        std::fs::create_dir_all(&folder).with_context(|| format!("could not make {}", folder.display()))?;
        let added = match a.set {
            Some(name) => {
                let set = self.free_place(a.kind, &name, "");
                std::fs::create_dir_all(&set)?;
                for (i, f) in a.files.iter().enumerate() {
                    copy(f, &set.join(format!("{}.{}", i + 1, ending(f))))?;
                }
                vec![set]
            }
            None => {
                let copies = a.files.iter().map(|f| {
                    let to = self.free_place(a.kind, &stem(f), &ending(f));
                    copy(f, &to).map(|_| to)
                });
                copies.collect::<Result<_>>()?
            }
        };
        self.items_at(a.kind, &added)
    }

    /// A path in the library that nothing has yet. Without an `ending` it is
    /// for a set. Names are compared without endings, so `Coin.mp3` does not
    /// sit next to `Coin.wav` under one name.
    fn free_place(&self, kind: Kind, name: &str, ending: &str) -> PathBuf {
        let folder = self.places.mine().join(kind.key());
        let taken: HashSet<String> =
            list(&folder).iter().map(|p| if p.is_dir() { file_name(p) } else { stem(p) }.to_lowercase()).collect();
        let name = files::free_name(&safe_name(name), &|n| taken.contains(&n.to_lowercase()));
        folder.join(if ending.is_empty() { name } else { format!("{name}.{ending}") })
    }

    fn items_at(&self, kind: Kind, paths: &[PathBuf]) -> Result<Vec<Item>> {
        paths.iter().map(|p| self.my_item(kind, p).context("the sound was saved but cannot be found")).collect()
    }

    pub(crate) fn save_sound(&self, a: SaveSound) -> Result<Item> {
        ensure!(!a.name.trim().is_empty(), "give the sound a name");
        let sounds = a.sources.iter().map(|s| Ok(self.finished(s)?.to_sound().to_wav())).collect::<Result<Vec<_>>>()?;
        self.keep(a.kind, &a.name, &sounds)
    }

    /// Saves finished WAVs in the library. Several become a set.
    pub(crate) fn keep(&self, kind: Kind, name: &str, wavs: &[Vec<u8>]) -> Result<Item> {
        let place = match wavs {
            [] => bail!("there is no sound to save"),
            [one] => {
                let file = self.free_place(kind, name, "wav");
                files::write(&file, one)?;
                file
            }
            many => {
                let set = self.free_place(kind, name, "");
                for (i, wav) in many.iter().enumerate() {
                    files::write(&set.join(format!("{}.wav", i + 1)), wav)?;
                }
                set
            }
        };
        Ok(self.items_at(kind, &[place])?.remove(0))
    }

    /// Saves a sound out of a pack, unless the very same one is there already.
    /// A pack can have dozens of steps, so those become one set.
    /// Files that are new are added to `new`.
    pub(crate) fn keep_from(
        &self,
        pack: &str,
        kind: Kind,
        name: &str,
        ending: &str,
        data: &[u8],
        new: &mut Vec<PathBuf>,
    ) -> Result<String> {
        let (set, name) = match kind {
            Kind::Footsteps => (safe_name(&format!("{pack} steps")) + "/", safe_name(name)),
            _ => (String::new(), safe_name(&format!("{name} ({pack})"))),
        };
        let folder = self.places.mine().join(kind.key()).join(&set);
        let numbered = (2..).map(|n| format!("{name} {n}"));
        for name in std::iter::once(name.clone()).chain(numbered) {
            let file = folder.join(format!("{name}.{ending}"));
            let id = my_id(kind, &format!("{set}{name}.{ending}"));
            match files::read_patiently(&file) {
                Ok(there) if there == data => return Ok(id),
                Ok(_) => continue,
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    files::write(&file, data)?;
                    new.push(file);
                    return Ok(id);
                }
                // It is there and could be another sound, so it stays.
                Err(e) if !file.try_exists().unwrap_or(false) => {
                    return Err(e).with_context(|| format!("could not look at {}", file.display()))
                }
                Err(_) => continue,
            }
        }
        unreachable!("the numbers do not end")
    }

    /// Saves a sound that came inside a shared pack. Its path there says what it is.
    pub(crate) fn keep_shared(&self, pack: &str, inside: &str, data: &[u8], new: &mut Vec<PathBuf>) -> Result<String> {
        let path = Path::new(inside);
        ensure!(is_sound(path), "the pack has a file in it that is not a sound: {inside}");
        let kind = path.components().find_map(|c| {
            let c = c.as_os_str().to_string_lossy();
            Kind::ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(&c))
        });
        self.keep_from(pack, kind.unwrap_or_else(|| guess(path)), &stem(path), &ending(path), data, new)
    }

    /// Runs `work`, which saves sounds. If it fails, they are taken out again.
    pub(crate) fn all_or_nothing<T>(&self, work: impl FnOnce(&mut Vec<PathBuf>) -> Result<T>) -> Result<T> {
        let mut new = Vec::new();
        let result = work(&mut new);
        if result.is_err() {
            for file in &new {
                let _ = std::fs::remove_file(file);
                // Only works when nothing else is in it.
                let _ = file.parent().filter(|p| *p != self.places.mine()).map(std::fs::remove_dir);
            }
        }
        result
    }

    pub(crate) fn rename_item(&self, a: Rename) -> Result<Item> {
        ensure!(!a.name.trim().is_empty(), "give the sound a name");
        let (kind, old) = split_id(&a.id)?;
        let folder = self.places.mine().join(kind.key());
        let from = folder.join(old);
        ensure!(from.exists(), "that sound is not there any more");
        let name = safe_name(&a.name);
        let new = if from.is_dir() { name.clone() } else { format!("{name}.{}", ending(&from)) };
        if new != old {
            // Changing only the capitals is not a clash with itself.
            let mut others = list(&folder).into_iter().filter(|p| *p != from);
            let clash = others.any(|p| if p.is_dir() { file_name(&p) } else { stem(&p) }.eq_ignore_ascii_case(&name));
            ensure!(!clash, "there is already a sound called {name}");
            std::fs::rename(&from, folder.join(&new)).with_context(|| format!("could not rename {old}"))?;
            let id = my_id(kind, &new);
            if let Err(e) = self.rename_in_packs(&a.id, &id) {
                // Back to how it was, so no pack points at a file that is gone.
                let _ = std::fs::rename(folder.join(&new), &from);
                let _ = self.rename_in_packs(&id, &a.id);
                return Err(e);
            }
            self.move_favourite(&a.id, Some(id));
            self.forget_sounds();
        }
        Ok(self.items_at(kind, &[folder.join(new)])?.remove(0))
    }

    pub(crate) fn delete_item(&self, a: ById) -> Result<()> {
        let (kind, name) = split_id(&a.id)?;
        let path = self.places.mine().join(kind.key()).join(name);
        ensure!(path.exists(), "that sound is not there any more");
        if let Some(pack) = self.pack_using(&a.id)? {
            bail!("the pack \"{pack}\" uses this sound. Take it out of the pack first");
        }
        let failed = || format!("could not delete {name}");
        if path.is_dir() {
            for sound in list(&path).iter().filter(|p| p.is_file() && is_sound(p)) {
                std::fs::remove_file(sound).with_context(failed)?;
            }
            // Fails if other files are in it, which is fine: it is not listed any more.
            let _ = std::fs::remove_dir(&path);
        } else {
            std::fs::remove_file(&path).with_context(failed)?;
        }
        self.move_favourite(&a.id, None);
        // A new sound may take the same name.
        self.forget_sounds();
        Ok(())
    }

    /// The library item or added folder that a sound belongs to, if any.
    pub(crate) fn known_file(&self, id: &str) -> Option<PathBuf> {
        let path = self.path_of(id)?;
        let folders = [self.places.mine(), self.places.extracted()].into_iter().chain(self.settings().folders);
        let known = folders.into_iter().any(|f| inside(&path, &f));
        (known && path.exists()).then_some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{call, fails, wav, Temp};
    use serde_json::json;

    #[test]
    fn kinds_come_from_folder_names() {
        for (path, want) in [
            ("headshots/coin.wav", Kind::Headshots),
            ("ragdoll/skeleton.wav", Kind::Ragdoll),
            ("reloads/My headshot pack/pistols mag in 1.wav", Kind::Reloads),
            ("footsteps/Better headshots - v2/step 1.wav", Kind::Footsteps),
            ("gunshots/Better headshots/Pistol 1.wav", Kind::Guns),
            ("gunshots/Some pack/other gun sounds/weapons 1.wav", Kind::Other),
            ("Headshot footsteps/1.wav", Kind::Footsteps),
            ("boom.wav", Kind::Other),
        ] {
            assert_eq!(guess(Path::new(path)), want, "{path}");
        }
    }

    #[test]
    fn unsafe_ids_are_refused() {
        assert_eq!(split_id("my:guns/A b.wav").unwrap(), (Kind::Guns, "A b.wav"));
        for bad in [
            "my:guns/../x.wav",
            "my:guns/a/b.wav",
            "my:guns/",
            "my:guns/..",
            "my:nope/a.wav",
            "builtin:guns/A",
            "my:guns/C:x",
            "C:\\a.wav",
        ] {
            assert!(split_id(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn lists_only_sounds_and_each_once() {
        let t = Temp::new();
        let folder = t.other_folder("sounds");
        std::fs::create_dir_all(folder.join("headshots")).unwrap();
        for f in ["headshots/b.WAV", "a.mp3", "notes.txt", "clip.mp4"] {
            std::fs::write(folder.join(f), "").unwrap();
        }
        t.write("extracted/footsteps/Loud/step 10.wav", b"");
        t.write("extracted/footsteps/Loud/step 2.wav", b"");
        t.write("presets/guns/Deep.wav", b"");
        t.write("presets/footsteps/Boots/1.wav", b"");
        t.write("presets/footsteps/Boots/2.wav", b"");
        t.write("presets/footsteps/Empty/notes.txt", b"");
        let s = t.studio();
        call(&s, "add_folder", json!({ "folder": folder }));
        // The same sounds again, through the folder above.
        call(&s, "add_folder", json!({ "folder": folder.join("headshots") }));
        let items = s.library();
        let own = |i: &&Item| !matches!(i.source, Origin::Builtin | Origin::Popular);
        let mine: Vec<_> = items.iter().filter(own).collect();
        let short: Vec<_> = mine.iter().map(|i| (i.name.as_str(), i.kind, i.source, i.from.as_str())).collect();
        assert_eq!(
            short,
            [
                ("Deep", Kind::Guns, Origin::Mine, "Your sounds"),
                ("b", Kind::Headshots, Origin::Folder, "headshots"),
                ("Boots", Kind::Footsteps, Origin::Mine, "Your sounds"),
                ("step 2", Kind::Footsteps, Origin::Folder, "Loud"),
                ("step 10", Kind::Footsteps, Origin::Folder, "Loud"),
                ("a", Kind::Other, Origin::Folder, "sounds"),
            ]
        );
        assert_eq!(mine[2].sounds, ["my:footsteps/Boots/1.wav", "my:footsteps/Boots/2.wav"]);
    }

    #[test]
    fn adding_keeps_the_format_and_numbers_the_names() {
        let t = Temp::new();
        let folder = t.other_folder("in");
        std::fs::write(folder.join("Coin.wav"), wav(0.1)).unwrap();
        std::fs::write(folder.join("Bad.wav"), "rubbish").unwrap();
        std::fs::write(folder.join("Clip.mp4"), "video").unwrap();
        let s = t.studio();
        let add = |files: &[&str], set: Option<&str>| {
            let files: Vec<_> = files.iter().map(|f| folder.join(f)).collect();
            json!({ "kind": "headshots", "files": files, "set": set })
        };
        assert_eq!(call(&s, "add_sounds", add(&["Coin.wav"], None))[0]["id"], "my:headshots/Coin.wav");
        assert_eq!(call(&s, "add_sounds", add(&["Coin.wav"], None))[0]["id"], "my:headshots/Coin 2.wav");
        let set = call(&s, "add_sounds", add(&["Coin.wav", "Coin.wav"], Some("coin")));
        assert_eq!(set[0]["sounds"], json!(["my:headshots/coin 3/1.wav", "my:headshots/coin 3/2.wav"]));
        assert_eq!(std::fs::read(t.path("presets/headshots/Coin.wav")).unwrap(), wav(0.1));

        assert!(fails(&s, "add_sounds", add(&["Coin.wav", "Bad.wav"], None)).contains("Bad.wav"));
        assert!(fails(&s, "add_sounds", add(&["Clip.mp4"], None)).contains("on the Clips page"));
        assert_eq!(s.my_items().len(), 3);
    }

    /// Another program has a sound of the library open while a pack is imported.
    #[cfg(windows)]
    #[test]
    fn a_sound_that_cannot_be_read_is_not_replaced() {
        use std::os::windows::fs::OpenOptionsExt;
        let t = Temp::new();
        t.write("presets/guns/Shot (P).wav", b"the player's own");
        let (s, mut new) = (t.studio(), vec![]);
        // Windows lets others replace this file, but not read it.
        const DELETE: u32 = 4;
        let file = t.path("presets/guns/Shot (P).wav");
        let held = std::fs::OpenOptions::new().read(true).share_mode(DELETE).open(&file).unwrap();
        let id = s.keep_from("P", Kind::Guns, "Shot", "wav", b"from the pack", &mut new).unwrap();
        assert_eq!((id.as_str(), new.len()), ("my:guns/Shot (P) 2.wav", 1));
        drop(held);
        assert_eq!(std::fs::read(&file).unwrap(), b"the player's own");
        assert_eq!(std::fs::read(&new[0]).unwrap(), b"from the pack");
        assert_eq!(s.keep_from("P", Kind::Guns, "Shot", "wav", b"from the pack", &mut new).unwrap(), id);
    }

    #[test]
    fn saves_finished_sounds() {
        let t = Temp::new();
        let s = t.studio();
        let source = t.other_folder("in").join("a.wav");
        std::fs::write(&source, wav(0.5)).unwrap();
        let cut = json!({ "file": source, "edit": { "end": 0.2 } });
        let item = call(&s, "save_sound", json!({ "kind": "guns", "name": "Cut: it", "sources": [cut] }));
        assert_eq!((item["id"].as_str(), item["name"].as_str()), (Some("my:guns/Cut_ it.wav"), Some("Cut_ it")));
        let saved = sound_engine::load(&t.path("presets/guns/Cut_ it.wav")).unwrap();
        assert!((saved.samples.len() as f32 / saved.rate as f32 - 0.2).abs() < 0.01);
        assert!(fails(&s, "save_sound", json!({ "kind": "guns", "name": " ", "sources": [cut] })).contains("name"));
        assert!(fails(&s, "save_sound", json!({ "kind": "guns", "name": "x", "sources": [] })).contains("no sound"));
    }

    #[test]
    fn renaming_follows_into_packs_and_favourites() {
        let t = Temp::new();
        t.write("presets/guns/Old.wav", &wav(0.1));
        t.write("presets/guns/Other.wav", &wav(0.1));
        t.write("presets/footsteps/Boots/1.wav", &wav(0.1));
        let s = t.studio();
        let changes = json!([
            { "gun": "WEAPON_PISTOL", "sounds": ["my:guns/Old.wav", { "layers": [{ "file": "my:guns/Old.wav" }] }] },
            { "slot": "footsteps", "sounds": ["my:footsteps/Boots/1.wav"] },
        ]);
        let pack = call(&s, "create_pack", json!({ "name": "P", "changes": changes }));
        call(&s, "set_favourite", json!({ "id": "my:guns/Old.wav", "on": true }));

        assert!(fails(&s, "rename_item", json!({ "id": "my:guns/Old.wav", "name": "other" })).contains("already"));
        let item = call(&s, "rename_item", json!({ "id": "my:guns/Old.wav", "name": "New" }));
        assert_eq!(item["id"], "my:guns/New.wav");
        call(&s, "rename_item", json!({ "id": "my:footsteps/Boots", "name": "BOOTS" }));
        let spec = call(&s, "open_pack", json!({ "id": pack["id"] }));
        assert_eq!(
            spec["changes"][0]["sounds"],
            json!(["my:guns/New.wav", { "layers": [{ "file": "my:guns/New.wav" }] }])
        );
        assert_eq!(spec["changes"][1]["sounds"], json!(["my:footsteps/BOOTS/1.wav"]));
        assert_eq!(s.favourites().into_iter().collect::<Vec<_>>(), ["my:guns/New.wav"]);
    }

    #[test]
    fn deletes_only_your_own_unused_sounds() {
        let t = Temp::new();
        t.write("presets/guns/Used.wav", &wav(0.1));
        t.write("presets/guns/Free.wav", &wav(0.1));
        t.write("presets/footsteps/Boots/1.wav", &wav(0.1));
        t.write("presets/footsteps/Boots/notes.txt", b"keep");
        let s = t.studio();
        call(
            &s,
            "create_pack",
            json!({ "name": "Loud", "changes": [{ "slot": "headshot", "sounds": ["my:guns/Used.wav"] }] }),
        );
        assert!(fails(&s, "delete_item", json!({ "id": "my:guns/Used.wav" })).contains("\"Loud\""));
        assert!(
            fails(&s, "delete_item", json!({ "id": t.path("presets/guns/Free.wav") })).contains("not one of your own")
        );
        call(&s, "delete_item", json!({ "id": "my:guns/Free.wav" }));
        call(&s, "delete_item", json!({ "id": "my:footsteps/Boots" }));
        assert!(!t.path("presets/guns/Free.wav").exists());
        assert!(t.path("presets/footsteps/Boots/notes.txt").exists());
        assert_eq!(s.my_items().len(), 1);
        assert!(fails(&s, "delete_item", json!({ "id": "my:guns/Free.wav" })).contains("not there"));
    }
    #[test]
    fn long_names_can_be_renamed_and_deleted() {
        let t = Temp::new();
        let s = t.studio();
        t.write("presets/guns/A.wav", &wav(0.1));
        let renamed = call(&s, "rename_item", json!({ "id": "my:guns/A.wav", "name": "long name ".repeat(20) }));
        let id = renamed["id"].as_str().unwrap();
        assert!(id.len() > 80, "{id}");
        let again = call(&s, "rename_item", json!({ "id": id, "name": "B" }));
        call(&s, "delete_item", json!({ "id": again["id"] }));
        assert!(!t.path("presets/guns/B.wav").exists());
        assert!(
            split_id("my:guns/..").is_err() && split_id("my:guns/a:b.wav").is_err() && split_id("my:guns/a/b").is_err()
        );
    }
}
