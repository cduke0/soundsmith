//! Where the app keeps its files.

use std::path::{Path, PathBuf};

/// The folder from before the app was called Soundsmith.
const BEFORE: &str = "SoundPack";

/// `Soundsmith` in the user's folder, or what `SOUNDSMITH_DATA` says. Somebody
/// who used the app under its old name keeps that folder, because it holds
/// their packs and the only copy of the game's original files.
pub fn default_folder() -> PathBuf {
    match std::env::var_os("SOUNDSMITH_DATA").filter(|p| !p.is_empty()) {
        Some(p) => p.into(),
        None => folder_in(Path::new(&std::env::var_os("USERPROFILE").unwrap_or_default())),
    }
}

fn folder_in(home: &Path) -> PathBuf {
    let (now, before) = (home.join("Soundsmith"), home.join(BEFORE));
    if !now.exists() && before.is_dir() {
        before
    } else {
        now
    }
}

#[derive(Clone, Debug)]
pub struct Places {
    pub root: PathBuf,
}

impl Places {
    pub fn new(root: PathBuf) -> Self {
        Places { root: std::path::absolute(&root).unwrap_or(root) }
    }

    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    /// Held by the open app, so two never work on the same packs.
    pub fn in_use(&self) -> PathBuf {
        self.root.join("in-use")
    }
    /// Held while the finished files or the game change.
    pub fn writing(&self) -> PathBuf {
        self.root.join("writing")
    }
    pub fn favourites(&self) -> PathBuf {
        self.root.join("favourites.json")
    }
    /// What was put in the game last.
    pub fn installed(&self) -> PathBuf {
        self.root.join("installed.json")
    }
    /// Unsaved work of the first version of the app.
    pub fn old_autosave(&self) -> PathBuf {
        self.root.join("autosave.json")
    }
    pub fn packs(&self) -> PathBuf {
        self.root.join("packs")
    }
    pub fn deleted_packs(&self) -> PathBuf {
        self.packs().join("deleted")
    }
    /// The player's own sounds, the folder behind `my:` ids.
    pub fn mine(&self) -> PathBuf {
        self.root.join("presets")
    }
    /// Sounds the first version of the app took out of packs.
    pub fn extracted(&self) -> PathBuf {
        self.root.join("extracted")
    }
    /// The game's own files, kept safe.
    pub fn backup(&self) -> PathBuf {
        self.root.join("backup")
    }
    /// The finished files that were installed last.
    pub fn built(&self) -> PathBuf {
        self.root.join("built")
    }
    /// The same while an install is going on.
    pub fn building(&self) -> PathBuf {
        self.root.join("building")
    }
    /// Sounds downloaded from links.
    pub fn clips(&self) -> PathBuf {
        self.root.join("clips")
    }
    pub fn cache(&self, name: &str) -> PathBuf {
        self.root.join("cache").join(name)
    }
}

/// Whether `path` is somewhere in `folder`, whatever the capitals or slashes.
pub fn inside(path: &Path, folder: &Path) -> bool {
    let parts = |p: &Path| -> Vec<String> {
        let full = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        full.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect()
    };
    parts(path).starts_with(&parts(folder))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_from_before_the_new_name_stays_in_use() {
        let home = std::env::temp_dir().join(format!("soundsmith-home-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        assert_eq!(folder_in(&home), home.join("Soundsmith"));
        std::fs::create_dir(home.join(BEFORE)).unwrap();
        assert_eq!(folder_in(&home), home.join(BEFORE));
        // Once there is a new one, that is where everything goes.
        std::fs::create_dir(home.join("Soundsmith")).unwrap();
        assert_eq!(folder_in(&home), home.join("Soundsmith"));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn inside_ignores_capitals_and_slashes() {
        let folder = Path::new(r"C:\Users\Me\Soundsmith");
        assert!(inside(Path::new("c:/users/me/soundsmith/presets/a.wav"), folder));
        assert!(inside(folder, folder));
        assert!(!inside(Path::new(r"C:\Users\Me\Soundsmith2\a.wav"), folder));
        assert!(!inside(Path::new(r"C:\Users\Me\Soundsmith\..\a.wav"), folder));
    }
}
