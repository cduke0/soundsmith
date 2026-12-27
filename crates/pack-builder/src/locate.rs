//! Finds GTA V on this PC.

use crate::vanilla::sfx_folder;
use crate::ARCHIVES;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Launcher {
    Steam,
    Epic,
    Rockstar,
    /// The folder FiveM was told to use.
    Fivem,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FoundGame {
    pub folder: PathBuf,
    pub launcher: Launcher,
}

const STEAM_GAME: &str = "steamapps/common/Grand Theft Auto V";

/// Where people put the game, on every drive.
const COMMON: [(Launcher, &str); 16] = [
    (Launcher::Steam, "SteamLibrary/steamapps/common/Grand Theft Auto V"),
    (Launcher::Steam, "Steam/steamapps/common/Grand Theft Auto V"),
    (Launcher::Steam, "Games/SteamLibrary/steamapps/common/Grand Theft Auto V"),
    (Launcher::Steam, "Games/Steam/steamapps/common/Grand Theft Auto V"),
    (Launcher::Steam, "Program Files (x86)/Steam/steamapps/common/Grand Theft Auto V"),
    (Launcher::Epic, "Program Files/Epic Games/GTAV"),
    (Launcher::Epic, "Epic Games/GTAV"),
    (Launcher::Epic, "Games/Epic Games/GTAV"),
    (Launcher::Epic, "Epic/GTAV"),
    (Launcher::Rockstar, "Program Files/Rockstar Games/Grand Theft Auto V"),
    (Launcher::Rockstar, "Rockstar Games/Grand Theft Auto V"),
    (Launcher::Rockstar, "Games/Rockstar Games/Grand Theft Auto V"),
    (Launcher::Other, "Games/Grand Theft Auto V"),
    (Launcher::Other, "Games/GTAV"),
    (Launcher::Other, "Grand Theft Auto V"),
    (Launcher::Other, "GTAV"),
];

/// Every copy found, best guess first, without repeats. The one FiveM uses
/// comes first, because that is where a pack has to go.
pub fn find_games() -> Vec<FoundGame> {
    let common = drives().into_iter().flat_map(|d| COMMON.map(|(launcher, path)| (launcher, d.join(path))));
    let places = fivem().into_iter().chain(steam()).chain(epic()).chain(rockstar()).chain(common);
    let mut found: Vec<FoundGame> = Vec::new();
    let mut seen = Vec::new();
    for (launcher, folder) in places {
        if !is_game(&folder) {
            continue;
        }
        // The same folder can be written in several ways.
        let real = folder.canonicalize().unwrap_or_else(|_| folder.clone());
        if !seen.contains(&real) {
            seen.push(real);
            found.push(FoundGame { folder: tidy(&folder), launcher });
        }
    }
    found
}

/// Whether a folder has the game and both sound archives. GTA V Enhanced has
/// another program and does not count.
pub fn is_game(folder: &Path) -> bool {
    folder.is_absolute()
        && folder.join("GTA5.exe").is_file()
        && ARCHIVES.iter().all(|a| sfx_folder(folder).join(a).is_file())
}

/// One kind of slash, for showing.
fn tidy(folder: &Path) -> PathBuf {
    folder.components().collect()
}

fn fivem() -> Vec<(Launcher, PathBuf)> {
    let ini = env("LOCALAPPDATA").map(|f| f.join("FiveM/FiveM.app/CitizenFX.ini"));
    let path = ini.and_then(|p| read_text(&p)).and_then(|t| fivem_path(&t));
    path.map(|p| (Launcher::Fivem, p)).into_iter().collect()
}

fn fivem_path(ini: &str) -> Option<PathBuf> {
    ini.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        let value = value.trim().trim_matches('"');
        (key.trim().eq_ignore_ascii_case("IVPath") && !value.is_empty()).then(|| value.into())
    })
}

fn steam() -> Vec<(Launcher, PathBuf)> {
    let roots = [
        registry(Hive::User, r"Software\Valve\Steam", "SteamPath"),
        registry(Hive::Machine, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        registry(Hive::Machine, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ];
    let mut libraries = Vec::new();
    for root in roots.into_iter().flatten() {
        let list = read_text(&root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
        libraries.push(root);
        libraries.extend(steam_libraries(&list));
    }
    libraries.into_iter().map(|l| (Launcher::Steam, l.join(STEAM_GAME))).collect()
}

/// Each library is a line like `"path"  "D:\\SteamLibrary"`. Older versions
/// of Steam number them instead: `"1"  "D:\\SteamLibrary"`.
fn steam_libraries(vdf: &str) -> Vec<PathBuf> {
    let library = |line: &str| {
        let mut parts = line.trim().strip_prefix('"')?.splitn(3, '"');
        let (key, value) = (parts.next()?, parts.nth(1)?);
        let value = value.strip_suffix('"')?.replace(r"\\", r"\");
        let numbered = key.parse::<u32>().is_ok() && value.contains(['\\', '/']);
        (key == "path" || numbered).then(|| value.into())
    };
    vdf.lines().filter_map(library).collect()
}

fn epic() -> Vec<(Launcher, PathBuf)> {
    let folder = env("ProgramData").map(|f| f.join("Epic/EpicGamesLauncher/Data/Manifests"));
    let files = folder.and_then(|f| std::fs::read_dir(f).ok()).into_iter().flatten().flatten().map(|f| f.path());
    let items = files.filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("item")));
    items.filter_map(|p| epic_location(&read_text(&p)?)).map(|p| (Launcher::Epic, p)).collect()
}

/// There is one manifest per game. Others are weeded out by what is in the folder.
fn epic_location(manifest: &str) -> Option<PathBuf> {
    let manifest: serde_json::Value = serde_json::from_str(manifest).ok()?;
    Some(manifest.get("InstallLocation")?.as_str()?.into())
}

fn rockstar() -> Vec<(Launcher, PathBuf)> {
    let mut found = Vec::new();
    for key in
        [r"SOFTWARE\WOW6432Node\Rockstar Games\Grand Theft Auto V", r"SOFTWARE\Rockstar Games\Grand Theft Auto V"]
    {
        for (launcher, value) in [
            (Launcher::Rockstar, "InstallFolder"),
            (Launcher::Steam, "InstallFolderSteam"),
            (Launcher::Epic, "InstallFolderEpic"),
        ] {
            if let Some(folder) = registry(Hive::Machine, key, value) {
                // Some versions point at a folder that does not exist inside the game's.
                let outer = folder.parent().map(|p| (launcher, p.to_path_buf()));
                found.push((launcher, folder));
                found.extend(outer);
            }
        }
    }
    found
}

fn env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Settings files are UTF-8, or UTF-16 when Windows wrote them.
fn read_text(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(match bytes.strip_prefix(&[0xFF, 0xFE]) {
        Some(wide) => {
            let units: Vec<u16> = wide.as_chunks().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
            String::from_utf16_lossy(&units)
        }
        None => String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}').to_string(),
    })
}

enum Hive {
    User,
    Machine,
}

#[cfg(windows)]
fn registry(hive: Hive, key: &str, value: &str) -> Option<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let root = winreg::RegKey::predef(match hive {
        Hive::User => HKEY_CURRENT_USER,
        Hive::Machine => HKEY_LOCAL_MACHINE,
    });
    let text: String = root.open_subkey(key).ok()?.get_value(value).ok()?;
    let text = text.trim().trim_matches('"');
    (!text.is_empty()).then(|| text.into())
}

