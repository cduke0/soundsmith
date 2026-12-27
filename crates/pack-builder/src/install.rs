//! Copying finished files into the game, and putting the originals back.

use crate::backup::{ensure_backup, ensure_backup_of, remember_built, Backup};
use crate::vanilla::{self, file_hash, is_ours, origin, read_original, sfx_folder, sha1_hex, NotTested, Origin};
use crate::{ARCHIVES, MANAGED, PAIN};
use anyhow::{anyhow, bail, ensure, Context, Result};
use std::fmt;
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// Windows does not let this program write to the game folder. Find it in an
/// error with `downcast_ref`.
#[derive(Debug)]
pub struct NeedsAdmin;

impl fmt::Display for NeedsAdmin {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Windows blocked writing to the game folder. Close this, then open it again as administrator.")
    }
}

impl std::error::Error for NeedsAdmin {}

/// Something that has to be closed first. Find it in an error with `downcast_ref`.
#[derive(Debug)]
pub struct GameRunning(pub &'static str);

impl fmt::Display for GameRunning {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} is running. Close it first.", self.0)
    }
}

impl std::error::Error for GameRunning {}

/// `PAIN.rpf` in the game was changed by someone else. Everything else went
/// back. Find it in an error of [`restore`] with `downcast_ref`.
#[derive(Debug)]
pub struct PainLeft;

impl fmt::Display for PainLeft {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "The guns and all other sounds are the game's own again, but the screams ({PAIN}) were changed by \
             something else, so they were left alone. To get them back too, verify the game files in the Epic, \
             Steam or Rockstar launcher."
        )
    }
}

impl std::error::Error for PainLeft {}

/// Installs the archives in `pack`. Archives the pack does not include go back
/// to the originals, so nothing from an earlier pack is left behind.
/// `PAIN.rpf` is left alone unless the pack or an earlier one changes it.
/// `backup` gets a copy of the originals first when it has none for this version
/// of the game. Without one, nothing is installed.
pub fn install(pack: &Path, game: &Path, backup: &Path) -> Result<()> {
    let has = |name: &str| pack.join(name).exists();
    ensure!(MANAGED.iter().any(|n| has(n)), "{} has no built pack in it", pack.display());
    ensure_closed()?;
    // Nothing may be replaced that could not be put back.
    let originals = ensure_backup(game, backup)?;
    if has(PAIN) || was_changed_by_us(game, PAIN) {
        ensure_backup_of(game, backup, &[PAIN])?;
    }
    let mut files = Vec::new();
    for name in MANAGED {
        let mut new = None;
        if has(name) {
            let data = std::fs::read(pack.join(name)).with_context(|| format!("could not read the finished {name}"))?;
            // Some packs come with files they did not change. Those can be from
            // another version of the game, so the player's own are used.
            new = Some(data).filter(|data| !vanilla::is_vanilla(name, data));
        }
        match new {
            Some(data) => files.push((name, data)),
            None if ARCHIVES.contains(&name) || was_changed_by_us(game, name) => {
                files.push((name, read_original(&originals, name, None)?));
            }
            None => {}
        }
    }
    put(files, game, backup)
}

/// Puts the originals back, but only those of this version of the game. Fails
/// with [`PainLeft`] after doing so when there are screams in the game that are
/// not original and not from this app. A file that could not be tested stays,
/// and then it fails with [`NotTested`].
pub fn restore(game: &Path, backup: &Path) -> Result<()> {
    ensure_closed()?;
    let (files, untested) = to_restore(game, backup)?;
    let some = !files.is_empty();
    put(files, game, backup)?;
    if let Some(name) = untested {
        bail!(NotTested { name: name.into(), rest_is_back: some });
    }
    // Ours went back just now, so this is someone else's.
    if origin(&sfx_folder(game), PAIN, None).is_ok_and(|(o, _)| o == Origin::Changed) {
        bail!(PainLeft);
    }
    Ok(())
}

