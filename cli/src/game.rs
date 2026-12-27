//! Finding the game, and looking at what is in it.

use anyhow::{ensure, Context, Result};
use gta_archive::{Archive, Keys};
use gta_audio::Awc;
use gun_map::GunMap;
use pack_builder::backup::originals_of;
use pack_builder::locate::find_games;
use pack_builder::source::GameSounds;
use pack_builder::{vanilla, Sources, ARCHIVES};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The game folder, and where its original files are kept.
pub struct Game {
    pub folder: PathBuf,
    pub backup: PathBuf,
    /// Where the app keeps its files.
    pub data: PathBuf,
}

impl Game {
    pub fn find(given: Option<&Path>, backup: &Path, data: &Path) -> Result<Self> {
        let folder = match given {
            Some(p) => {
                ensure!(p.join("GTA5.exe").is_file(), "{} has no GTA5.exe in it", p.display());
                p.to_path_buf()
            }
            None => {
                find_games().into_iter().next().context("could not find GTA V. Pass its folder with --game")?.folder
            }
        };
        Ok(Game { folder, backup: backup.to_path_buf(), data: data.to_path_buf() })
    }

    /// Reading them takes about a second, so only do it when they are needed.
    pub fn keys(&self) -> Result<Arc<Keys>> {
        Ok(Arc::new(Keys::from_exe(&self.folder.join("GTA5.exe"))?))
    }

    pub fn map(&self, keys: &Keys) -> Result<GunMap> {
        gun_map::scan(&self.folder, keys)
    }

    /// Makes every kind of sound id work, those of the player's library too.
    pub fn sources(&self, keys: &Arc<Keys>) -> Sources {
        let sources = library(&self.data);
        sources.set_game(GameSounds { originals: self.originals(), keys: keys.clone() });
        sources
    }

    /// The backup, or the game itself as long as there is none.
    pub fn originals(&self) -> PathBuf {
        // Without originals, reading them says what is wrong.
        originals_of(&self.folder, &self.backup).unwrap_or_else(|_| vanilla::sfx_folder(&self.folder))
    }
}

/// Sound ids that do not need a game.
pub fn library(data: &Path) -> Sources {
    Sources::new(&data.join("presets"))
}

pub fn list() -> Result<()> {
    let found = find_games();
    ensure!(!found.is_empty(), "could not find GTA V on this PC");
    for g in found {
        println!("{:10} {}", format!("{:?}", g.launcher), g.folder.display());
    }
    Ok(())
}

pub fn guns(game: &Game, json: bool) -> Result<()> {
    let map = game.map(&*game.keys()?)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&map)?);
        return Ok(());
    }
    for g in &map.guns {
        let links: Vec<_> = map.linked(g).iter().map(|l| l.name.as_str()).collect();
        println!(
            "{:12} {:26} {:12} new shot in {:2} of {:2}{}  layers {:3} (own {:3})  {}",
            format!("{:?}", g.class),
            g.name,
            format!("{:?}", g.editable()),
            g.shot_slots.len(),
            g.main_shot().len(),
            fit_note(&g.shot_fit),
            map.all_layers(&[g]).len(),
            map.private_layers(&[g]).len(),
            if links.is_empty() { String::new() } else { format!("also changes: {}", links.join(", ")) }
        );
    }
    Ok(())
}

fn fit_note(f: &gun_map::pick::Fit) -> String {
    let mut s = String::new();
    if f.copies > 1 {
        s += &format!(" x{}", f.copies);
    }
    if f.gaps {
        s += " GAPS";
    }
    if f.one_ear {
        s += " ONE-EAR";
    }
    if f.plays_at_end {
        s += " END";
    }
    s
}

pub fn inspect(game: &Game, archive: &Path) -> Result<()> {
    let keys = game.keys()?;
    for f in Archive::open(archive, &keys)?.files {
        match Awc::parse(&f.data, &keys.awc) {
            Ok(a) => println!("{:28} {:4} sounds", f.name, a.streams.len()),
            Err(e) => println!("{:28} {e}", f.name),
        }
    }
    Ok(())
}

pub fn selftest(game: &Game) -> Result<()> {
    let keys = game.keys()?;
    let folder = originals_of(&game.folder, &game.backup)?;
    ARCHIVES.iter().try_for_each(|name| check_archive(&folder, name, &keys).with_context(|| name.to_string()))
}

fn check_archive(folder: &Path, name: &str, keys: &Keys) -> Result<()> {
    let archive = Archive::parse(&vanilla::read_original(folder, name, Some(keys))?, name, keys)?;
    let mut sounds = 0;
    for f in &archive.files {
        let awc = Awc::parse(&f.data, &keys.awc).with_context(|| f.name.clone())?;
        let key = awc.was_encrypted.then_some(&keys.awc);
        ensure!(awc.write(key)? == f.data, "{} was not rewritten exactly", f.name);
        for s in awc.streams.iter().filter(|s| s.format().is_ok()) {
            s.check().with_context(|| f.name.clone())?;
            sounds += 1;
        }
    }
    let again = Archive::parse(&archive.write(keys)?, name, keys)?;
    ensure!(
        again.files.iter().zip(&archive.files).all(|(a, b)| a.name == b.name && a.data == b.data),
        "the rebuilt archive differs"
    );
    println!("{name}: {} files rewritten exactly, {sounds} sounds checked", archive.files.len());
    Ok(())
}