#[cfg(not(windows))]
fn registry(_: Hive, _: &str, _: &str) -> Option<PathBuf> {
    None
}

/// The disks in this PC. Network and removable ones are left out, because
/// asking for a missing one can take half a minute.
#[cfg(windows)]
fn drives() -> Vec<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    const FIXED: u32 = 3;
    // Safe: it takes nothing and returns one bit per drive letter.
    let present = unsafe { GetLogicalDrives() };
    let letters = (0..26u8).filter(|i| present >> i & 1 == 1).map(|i| (b'A' + i) as char);
    let fixed = letters.filter(|letter| {
        let root: Vec<u16> = format!("{letter}:\\\0").encode_utf16().collect();
        // Safe: the text ends with a zero.
        unsafe { GetDriveTypeW(root.as_ptr()) == FIXED }
    });
    fixed.map(|letter| format!("{letter}:\\").into()).collect()
}

#[cfg(not(windows))]
fn drives() -> Vec<PathBuf> {
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_steam_libraries_old_and_new() {
        let new = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"label\"\t\t\"\"\n\
                   \t\t\"totalsize\"\t\t\"0\"\n\t\t\"apps\"\n\t\t{\n\t\t\t\"271590\"\t\t\"120000000\"\n\t\t}\n\t}\n\
                   \t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t}\n}\n";
        let want: Vec<PathBuf> = vec![r"C:\Program Files (x86)\Steam".into(), r"D:\SteamLibrary".into()];
        assert_eq!(steam_libraries(new), want);
        let old = "\"LibraryFolders\"\n{\n\t\"ContentStatsID\"\t\t\"-123\"\n\t\"1\"\t\t\"E:\\\\Games\"\n}\n";
        assert_eq!(steam_libraries(old), [PathBuf::from(r"E:\Games")]);
        assert!(steam_libraries("rubbish\n\"\n\"\"\"\"").is_empty());
    }

    #[test]
    fn reads_what_fivem_and_epic_wrote() {
        let ini = "[Game]\r\nEnableFullMemoryDump=1\r\nIVPath=D:\\Games\\GTAV\r\nPoolSizesIncrease={\"a\":1}\r\n";
        assert_eq!(fivem_path(ini), Some(r"D:\Games\GTAV".into()));
        assert_eq!(fivem_path("[Game]\nIVPath=\n"), None);
        let item = r#"{"FormatVersion": 0, "DisplayName": "Grand Theft Auto V", "InstallLocation": "C:\\Epic\\GTAV"}"#;
        assert_eq!(epic_location(item), Some(r"C:\Epic\GTAV".into()));
        assert_eq!(epic_location("{}"), None);
    }

    #[test]
    fn a_game_needs_the_program_and_both_archives() {
        let game = std::env::temp_dir().join(format!("soundsmith-locate-{}", std::process::id()));
        std::fs::create_dir_all(sfx_folder(&game)).unwrap();
        assert!(!is_game(&game));
        std::fs::write(game.join("GTA5.exe"), "").unwrap();
        std::fs::write(sfx_folder(&game).join(ARCHIVES[0]), "").unwrap();
        assert!(!is_game(&game));
        std::fs::write(sfx_folder(&game).join(ARCHIVES[1]), "").unwrap();
        assert!(is_game(&game));
        std::fs::remove_dir_all(game).unwrap();
    }

    #[test]
    fn copies_on_this_pc_are_usable_and_listed_once() {
        let start = std::time::Instant::now();
        let found = find_games();
        println!("{found:#?} in {:?}", start.elapsed());
        for (i, g) in found.iter().enumerate() {
            assert!(is_game(&g.folder));
            assert!(found[..i].iter().all(|other| other.folder != g.folder));
        }
        let steam = Path::new(r"D:\SteamLibrary\steamapps\common\Grand Theft Auto V");
        assert!(!is_game(steam) || found.iter().any(|g| g.folder == steam));
    }
}
