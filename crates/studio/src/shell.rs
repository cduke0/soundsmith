//! Things only Windows can do: showing a folder in Explorer.

use crate::Studio;
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Deserialize)]
pub struct Reveal {
    what: String,
}

/// Keeps a black window from flashing up.
pub fn no_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// Opens a folder, or the folder of a file with the file selected.
#[cfg(windows)]
fn explore(path: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    // Its full path, so a program of the same name elsewhere is never started.
    let explorer =
        PathBuf::from(std::env::var_os("SystemRoot").context("could not find Explorer")?).join("explorer.exe");
    // Explorer has its own rules for quotes. A path cannot have one in it.
    let path = path.to_string_lossy().replace('/', "\\");
    let select = if Path::new(&path).is_dir() { "" } else { "/select," };
    Command::new(explorer).raw_arg(format!("{select}\"{path}\"")).spawn().context("could not open Explorer")?;
    Ok(())
}

#[cfg(not(windows))]
fn explore(_: &Path) -> Result<()> {
    bail!("this only works on Windows")
}

impl Studio {
    /// Only opens the app's folder, the game, and sounds in the library.
    fn place_of(&self, what: &str) -> Result<PathBuf> {
        match what {
            "data" => {
                std::fs::create_dir_all(&self.places.root)?;
                Ok(self.places.root.clone())
            }
            "game" => Ok(self.game()?.folder.clone()),
            id if id.starts_with("builtin:") => bail!("this sound is part of the app, so it has no file"),
            id if id.starts_with("game:") => bail!("this sound is inside the game's own files"),
            id => self.known_file(id).context("that sound is not there any more"),
        }
    }

    pub(crate) fn reveal(&self, a: Reveal) -> Result<()> {
        explore(&self.place_of(&a.what)?)
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::Temp;

    #[test]
    fn only_shows_the_apps_own_places() {
        let t = Temp::new();
        t.write("presets/guns/A.wav", b"");
        t.write("settings.json", b"{}");
        let s = t.studio();
        assert_eq!(s.place_of("data").unwrap(), t.root);
        assert_eq!(s.place_of("my:guns/A.wav").unwrap(), t.path("presets/guns/A.wav"));
        let outside = t.path("settings.json").to_string_lossy().into_owned();
        for bad in
            ["my:../settings.json", "my:guns/B.wav", "builtin:guns/A", "C:\\Windows\\notepad.exe", "game", &outside]
        {
            assert!(s.place_of(bad).is_err(), "{bad}");
        }
    }
}
