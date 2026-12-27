//! Settings and favourites.

use crate::places::inside;
use crate::recent::lock;
use crate::Studio;
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub game: Option<PathBuf>,
    /// Folders the player added to the library. The first version of the app
    /// called them `library`.
    #[serde(alias = "library")]
    pub folders: Vec<PathBuf>,
    pub theme: Theme,
    /// 0 to 1.
    pub volume: f32,
    pub auto_play: bool,
    /// Whether the app looks for new versions of itself and puts them in.
    pub auto_update: bool,
    /// The id of the pack that was open last. The first version of the app
    /// kept the path of its file here.
    pub last_pack: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            game: None,
            folders: vec![],
            theme: Theme::Dark,
            volume: 0.8,
            auto_play: true,
            auto_update: true,
            last_pack: None,
        }
    }
}

#[derive(Deserialize)]
pub struct Save {
    settings: Settings,
}

#[derive(Deserialize)]
pub struct Folder {
    folder: PathBuf,
}

#[derive(Deserialize)]
pub struct Favourite {
    id: String,
    on: bool,
}

impl Studio {
    pub(crate) fn settings(&self) -> Settings {
        let mut settings = lock(&self.settings).now().clone();
        // The app lists its own folders by itself now.
        settings.folders.retain(|f| !inside(f, &self.places.root));
        settings
    }

    /// For the window, which does the updating.
    pub fn auto_update(&self) -> bool {
        lock(&self.settings).now().auto_update
    }

    /// Changes the settings and saves them.
    pub(crate) fn change_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<Settings> {
        lock(&self.settings).change(change)?;
        Ok(self.settings())
    }

    /// The same for what the app writes down by itself. If that cannot be saved,
    /// what the player asked for still works.
    pub(crate) fn note_down(&self, change: impl FnOnce(&mut Settings)) {
        let _ = self.change_settings(change);
    }

    /// The game, the folders and the last pack have commands of their own. A
    /// screen may hold old values of those, so they are not taken from it.
    pub(crate) fn save_settings(&self, a: Save) -> Result<()> {
        ensure!(a.settings.volume.is_finite(), "the volume is not a number");
        self.change_settings(|s| {
            s.theme = a.settings.theme;
            s.volume = a.settings.volume.clamp(0.0, 1.0);
            s.auto_play = a.settings.auto_play;
            s.auto_update = a.settings.auto_update;
        })?;
        Ok(())
    }

    pub(crate) fn add_folder(&self, a: Folder) -> Result<Settings> {
        ensure!(a.folder.is_dir(), "{} is not a folder", a.folder.display());
        ensure!(!inside(&a.folder, &self.places.root), "the sounds in that folder are in the library already");
        self.change_settings(|s| {
            if !s.folders.iter().any(|f| same(f, &a.folder)) {
                s.folders.push(a.folder);
            }
        })
    }

    /// Stops listing a folder. Its files are not touched.
    pub(crate) fn remove_folder(&self, a: Folder) -> Result<Settings> {
        self.change_settings(|s| s.folders.retain(|f| !same(f, &a.folder)))
    }

    pub(crate) fn favourites(&self) -> BTreeSet<String> {
        lock(&self.favourites).now().clone()
    }

    pub(crate) fn set_favourite(&self, a: Favourite) -> Result<()> {
        lock(&self.favourites).change(|all| _ = if a.on { all.insert(a.id) } else { all.remove(&a.id) })
    }

    /// For a sound that has a new id, or `None` when it is gone. That is done by
    /// now, so not being able to save the list is no reason to fail.
    pub(crate) fn move_favourite(&self, from: &str, to: Option<String>) {
        let _ = lock(&self.favourites).change(|all| {
            if all.remove(from) {
                all.extend(to);
            }
        });
    }
}

fn same(a: &Path, b: &Path) -> bool {
    inside(a, b) && inside(b, a)
}

#[cfg(test)]
mod tests {
    use crate::testing::{call, fails, Temp};
    use serde_json::json;

    #[test]
    fn old_settings_are_understood() {
        let t = Temp::new();
        let old = json!({ "game": "D:\\Games\\GTAV", "library": [t.path("extracted"), "D:\\Sounds"], "last_pack": "D:\\p.json" });
        t.write("settings.json", old.to_string().as_bytes());
        let s = t.studio().settings();
        assert_eq!(s.game, Some("D:\\Games\\GTAV".into()));
        assert_eq!(s.folders, [std::path::PathBuf::from("D:\\Sounds")]);
        assert_eq!(s.last_pack.as_deref(), Some("D:\\p.json"));
        assert!(s.auto_play && s.auto_update);
    }

