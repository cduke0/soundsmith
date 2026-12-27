//! Building, installing, opening and sharing packs.

use crate::game::{library, Game};
use anyhow::{bail, ensure, Context, Result};
use pack_builder::backup::{ensure_backup, ensure_backup_of};
use pack_builder::open::Changed;
use pack_builder::{build_with, install as put, open as opening, share, PackSpec, Report, MANAGED};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use studio::{Reply, Studio};

fn make(game: &Game, spec: &PackSpec) -> Result<Report> {
    let originals = ensure_backup_of(&game.folder, &game.backup, &spec.archives())?;
    let keys = game.keys()?;
    let sources = game.sources(&keys);
    build_with(spec, &originals, &game.map(&keys)?, &keys, &sources, &|_, _| {})
}

/// Packs built without a folder of their own. The app's `built` folder has what
/// is in the game, so building may not change it.
fn finished(data: &Path) -> PathBuf {
    data.join("finished")
}

/// The packs in there, the one that was built last first.
fn all_built(data: &Path) -> Vec<PathBuf> {
    let folders = std::fs::read_dir(finished(data)).into_iter().flatten().flatten().map(|f| f.path());
    let built = |folder: &Path| {
        let files = MANAGED.iter().filter_map(|n| folder.join(n).metadata().ok()?.modified().ok());
        files.max()
    };
    let mut all: Vec<_> = folders.filter_map(|f| Some((built(&f)?, f))).collect();
    all.sort_by(|a, b| b.cmp(a));
    all.into_iter().map(|f| f.1).collect()
}

/// A finished pack can take over 100 MB, so only the last few stay.
const KEPT: usize = 3;

/// Gives back the folders it removed. Files that `build` did not write stay.
fn tidy(data: &Path) -> Vec<PathBuf> {
    let mut old: Vec<_> = all_built(data).into_iter().skip(KEPT).collect();
    old.retain(|folder| {
        MANAGED.iter().for_each(|name| drop(std::fs::remove_file(folder.join(name))));
        std::fs::remove_dir(folder).is_ok()
    });
    old
}

pub fn build(game: &Game, pack: &Path, out: Option<PathBuf>) -> Result<()> {
    let spec = PackSpec::load(pack)?;
    let own_folder = out.is_none();
    // The app shows the name of the folder when the pack is in the game.
    let out = &out.unwrap_or_else(|| finished(&game.data).join(safe(&spec.name)));
    let report = make(game, &spec)?;
    std::fs::create_dir_all(out).with_context(|| format!("could not make {}", out.display()))?;
    for name in MANAGED {
        let path = out.join(name);
        match report.archives.iter().find(|a| a.0 == name) {
            Some((_, data)) => {
                std::fs::write(&path, data).with_context(|| format!("could not save {}", path.display()))?
            }
            // Left over from an earlier pack.
            None if path.exists() => std::fs::remove_file(path)?,
            None => {}
        }
    }
    println!("Built \"{}\" in {}", spec.name, out.display());
    for line in &report.changed {
        println!("  {line}");
    }
    for note in &report.notes {
        println!("Note: {note}");
    }
    println!("Every sound was checked. The game has not been changed.");
    if own_folder {
        for old in tidy(&game.data) {
            println!("Removed an older build to save space: {}", old.display());
        }
    }
    Ok(())
}