type Files = Vec<(&'static str, Vec<u8>)>;

/// The originals that have to go back, and a file that has to stay because it
/// could not be tested.
fn to_restore(game: &Path, backup: &Path) -> Result<(Files, Option<&'static str>)> {
    let sfx = sfx_folder(game);
    let backup = Backup::open(game, backup)?;
    let (mut files, mut untested) = (Files::new(), None);
    for name in MANAGED {
        let path = sfx.join(name);
        if path.exists() {
            match origin(&sfx, name, None)? {
                // A game update can bring new originals. The older ones in the
                // backup must not go over them.
                (o, _) if o.is_original() => continue,
                (Origin::Untested, _) => {
                    untested = untested.or(Some(name));
                    continue;
                }
                (_, hash) if name == PAIN && !is_ours(&hash) => continue,
                _ => {}
            }
        } else if name == PAIN {
            continue;
        }
        files.push((name, backup.read(name)?));
    }
    Ok((files, untested))
}

fn was_changed_by_us(game: &Path, name: &str) -> bool {
    file_hash(&sfx_folder(game).join(name)).is_ok_and(|h| is_ours(&h))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    /// The game has its original sounds.
    Nothing,
    /// The game has the pack in the given folder.
    ThisPack,
    /// The game has some other changed files.
    Other,
}

/// What one archive in the game is.
fn compare(game: &Path, pack: &Path, name: &str) -> Result<Installed> {
    let path = sfx_folder(game).join(name);
    let now = file_hash(&path).with_context(|| format!("could not read {}", path.display()))?;
    if file_hash(&pack.join(name)).is_ok_and(|built| built == now) {
        return Ok(Installed::ThisPack);
    }
    let (origin, _) = origin(&sfx_folder(game), name, None)?;
    Ok(if origin.is_original() { Installed::Nothing } else { Installed::Other })
}

/// Quick after the first time, because files are only read again when they change.
pub fn installed(game: &Path, pack: &Path) -> Result<Installed> {
    let (mut original, mut ours) = (true, true);
    for name in MANAGED {
        let in_pack = pack.join(name).exists();
        if name == PAIN && !in_pack && !was_changed_by_us(game, name) {
            // This app has nothing to do with it.
            continue;
        }
        let now = compare(game, pack, name)?;
        original &= now == Installed::Nothing;
        // An archive the pack does not change stays original.
        ours &= now == if in_pack { Installed::ThisPack } else { Installed::Nothing };
    }
    Ok(if original {
        Installed::Nothing
    } else if ours {
        Installed::ThisPack
    } else {
        Installed::Other
    })
}

/// One line per archive saying what the game folder currently has.
pub fn status(game: &Path, pack: &Path) -> Vec<String> {
    let describe = |name: &str| match compare(game, pack, name) {
        Err(_) => "missing or unreadable",
        Ok(Installed::Nothing) => "original",
        Ok(Installed::ThisPack) => "this pack",
        Ok(Installed::Other) => "modified by something else",
    };
    MANAGED.iter().map(|n| format!("{n}: {}", describe(n))).collect()
}

/// Replaces archives in the game, all of them or none.
///
/// The new files are first written beside the real ones, so a full disk or
/// missing permission is found before anything is replaced. Each one then takes
/// the place of the old file in a single step, so there is always a whole file
/// there, also when the power goes out half-way.
fn put(files: Vec<(&str, Vec<u8>)>, game: &Path, backup: &Path) -> Result<()> {
    put_with(files, game, backup, &|from, to| std::fs::hard_link(from, to))
}

/// Takes a file for as long as it is kept open, and removes it after that.
/// `None` means that another copy of the program has it, such as the app while
/// this is the command line.
pub fn alone(file: &Path) -> std::io::Result<Option<File>> {
    let mut how = File::options();
    how.create(true).write(true).truncate(false);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const DELETE_ON_CLOSE: u32 = 0x0400_0000;
        how.share_mode(0).custom_flags(DELETE_ON_CLOSE);
    }
    let mut tries = 0;
    let open = loop {
        match how.open(file) {
            Err(e) if cfg!(windows) && e.raw_os_error() == Some(IN_USE[0]) => return Ok(None),
            // One that is just being removed cannot be opened for a moment.
            Err(e) if e.kind() == ErrorKind::PermissionDenied && tries < 5 => tries += 1,
            open => break open?,
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    Ok(open.try_lock().is_ok().then_some(open))
}

/// `link` gives a file a second name.
fn put_with(
    files: Vec<(&str, Vec<u8>)>,
    game: &Path,
    backup: &Path,
    link: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
) -> Result<()> {
    let sfx = sfx_folder(game);
    let new = |name: &str| sfx.join(format!("{name}.soundsmith-new"));
    let old = |name: &str| sfx.join(format!("{name}.soundsmith-old"));
    let clean_up = || {
        for name in MANAGED {
            let _ = std::fs::remove_file(new(name));
            let _ = std::fs::remove_file(old(name));
        }
    };
    let turn = alone(&sfx.join("soundsmith-in-use")).map_err(|e| explain(e).context("the game was not changed"))?;
    ensure!(
        turn.is_some(),
        "another Soundsmith window or command is changing the game right now. Try again when it is done"
    );
    // A power cut during an earlier install can have left some.
    clean_up();
    let files: Vec<_> = files.into_iter().map(|(name, data)| (name, sha1_hex(&data), data)).collect();
    // Files that are already right are left alone.
    let files: Vec<_> =
        files.into_iter().filter(|(name, hash, _)| !file_hash(&sfx.join(name)).is_ok_and(|now| now == *hash)).collect();
    if files.is_empty() {
        return Ok(());
    }
    let prepare = || -> Result<()> {
        for (name, hash, data) in &files {
            write_checked(&new(name), data, hash).with_context(|| format!("could not copy {name}"))?;
        }
        for (name, ..) in files.iter().filter(|(name, ..)| sfx.join(name).exists()) {
            let path = sfx.join(name);
            // Some tools mark their files as read-only, which blocks replacing them.
            if let Some(mut may) = path.metadata().ok().map(|m| m.permissions()).filter(|p| p.readonly()) {
                #[allow(clippy::permissions_set_readonly_false)]
                may.set_readonly(false);
                let _ = std::fs::set_permissions(&path, may);
            }
            // A second name for the old file costs no space, and lets it come
            // back. Some disks, like exFAT ones, cannot do that, so they get a copy.
            link(&path, &old(name))
                .or_else(|_| std::fs::copy(&path, old(name)).map(|_| ()))
                .map_err(explain)
                .with_context(|| format!("could not keep the old {name} until the new one is in"))?;
        }
        // From here on the files could be in the game, whatever happens next.
        let built: Vec<_> = files.iter().map(|(name, hash, _)| (*name, hash.clone())).collect();
        remember_built(game, backup, &built)
    };
    if let Err(e) = prepare() {
        clean_up();
        return Err(e.context("the game was not changed"));
    }
    let there: Vec<bool> = files.iter().map(|(name, ..)| old(name).exists()).collect();
    for (i, (name, ..)) in files.iter().enumerate() {
        let Err(e) = std::fs::rename(new(name), sfx.join(name)) else { continue };
        let reason = explain(why_stuck(&sfx.join(name), e));
        let mut stuck = Vec::new();
        for ((done, ..), was_there) in files[..i].iter().zip(&there) {
            let back = if *was_there {
                std::fs::rename(old(done), sfx.join(done))
            } else {
                std::fs::remove_file(sfx.join(done))
            };
            if back.is_err() {
                stuck.push(*done);
            }
        }
        clean_up();
        return Err(reason.context(if stuck.is_empty() {
            format!("could not replace {name}; the game is as it was")
        } else {
            format!(
                "could not replace {name}, and {} could not go back to what it was. The game now has sounds of two \
                 packs. Install again, or put the original sounds back",
                stuck.join(" and ")
            )
        }));
    }
    clean_up();
    Ok(())
}

/// Windows says "access denied" when a file cannot be replaced because another
/// program has it open. Asking to have the file alone gives the real reason, also
/// when that program lets others write to it.
fn why_stuck(path: &Path, said: std::io::Error) -> std::io::Error {
    if said.kind() != ErrorKind::PermissionDenied {
        return said;
    }
    let mut how = File::options();
    how.write(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut how, 0);
    // If this works the rights are fine, and the other program just let go.
    how.open(path).err().unwrap_or_else(|| std::io::Error::from_raw_os_error(IN_USE[0]))
}

fn write_checked(path: &PathBuf, data: &[u8], hash: &str) -> Result<()> {
    let write = || {
        let mut file = std::fs::File::create(path)?;
        file.write_all(data)?;
        // Without this a power cut could leave a file full of zeros.
        file.sync_all()?;
        std::fs::read(path)
    };
    let back = write().map_err(explain)?;
    ensure!(sha1_hex(&back) == hash, "it did not copy correctly");
    Ok(())
}

/// What Windows says when another program has a file open.
const IN_USE: [i32; 2] = [32, 33];

/// Turns the reasons players run into into plain words.
fn explain(e: std::io::Error) -> anyhow::Error {
    match e.kind() {
        ErrorKind::PermissionDenied => anyhow::Error::new(NeedsAdmin),
        ErrorKind::StorageFull => anyhow!("the disk with the game on it is full"),
        ErrorKind::ReadOnlyFilesystem => anyhow!("the disk with the game on it cannot be written to"),
        _ if e.raw_os_error().is_some_and(|c| IN_USE.contains(&c)) => {
            anyhow!("another program is using the file. Close the game, OpenIV and the launcher, then try again")
        }
        _ => e.into(),
    }
}

/// The games that are running and would have the sound files open.
pub fn running() -> Vec<&'static str> {
    let mut found: Vec<_> = processes().iter().filter_map(|p| game_of(p)).collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// Which game a program belongs to. FiveM's helpers, such as its browser and
/// its Rockstar login, can stay behind after it closes and do not touch the
/// game files, so they do not count.
fn game_of(process: &str) -> Option<&'static str> {
    let name = process.to_lowercase();
    let game = name.starts_with("fivem_") && (name.ends_with("_gtaprocess.exe") || name.ends_with("_gameprocess.exe"));
    match name.as_str() {
        "fivem.exe" => Some("FiveM"),
        _ if game => Some("FiveM"),
        // The second name of each is the copy that BattlEye starts.
        "gta5.exe" | "gta5_be.exe" | "gta5_enhanced.exe" | "gta5_enhanced_be.exe" => Some("GTA V"),
        _ => None,
    }
}

/// File names of everything that is running. Empty if Windows does not say:
/// a file that is in use then stops the install with a clear message.
#[cfg(windows)]
fn processes() -> Vec<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    let mut names = Vec::new();
    // Safe because the entry says how large it is, and the handle is closed once.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return names;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(list, &mut entry);
        while more != 0 {
            let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
            names.push(String::from_utf16_lossy(&entry.szExeFile[..end]));
            more = Process32NextW(list, &mut entry);
        }
        CloseHandle(list);
    }
    names
}