    #[test]
    fn damaged_settings_are_kept_aside() {
        let t = Temp::new();
        t.write("settings.json", b"{ \"game\": ");
        assert_eq!(t.studio().settings(), Default::default());
        let kept: Vec<_> = crate::files::list(&t.root).into_iter().map(|p| crate::files::file_name(&p)).collect();
        assert!(kept.iter().any(|n| n.starts_with("settings.damaged-")), "{kept:?}");
        assert!(!t.path("settings.json").exists());
    }

    /// A virus scanner or a program that makes copies can have the files open
    /// while the app starts.
    #[cfg(windows)]
    #[test]
    fn files_that_cannot_be_read_for_a_moment_are_not_replaced() {
        use std::os::windows::fs::OpenOptionsExt;
        let t = Temp::new();
        let folder = t.other_folder("sounds");
        let old = json!({ "folders": [folder], "volume": 0.5 }).to_string();
        t.write("settings.json", old.as_bytes());
        t.write("favourites.json", b"[\"my:guns/A.wav\"]");
        let hold = |file: &str| std::fs::OpenOptions::new().read(true).share_mode(0).open(t.path(file)).unwrap();
        let held = [hold("settings.json"), hold("favourites.json")];
        let s = t.studio();
        // The app works, but it does not save over what it could not read.
        assert!(s.settings().folders.is_empty());
        s.first_pack().unwrap();
        let on = json!({ "id": "x", "on": true });
        assert!(fails(&s, "set_favourite", on.clone()).starts_with("Your changes were not saved: could not read"));
        assert!(fails(&s, "add_folder", json!({ "folder": t.other_folder("more") })).contains("settings.json"));
        drop(held);
        assert_eq!(std::fs::read_to_string(t.path("settings.json")).unwrap(), old);
        assert_eq!(crate::files::list(&t.root).len(), 3, "something was put aside");
        // As soon as they can be read, everything is back.
        call(&s, "set_favourite", on);
        call(&s, "add_folder", json!({ "folder": t.other_folder("more") }));
        let again = t.studio();
        assert_eq!(again.favourites().len(), 2);
        assert_eq!((again.settings().folders.len(), again.settings().volume), (2, 0.5));

        // One that is free again in a moment is simply read.
        let held = hold("settings.json");
        std::thread::scope(|scope| {
            scope.spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(80));
                drop(held);
            });
            assert_eq!(t.studio().settings().folders.len(), 2);
        });
    }

    #[test]
    fn saving_keeps_what_has_its_own_command() {
        let t = Temp::new();
        let folder = t.other_folder("sounds");
        let s = t.studio();
        call(&s, "add_folder", json!({ "folder": folder }));
        call(&s, "add_folder", json!({ "folder": folder.to_string_lossy().to_uppercase() }));
        let new = json!({
            "game": "X:\\", "folders": [], "theme": "light", "volume": 7, "auto_play": false, "auto_update": false,
            "last_pack": "nope",
        });
        call(&s, "save_settings", json!({ "settings": new }));
        let again = t.studio().settings();
        assert_eq!((again.folders.len(), again.game, again.last_pack), (1, None, None));
        assert_eq!((again.volume, again.auto_play, again.auto_update), (1.0, false, false));

        assert!(fails(&s, "add_folder", json!({ "folder": t.path("presets") })).contains("not a folder"));
        assert!(fails(&s, "add_folder", json!({ "folder": t.root })).contains("already"));
        let left = call(&s, "remove_folder", json!({ "folder": folder }));
        assert_eq!(left["folders"], json!([]));
        assert!(folder.is_dir());
    }

    #[test]
    fn favourites_are_remembered() {
        let t = Temp::new();
        call(&t.studio(), "set_favourite", json!({ "id": "my:guns/a.wav", "on": true }));
        call(&t.studio(), "set_favourite", json!({ "id": "x", "on": false }));
        assert!(t.studio().favourites().contains("my:guns/a.wav"));
        call(&t.studio(), "set_favourite", json!({ "id": "my:guns/a.wav", "on": false }));
        assert!(t.studio().favourites().is_empty());
    }
    #[test]
    fn damaged_favourites_are_put_aside() {
        let t = Temp::new();
        t.write("favourites.json", b"[ \"my:guns/A.wav\", ");
        call(&t.studio(), "set_favourite", json!({ "id": "builtin:guns/Bipod", "on": true }));
        let files = crate::files::list(&t.root);
        assert!(files.iter().any(|f| crate::files::file_name(f).starts_with("favourites.damaged-")), "{files:?}");
    }
}