pub fn install(game: &Game, pack: Option<PathBuf>) -> Result<()> {
    let pack = match pack {
        Some(pack) => pack,
        None => all_built(&game.data)
            .into_iter()
            .next()
            .context("there is no finished pack yet. Use `build` first, or give its folder")?,
    };
    if game.backup == game.data.join("backup") {
        // The app does it, so that it knows what is in the game.
        let app = Studio::new(game.data.clone(), Some(game.folder.clone()));
        if let Some(problem) = ask(&app, "start", json!({}))?["problem"].as_str() {
            bail!("{problem}");
        }
        let opened = ask(&app, "inspect_pack", json!({ "path": pack }))?;
        for problem in opened["problems"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            println!("Problem: {problem}");
        }
        ask(&app, "install_opened", json!({ "token": opened["token"] }))?;
    } else {
        // The app only uses its own backup.
        let originals = ensure_backup(&game.folder, &game.backup)?;
        let keys = game.keys()?;
        let opened = opening::open(&pack, &originals, &game.map(&keys)?, &keys)?;
        opened.problems.iter().for_each(|problem| println!("Problem: {problem}"));
        ensure!(!opened.archives.is_empty(), "this pack is not complete, so it cannot go in as it is");
        let some = opened.to_install().next().is_some();
        ensure!(some, "every file in this pack is the game's own, so there is nothing to put in");
        let checked = game.data.join(format!("installing-{}", std::process::id()));
        let written = opened.to_install().try_for_each(|(name, data)| write(&checked.join(name), data));
        let done = written.and_then(|()| put::install(&checked, &game.folder, &game.backup));
        let _ = std::fs::remove_dir_all(&checked);
        done?;
    }
    println!("Installed {}. Use `restore` to undo.", pack.display());
    Ok(())
}

fn ask(app: &Studio, command: &str, args: Value) -> Result<Value> {
    match app.call(command, args)? {
        Reply::Json(value) => Ok(value),
        Reply::Bytes(_) => bail!("the app gave a strange answer"),
    }
}

pub fn restore(game: &Game) -> Result<()> {
    put::restore(&game.folder, &game.backup)?;
    println!("The original sounds are back.");
    Ok(())
}

pub fn status(game: &Game, pack: Option<PathBuf>) -> Result<()> {
    let pack = pack.unwrap_or_else(|| game.data.join("built"));
    put::status(&game.folder, &pack).iter().for_each(|line| println!("{line}"));
    Ok(())
}

pub fn open(game: &Game, pack: &Path, save: Option<&Path>, to: Option<&Path>) -> Result<()> {
    let keys = game.keys()?;
    let opened = opening::open(pack, &game.originals(), &game.map(&keys)?, &keys)?;
    println!("{}", opened.name);
    for g in &opened.groups {
        let what = match &g.change {
            Changed::Sounds(n) if n.len() == 1 => "1 new sound".into(),
            Changed::Sounds(n) => format!("{} new sounds", n.len()),
            Changed::Mute => "silenced".into(),
            Changed::Gain(db) => format!("{db:+.1} dB"),
        };
        println!("  {:32} {what}", g.label);
    }
    for problem in &opened.problems {
        println!("Problem: {problem}");
    }
    if let Some(folder) = save {
        let mut names = Names::default();
        for (label, sound) in &opened.sounds {
            write(&folder.join(names.next(label)), &sound.to_wav())?;
        }
        println!("Saved {} sounds in {}", opened.sounds.len(), folder.display());
    }
    if let Some(file) = to {
        let stem = file.file_stem().context("--to needs the name of a file, such as pack.json")?.to_string_lossy();
        // The paths in the pack start from its own folder.
        let beside = format!("{stem} sounds");
        let folder = file.with_file_name(&beside);
        let mut names = Names::default();
        let mut keep = |_, label: &str, sound: &gta_audio::Sound| {
            let name = names.next(label);
            write(&folder.join(&name), &sound.to_wav())?;
            Ok(format!("{beside}/{name}"))
        };
        let changes = opened.changes(None, &mut keep)?;
        let spec = PackSpec { name: opened.name.clone(), changes, folder: Default::default() };
        write(file, serde_json::to_string_pretty(&spec)?.as_bytes())?;
        println!("Wrote {}", file.display());
    }
    Ok(())
}