#[cfg(not(windows))]
fn processes() -> Vec<String> {
    vec![]
}

pub fn ensure_closed() -> Result<()> {
    // Lets test builds install into a copy of the game while it is running.
    if cfg!(debug_assertions) && std::env::var_os("SOUNDSMITH_TEST_GAME_OPEN").is_some() {
        return Ok(());
    }
    match running().first() {
        Some(game) => bail!(GameRunning(game)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_games_themselves_count_as_running() {
        for (process, want) in [
            ("GTA5.exe", Some("GTA V")),
            ("GTA5_Enhanced.exe", Some("GTA V")),
            ("FiveM.exe", Some("FiveM")),
            ("FiveM_b3258_GTAProcess.exe", Some("FiveM")),
            ("FiveM_GTAProcess.exe", Some("FiveM")),
            ("FiveM_b2802_GameProcess.exe", Some("FiveM")),
            ("FiveM_ChromeBrowser", None),
            ("FiveM_ROSLauncher.exe", None),
            ("FiveM_b3258_DumpServer.exe", None),
            ("FiveM.exe.old", None),
            ("Soundsmith.exe", None),
            ("explorer.exe", None),
        ] {
            assert_eq!(game_of(process), want, "{process}");
        }
    }

    #[test]
    fn lists_processes_quickly() {
        let start = std::time::Instant::now();
        let found = processes();
        let took = start.elapsed();
        if cfg!(windows) {
            let me = std::env::current_exe().unwrap();
            let me = me.file_name().unwrap().to_string_lossy().into_owned();
            assert!(found.contains(&me), "{me} is not in {found:?}");
        }
        println!("{} processes in {took:?}", found.len());
        assert!(took.as_millis() < 500);
    }

    /// A game folder with tiny files in it.
    struct Small(PathBuf);

    impl Small {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("soundsmith-put-{name}-{}", std::process::id()));
            std::fs::create_dir_all(sfx_folder(&folder)).unwrap();
            for name in ARCHIVES {
                std::fs::write(sfx_folder(&folder).join(name), "the earlier pack").unwrap();
            }
            Small(folder)
        }
        fn put(&self, text: &str) -> Result<()> {
            let files = ARCHIVES.map(|n| (n, text.as_bytes().to_vec())).into();
            // Like a disk without second names for files.
            put_with(files, &self.0, &self.0.join("backup"), &|_, _| Err(ErrorKind::Unsupported.into()))
        }
        /// Everything in the folder, with its contents.
        fn files(&self) -> Vec<(String, String)> {
            let all = std::fs::read_dir(sfx_folder(&self.0)).unwrap().map(|f| f.unwrap());
            let mut all: Vec<_> = all
                .map(|f| (f.file_name().into_string().unwrap(), std::fs::read_to_string(f.path()).unwrap()))
                .collect();
            all.sort();
            all
        }
    }

    impl Drop for Small {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_one_program_at_a_time_changes_the_game() {
        let game = Small::new("alone");
        let before = game.files();
        let file = sfx_folder(&game.0).join("soundsmith-in-use");
        let other = alone(&file).unwrap();
        assert!(other.is_some() && alone(&file).unwrap().is_none());
        let error = game.put("the new pack").unwrap_err().to_string();
        assert!(error.contains("another Soundsmith"), "{error}");
        drop(other);
        // Nothing of it stays behind.
        assert_eq!(game.files(), before);
        game.put("the new pack").unwrap();
    }

    #[test]
    fn leftovers_of_a_power_cut_go_away() {
        let game = Small::new("left");
        let before = game.files();
        for ending in ["new", "old"] {
            std::fs::write(sfx_folder(&game.0).join(format!("{PAIN}.soundsmith-{ending}")), "half").unwrap();
        }
        // Everything is right already, so there is nothing else to do.
        game.put("the earlier pack").unwrap();
        assert_eq!(game.files(), before);
    }

    #[cfg(windows)]
    #[test]
    fn a_failed_install_puts_the_earlier_pack_back_on_any_disk() {
        use std::os::windows::fs::OpenOptionsExt;
        let game = Small::new("back");
        let before = game.files();
        let open =
            std::fs::OpenOptions::new().read(true).share_mode(1).open(sfx_folder(&game.0).join(ARCHIVES[1])).unwrap();
        let error = format!("{:#}", game.put("the new pack").unwrap_err());
        assert!(error.contains("the game is as it was") && error.contains("another program"), "{error}");
        assert_eq!(game.files(), before);
        drop(open);
        // One that lets others read and write is in the way as well. That is no
        // reason to start again as administrator.
        let open =
            std::fs::OpenOptions::new().read(true).share_mode(3).open(sfx_folder(&game.0).join(ARCHIVES[1])).unwrap();
        let error = game.put("the new pack").unwrap_err();
        assert!(error.downcast_ref::<NeedsAdmin>().is_none(), "{error:#}");
        assert!(format!("{error:#}").contains("another program"), "{error:#}");
        assert_eq!(game.files(), before);
        drop(open);
        // A file that was not there before does not stay either.
        let first = sfx_folder(&game.0).join(ARCHIVES[0]);
        std::fs::remove_file(&first).unwrap();
        let open =
            std::fs::OpenOptions::new().read(true).share_mode(1).open(sfx_folder(&game.0).join(ARCHIVES[1])).unwrap();
        assert!(game.put("the new pack").is_err());
        assert!(!first.exists());
        drop(open);
        game.put("the new pack").unwrap();
        assert!(game.files().len() == 2 && game.files().iter().all(|f| f.1 == "the new pack"));
    }

    #[test]
    fn a_blocked_folder_can_be_told_apart() {
        let e = explain(ErrorKind::PermissionDenied.into()).context("could not copy RESIDENT.rpf");
        assert!(e.downcast_ref::<NeedsAdmin>().is_some());
        let e: anyhow::Error = GameRunning("FiveM").into();
        assert!(e.context("no").downcast_ref::<GameRunning>().is_some());
        let e = explain(std::io::Error::from_raw_os_error(32));
        assert!(e.downcast_ref::<NeedsAdmin>().is_none() && e.to_string().contains("using the file"));
    }
}
