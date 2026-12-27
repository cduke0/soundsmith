//! Finds the game files of a pack in a zip, a folder or on their own.

use crate::MANAGED;
use anyhow::{bail, ensure, Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::Path;
use zip::ZipArchive;

/// How many folders deep to look.
const MOST_DEPTH: usize = 4;
/// Someone may choose a whole drive.
const MOST_ITEMS: usize = 50_000;
/// For all game files of a pack together. The originals are 160 MB.
const MOST_BYTES: u64 = 400 << 20;

/// The game files of one pack.
#[derive(Debug)]
pub(crate) struct Found {
    /// The name the game uses for each, and its contents.
    pub archives: Vec<(&'static str, Vec<u8>)>,
    pub problems: Vec<String>,
    /// Files beside them that are for the same game file, such as a copy.
    pub left_out: Vec<String>,
    /// Whether it is clear which of those was meant.
    pub sure: bool,
}

/// Which game file this is, going by its name. Downloads are often called
/// something like `RESIDENT (1).rpf`.
fn archive(name: &str) -> Option<&'static str> {
    let name = name.to_uppercase();
    let start = |a: &str| name.strip_prefix(a.trim_end_matches(".rpf")).map(|rest| rest.to_string());
    let after = |rest: &str| rest.starts_with(['.', ' ', '(', '-', '_']);
    MANAGED.into_iter().find(|a| name.ends_with(".RPF") && start(a).is_some_and(|rest| after(&rest)))
}

pub(crate) fn find(path: &Path) -> Result<Found> {
    if path.is_dir() {
        return in_folder(path);
    }
    let mut file = File::open(path).with_context(|| format!("could not open {}", path.display()))?;
    let mut start = Vec::new();
    (&mut file).take(6).read_to_end(&mut start)?;
    file.rewind()?;
    let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if start.starts_with(b"Rar!") || start.starts_with(b"7z\xBC\xAF") || ["rar", "7z"].contains(&ending.as_str()) {
        bail!("this is a .{ending} file. Unzip it first, then open the folder");
    }
    if start.starts_with(b"PK") {
        return in_zip(file);
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    ensure!(ending == "rpf", "choose a .zip file, a folder, or an .rpf file");
    let game_file =
        archive(&name).with_context(|| format!("{name} is not a file sound packs change. They are {}", names()))?;
    let archives = vec![(game_file, read(file, &mut { MOST_BYTES })?)];
    Ok(Found { archives, problems: vec![], left_out: vec![], sure: true })
}

fn names() -> String {
    let [first, second, third] = MANAGED;
    format!("{first}, {second} and {third}")
}

/// `room` is how many bytes there may still be.
fn read(from: impl Read, room: &mut u64) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    from.take(*room + 1).read_to_end(&mut data)?;
    ensure!(data.len() as u64 <= *room, "it is far too large for a sound file of the game");
    *room -= data.len() as u64;
    Ok(data)
}

/// Where a game file is.
struct Place<T> {
    /// Which one it is.
    kind: &'static str,
    folder: String,
    file: String,
    at: T,
}

impl<T> Place<T> {
    fn has_the_right_name(&self) -> bool {
        self.file.eq_ignore_ascii_case(self.kind)
    }
}

/// Picks one pack, and names the other folders with one. Files count as one
/// pack when they are in one folder, or when there is only one of each.
fn one_pack<T>(mut places: Vec<Place<T>>) -> (Vec<Place<T>>, Vec<String>) {
    let mut folders: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for p in &places {
        folders.entry(p.folder.clone()).or_default().insert(p.kind);
    }
    let kinds: BTreeSet<_> = places.iter().map(|p| p.kind).collect();
    if kinds.len() == folders.values().map(BTreeSet::len).sum::<usize>() {
        return (places, vec![]);
    }
    let mut order: Vec<_> = folders.into_iter().map(|(folder, kinds)| (folder, kinds.len())).collect();
    // The most complete one, and then the one that is the least deep.
    order.sort_by_key(|(folder, kinds)| (std::cmp::Reverse(*kinds), folder.matches('/').count()));
    let mut order = order.into_iter().map(|o| o.0);
    let first = order.next().unwrap_or_default();
    places.retain(|p| p.folder == first);
    (places, order.collect())
}

/// Reads one of each kind. With `RESIDENT - Copy.rpf` beside `RESIDENT.rpf` the
/// one with the right name is meant.
fn read_each<T>(mut places: Vec<Place<T>>, mut read: impl FnMut(&Place<T>) -> Result<Vec<u8>, String>) -> Found {
    places.sort_by_key(|p| (p.kind, !p.has_the_right_name(), p.file.clone()));
    let mut found = Found { archives: vec![], problems: vec![], left_out: vec![], sure: true };
    for same in places.chunk_by(|a, b| a.kind == b.kind) {
        found.left_out.extend(same[1..].iter().map(|p| p.file.clone()));
        found.sure &= same.len() == 1 || same.iter().filter(|p| p.has_the_right_name()).count() == 1;
        match read(&same[0]) {
            Ok(data) => found.archives.push((same[0].kind, data)),
            Err(problem) => found.problems.push(problem),
        }
    }
    found
}

fn in_zip(file: File) -> Result<Found> {
    let mut zip = ZipArchive::new(BufReader::new(file)).context("the zip is damaged or not complete")?;
    let mut places = Vec::new();
    for i in 0..zip.len() {
        let Some(Ok(path)) = zip.name_for_index(i) else { continue };
        let path = path.replace('\\', "/");
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
        // Zips made on a Mac have a second, empty copy of every file in here.
        if folder.starts_with("__MACOSX") {
            continue;
        }
        if let Some(kind) = archive(name) {
            places.push(Place { kind, folder: folder.to_string(), file: name.to_string(), at: i });
        }
    }
    if places.is_empty() {
        let inner =
            zip.file_names().flatten().any(|n| [".zip", ".rar", ".7z"].iter().any(|e| n.to_lowercase().ends_with(e)));
        ensure!(!inner, "there is another zip in this zip. Unzip it first, then open the folder");
        ensure!(zip.index_for_name("pack.json").is_none(), "this is a pack made with Soundsmith. Import it instead");
        bail!("there is no {} in this zip", names().replace(" and ", " or "));
    }
    let (places, others) = one_pack(places);
    let used = places.first().map(|p| p.folder.clone()).filter(|f| !f.is_empty());
    let mut room = MOST_BYTES;
    let mut found = read_each(places, |p| {
        let entry = zip.by_index(p.at).map_err(anyhow::Error::from);
        let problem = |e| format!("{} cannot be read from the zip ({e:#}). Try to unzip it first.", p.kind);
        entry.and_then(|e| read(e, &mut room)).map_err(problem)
    });
    if !others.is_empty() {
        found.problems.push(format!(
            "There are {} packs in this zip. This is the one in {}. For the others, unzip it and open their folders.",
            others.len() + 1,
            used.as_deref().unwrap_or("the zip itself")
        ));
    }
    Ok(found)
}

fn in_folder(folder: &Path) -> Result<Found> {
    let mut places = Vec::new();
    let mut open = vec![(folder.to_path_buf(), String::new(), 0)];
    let mut seen = 0;
    while let Some((at, name, depth)) = open.pop() {
        let mut items: Vec<_> = std::fs::read_dir(&at).into_iter().flatten().flatten().collect();
        items.sort_by_key(|i| i.file_name());
        seen += items.len();
        ensure!(seen <= MOST_ITEMS, "there is too much in this folder. Choose the folder of the pack itself");
        for item in items {
            let file = item.file_name().to_string_lossy().into_owned();
            // A link could lead back up, so those are left alone.
            let Ok(kind) = item.file_type() else { continue };
            if kind.is_dir() && depth < MOST_DEPTH {
                open.push((item.path(), format!("{name}{}{file}", if name.is_empty() { "" } else { "/" }), depth + 1));
            } else if let Some(game_file) = archive(&file).filter(|_| kind.is_file()) {
                places.push(Place { kind: game_file, folder: name.clone(), file, at: item.path() });
            }
        }
        // The files right here are what was chosen.
        if depth == 0 && !places.is_empty() {
            break;
        }
    }
    if places.is_empty() {
        bail!(
            "there is no {} in {}. If the pack is zipped, unzip it first",
            names().replace(" and ", " or "),
            folder.display()
        );
    }
    let (places, mut others) = one_pack(places);
    if !others.is_empty() {
        others.insert(0, places[0].folder.clone());
        let more = if others.len() > 6 { " and more" } else { "" };
        let list = others.iter().take(6).map(String::as_str).collect::<Vec<_>>().join(", ");
        bail!("there are {} packs in this folder: {list}{more}. Open one of them", others.len());
    }
    let mut room = MOST_BYTES;
    Ok(read_each(places, |p| {
        let file = File::open(&p.at).map_err(anyhow::Error::from);
        file.and_then(|f| read(f, &mut room)).map_err(|e| format!("{} could not be read: {e:#}.", p.kind))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;
    use zip::write::SimpleFileOptions;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("soundsmith-find-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&path).unwrap();
            Folder(path)
        }
        fn write(&self, path: &str, data: &[u8]) -> PathBuf {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, data).unwrap();
            path
        }
        fn zip(&self, files: &[&str]) -> PathBuf {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
            for name in files {
                zip.start_file(*name, SimpleFileOptions::default()).unwrap();
                zip.write_all(name.as_bytes()).unwrap();
            }
            self.write("pack.zip", &zip.finish().unwrap().into_inner())
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn what(found: &Found) -> Vec<(&str, String)> {
        found.archives.iter().map(|(n, d)| (*n, String::from_utf8_lossy(d).into_owned())).collect()
    }

    #[test]
    fn knows_pack_files_by_name() {
        for (name, want) in [
            ("RESIDENT.rpf", Some("RESIDENT.rpf")),
            ("resident (1).RPF", Some("RESIDENT.rpf")),
            ("WEAPONS_PLAYER.rpf", Some("WEAPONS_PLAYER.rpf")),
            ("pain.rpf", Some("PAIN.rpf")),
            ("STREAMED_RESIDENT.rpf", None),
            ("PAINTINGS.rpf", None),
            ("RESIDENT.txt", None),
        ] {
            assert_eq!(archive(name), want, "{name}");
        }
    }

    #[test]
    fn looks_inside_zips() {
        let f = Folder::new("zip");
        let found = find(&f.zip(&[
            "x/readme.txt",
            "x/sfx/RESIDENT.rpf",
            "x/sfx/WEAPONS_PLAYER.rpf",
            "__MACOSX/x/RESIDENT.rpf",
        ]))
        .unwrap();
        assert_eq!(
            what(&found),
            [("RESIDENT.rpf", "x/sfx/RESIDENT.rpf".into()), ("WEAPONS_PLAYER.rpf", "x/sfx/WEAPONS_PLAYER.rpf".into())]
        );
        assert!(found.problems.is_empty());
        // Names that try to leave the folder are only names here.
        assert_eq!(
            what(&find(&f.zip(&["../../RESIDENT.rpf"])).unwrap()),
            [("RESIDENT.rpf", "../../RESIDENT.rpf".into())]
        );
        let found = find(&f.zip(&["b/RESIDENT.rpf", "a/RESIDENT.rpf", "a/WEAPONS_PLAYER.rpf"])).unwrap();
        assert_eq!(found.archives.len(), 2);
        assert!(found.problems[0].contains("2 packs") && found.problems[0].contains("in a."), "{:?}", found.problems);
        let error = |files: &[&str]| find(&f.zip(files)).unwrap_err().to_string();
        assert!(error(&["a.txt"]).contains("there is no"));
        assert!(error(&["a/inner.rar"]).contains("Unzip it first"));
        assert!(error(&["pack.json"]).contains("Import"));
    }

    #[test]
    fn looks_inside_folders() {
        let f = Folder::new("folder");
        assert!(find(&f.0).unwrap_err().to_string().contains("there is no"));
        f.write("Pack/x64/audio/sfx/RESIDENT.rpf", b"r");
        f.write("Pack/other/WEAPONS_PLAYER.rpf", b"w");
        let found = find(&f.0).unwrap();
        assert_eq!(found.archives.len(), 2, "one of each is one pack");
        f.write("Second/RESIDENT.rpf", b"2");
        let error = find(&f.0).unwrap_err().to_string();
        assert!(error.contains("3 packs") && error.contains("Second"), "{error}");
        assert_eq!(what(&find(&f.0.join("Second")).unwrap()), [("RESIDENT.rpf", "2".into())]);
        f.write("RESIDENT.rpf", b"top");
        assert_eq!(what(&find(&f.0).unwrap()), [("RESIDENT.rpf", "top".into())]);
        assert_eq!(what(&find(&f.write("resident(2).rpf", b"one")).unwrap()), [("RESIDENT.rpf", "one".into())]);
    }

    #[test]
    fn a_copy_beside_a_file_is_not_taken_for_it() {
        let f = Folder::new("copies");
        for name in ["RESIDENT (1).rpf", "RESIDENT - Copy.rpf", "RESIDENT.rpf", "WEAPONS_PLAYER.rpf"] {
            f.write(name, name.as_bytes());
        }
        let found = find(&f.0).unwrap();
        let right =
            [("RESIDENT.rpf", "RESIDENT.rpf".to_string()), ("WEAPONS_PLAYER.rpf", "WEAPONS_PLAYER.rpf".to_string())];
        assert_eq!(what(&found), right);
        assert_eq!(found.left_out, ["RESIDENT (1).rpf", "RESIDENT - Copy.rpf"]);
        assert!(found.sure && found.problems.is_empty());
        // The same in a zip, whatever comes first in it.
        let zip = f.zip(&["RESIDENT - Copy.rpf", "WEAPONS_PLAYER.rpf", "RESIDENT.rpf"]);
        let found = find(&zip).unwrap();
        assert_eq!(what(&found), right);
        assert!(found.sure && found.left_out == ["RESIDENT - Copy.rpf"]);
        let found = find(&f.zip(&["RESIDENT (1).rpf", "RESIDENT (2).rpf"])).unwrap();
        assert!(!found.sure && found.archives.len() == 1, "it could be either");
    }

    #[test]
    fn says_what_to_do_with_other_files() {
        let f = Folder::new("other");
        for (name, data, want) in [
            ("a.rar", &b"Rar!\x1a\x07"[..], "Unzip it first"),
            ("a.7z", b"7z\xBC\xAF\x27\x1C", "Unzip it first"),
            ("a.txt", b"hello", "choose a .zip"),
            ("a.zip", b"PK\x03\x04", "damaged"),
            ("OTHER.rpf", b"x", "not a file sound packs change"),
        ] {
            let error = format!("{:#}", find(&f.write(name, data)).unwrap_err());
            assert!(error.contains(want), "{name}: {error}");
        }
    }

    #[test]
    fn all_files_together_have_one_limit() {
        let mut room = 10;
        assert_eq!(read(&[1; 6][..], &mut room).unwrap().len(), 6);
        assert!(read(&[1; 5][..], &mut room).unwrap_err().to_string().contains("too large"));
        assert_eq!(read(&[1; 4][..], &mut room).unwrap().len(), 4);
    }
}