pub fn export(game: &dyn Fn() -> Result<Game>, data: &Path, pack: &Path, out: &Path) -> Result<()> {
    let spec = PackSpec::load(pack)?;
    match out.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        // Game sounds stay ids in it, so no game is needed.
        Some("soundpack") => share::export(&spec, &library(data), out)?,
        Some("zip") => share::export_files(&spec.name, &make(&game()?, &spec)?, out)?,
        _ => bail!("the new file has to end in .soundpack or .zip"),
    }
    println!("Wrote {}", out.display());
    Ok(())
}

/// Makes a name safe for a file or a folder.
fn safe(name: &str) -> String {
    let safe: String =
        name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let safe = safe.trim().trim_end_matches(['.', ' ']);
    if safe.is_empty() {
        "Pack".into()
    } else {
        safe.into()
    }
}

/// File names made from labels, each used once.
#[derive(Default)]
struct Names(HashSet<String>);

impl Names {
    fn next(&mut self, label: &str) -> String {
        let safe = safe(label);
        let numbered = (2..).map(|n| format!("{safe} {n}.wav"));
        let mut all = std::iter::once(format!("{safe}.wav")).chain(numbered);
        all.find(|n| self.0.insert(n.to_lowercase())).unwrap_or_default()
    }
}

pub fn write(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).with_context(|| format!("could not make {}", folder.display()))?;
    }
    ensure!(!path.is_dir(), "{} is a folder", path.display());
    std::fs::write(path, data).with_context(|| format!("could not save {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_become_different_file_names() {
        let mut names = Names::default();
        let got = ["Pistol 1", "a/b", "pistol 1", "Pistol 1"].map(|l| names.next(l));
        assert_eq!(got, ["Pistol 1.wav", "a_b.wav", "pistol 1 2.wav", "Pistol 1 3.wav"]);
    }

    #[test]
    fn the_last_pack_that_was_built_is_installed() {
        let data = std::env::temp_dir().join(format!("soundsmith-cli-{}", std::process::id()));
        let last_built = || all_built(&data).into_iter().next();
        assert_eq!(last_built(), None);
        let build = |name: &str, seconds| {
            let folder = finished(&data).join(safe(name));
            std::fs::create_dir_all(&folder).unwrap();
            let file = std::fs::File::create(folder.join(MANAGED[1])).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds)).unwrap();
            folder
        };
        let (first, second) = (build("One: loud?", 1000), build("..", 2000));
        std::fs::create_dir_all(finished(&data).join("empty")).unwrap();
        assert_eq!((first.file_name().unwrap(), second.file_name().unwrap()), ("One_ loud_".as_ref(), "Pack".as_ref()));
        let last = last_built();
        // Building the first one again makes it the last.
        build("One: loud?", 3000);
        let then = last_built();
        std::fs::remove_dir_all(&data).unwrap();
        assert_eq!((last, then), (Some(second), Some(first)));
    }

    #[test]
    fn only_the_last_few_builds_are_kept() {
        let data = std::env::temp_dir().join(format!("soundsmith-tidy-{}", std::process::id()));
        for n in 1..=6u64 {
            let folder = finished(&data).join(format!("Pack {n}"));
            std::fs::create_dir_all(&folder).unwrap();
            for name in &MANAGED[..2] {
                let file = std::fs::File::create(folder.join(name)).unwrap();
                file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(n * 100)).unwrap();
            }
        }
        // Someone keeps notes next to an old one.
        std::fs::write(finished(&data).join("Pack 1/notes.txt"), "mine").unwrap();
        let removed = tidy(&data);
        let mut left: Vec<_> = std::fs::read_dir(finished(&data)).unwrap().map(|f| f.unwrap().file_name()).collect();
        left.sort();
        let notes = std::fs::read_to_string(finished(&data).join("Pack 1/notes.txt"));
        std::fs::remove_dir_all(&data).unwrap();
        assert_eq!(left, ["Pack 1", "Pack 4", "Pack 5", "Pack 6"]);
        assert_eq!((removed.len(), notes.unwrap().as_str()), (2, "mine"));
    }
}
