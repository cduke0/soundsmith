//! The whole game as one list of files, in the order the game loads them. Of
//! files with the same name, the last one counts.

use crate::keep::enter;
use anyhow::{Context, Result};
use gta_archive::{Keys, Place, Volume, VolumeFile};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const UPDATE: &str = "update/update.rpf";
const PACKS: &str = "update/x64/dlcpacks";
/// The archive of the base game that holds its oldest packs.
const OLD_PACKS: &str = "x64w.rpf";
/// More would only make a hard disk jump around.
const THREADS: usize = 8;

/// Hears how far a long look through the game has come, from 0 to 1. Threads
/// finish out of order, so a smaller number can follow a larger one.
pub type Told<'a> = &'a (dyn Fn(f32) + Sync);

pub struct Game<'k> {
    keys: &'k Keys,
    /// From the game's folder, with `/`.
    pub names: Vec<String>,
    volumes: Vec<Volume>,
    /// Archives, each with the folder in it that counts at that point.
    layers: Vec<(usize, String)>,
}

/// A model, texture dictionary or animation.
pub struct Found<'a> {
    pub archive: usize,
    /// What it is in, an archive or a folder.
    pub folder: &'a str,
    pub name: &'a str,
    pub place: Place,
}

impl<'k> Game<'k> {
    pub fn open(folder: &Path, keys: &'k Keys, told: Told) -> Result<Self> {
        let mut names: Vec<String> = ('a'..='w').map(|c| format!("x64{c}.rpf")).collect();
        // A copy of the game without all of its parts still has some models.
        names.retain(|n| folder.join(n).is_file());
        names.push(UPDATE.to_string());
        let mut layers: Vec<_> = (0..names.len()).map(|i| (i, String::new())).collect();

        let update = Volume::open(&folder.join(UPDATE), keys, &|_| false)?;
        let (old, latest) = (names.iter().position(|n| n == OLD_PACKS), names.len() - 1);
        for pack in packs(&update, keys)? {
            layers.extend(old.map(|old| (old, format!("dlcpacks/{pack}/"))));
            for path in pack_archives(&folder.join(PACKS).join(&pack))? {
                layers.push((names.len(), String::new()));
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                names.push(format!("{PACKS}/{pack}/{name}"));
            }
            layers.push((latest, format!("dlc_patch/{pack}/")));
        }
        let volumes = each(&names, counted(names.len(), told, |name| Volume::open(&folder.join(name), keys, &enter)))?;
        Ok(Game { keys, names, volumes, layers })
    }

    fn list<'a, T: 'a>(
        &'a self,
        of: fn(&Volume) -> &[T],
        path: fn(&T) -> &str,
    ) -> impl Iterator<Item = (usize, &'a T)> {
        self.layers.iter().flat_map(move |(archive, folder)| {
            // Packs inside an archive only count when it is their turn.
            let here = move |f: &&T| match folder.as_str() {
                "" => !["dlcpacks/", "dlc_patch/"].iter().any(|packs| path(f).starts_with(packs)),
                folder => path(f).starts_with(folder),
            };
            of(&self.volumes[*archive]).iter().filter(here).map(|f| (*archive, f))
        })
    }

    pub fn resources(&self) -> impl Iterator<Item = Found<'_>> {
        self.list(|v| &v.resources, |f| &f.path).map(|(archive, f)| {
            let mut parts = f.path.rsplit('/');
            let (name, folder) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
            Found { archive, folder, name, place: f.place }
        })
    }

    pub fn resource(&self, archive: usize, place: Place) -> Result<Vec<u8>> {
        self.volumes[archive].read_resource(place)
    }

    /// The files that are not models or the like and that `wanted` picks by
    /// name, in order.
    pub fn settings(&self, wanted: impl Fn(&str) -> bool, told: Told) -> Result<Vec<Vec<u8>>> {
        let all = self.list(|v| &v.files, |f: &VolumeFile| &f.path);
        let all: Vec<_> = all.filter(|(_, f)| wanted(f.name())).collect();
        let read = |(archive, f): &(usize, &VolumeFile)| {
            self.volumes[*archive].read(f, self.keys).with_context(|| f.path.clone())
        };
        each(&all, counted(all.len(), told, read))
    }
}

/// The packs in the order the game loads them.
fn packs(update: &Volume, keys: &Keys) -> Result<Vec<String>> {
    let list = update.files.iter().find(|f| f.path == "common/data/dlclist.xml");
    let text = update.read(list.context("update.rpf has no DLC list")?, keys)?;
    let text = String::from_utf8_lossy(&text);
    let doc = roxmltree::Document::parse(text.trim_start_matches('\u{feff}'))?;
    let items = doc.descendants().filter(|n| n.has_tag_name("Item")).filter_map(|n| n.text());
    Ok(items.filter_map(|t| t.trim().trim_end_matches('/').rsplit('/').next()).map(str::to_lowercase).collect())
}

/// `dlc.rpf`, `dlc1.rpf` and so on. The oldest packs have none here.
fn pack_archives(folder: &Path) -> Result<Vec<PathBuf>> {
    let Ok(list) = std::fs::read_dir(folder) else { return Ok(vec![]) };
    let mut out = list.map(|e| Ok(e?.path())).collect::<Result<Vec<_>>>()?;
    out.retain(|p| {
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        name.starts_with("dlc") && name.ends_with(".rpf")
    });
    out.sort();
    Ok(out)
}

/// The same work, telling after every item how many of `all` are done.
pub fn counted<'a, T, R>(
    all: usize,
    told: Told<'a>,
    work: impl Fn(&T) -> R + Sync + 'a,
) -> impl Fn(&T) -> R + Sync + 'a {
    let done = AtomicUsize::new(0);
    move |item: &T| {
        let result = work(item);
        told((done.fetch_add(1, Ordering::Relaxed) + 1) as f32 / all as f32);
        result
    }
}

/// Runs `work` on every item, spread over a few threads, and keeps the order of
/// the results.
pub fn each<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> Result<R> + Sync) -> Result<Vec<R>> {
    let next = AtomicUsize::new(0);
    let run = || {
        let mut mine = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(i) else { return mine };
            mine.push((i, work(item)));
        }
    };
    let mut done: Vec<_> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS.min(items.len())).map(|_| scope.spawn(run)).collect();
        threads.into_iter().flat_map(|t| t.join().expect("a scan thread stopped")).collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, r)| r).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn tells_how_far_it_is() {
        let heard = Mutex::new(Vec::new());
        let told = |done: f32| heard.lock().unwrap().push(done);
        let items: Vec<u32> = (0..40).collect();
        let doubled = each(&items, counted(items.len(), &told, |n| Ok(n * 2))).unwrap();
        assert_eq!((doubled.len(), doubled[39]), (40, 78));
        let mut heard = heard.into_inner().unwrap();
        heard.sort_by(f32::total_cmp);
        assert_eq!((heard.len(), heard[0], heard[39]), (40, 1.0 / 40.0, 1.0));
    }
}
