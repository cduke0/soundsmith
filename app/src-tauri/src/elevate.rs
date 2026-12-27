//! Starting again as administrator, for games in protected folders. Windows
//! asks the player first.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};

/// Tells the new copy which one it replaces.
const AFTER: &str = "--after";
/// Tells it where the player's packs are. The administrator can be another
/// Windows user, with a folder of their own.
const DATA: &str = "--data";

/// Starts a second copy as administrator. The caller closes this one.
#[cfg(windows)]
pub fn start_again(data: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let exe = std::env::current_exe().map_err(|e| format!("The app could not find its own file: {e}."))?;
    let wide = |text: &std::ffi::OsStr| -> Vec<u16> { text.encode_wide().chain([0]).collect() };
    let (verb, file) = (wide("runas".as_ref()), wide(exe.as_os_str()));
    // A folder name cannot have a quote in it. The dot keeps a last \ from hiding the closing one.
    let arguments = wide(format!("{AFTER} {} {DATA} \"{}\"", std::process::id(), data.join(".").display()).as_ref());
    // Safe because every text ends with a zero and lives until the call is over.
    let result = unsafe {
        let none = std::ptr::null();
        ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), arguments.as_ptr(), none, SW_SHOWNORMAL)
    };
    // Windows returns a number over 32 when it worked.
    if result as usize > 32 {
        return Ok(());
    }
    Err("Windows did not start the app as administrator. Choose Yes when it asks.".into())
}

#[cfg(not(windows))]
pub fn start_again(_: &Path) -> Result<(), String> {
    Err("This only works on Windows.".into())
}

fn argument(name: &str) -> Option<String> {
    std::env::args().skip_while(|a| a != name).nth(1)
}

/// Whether this copy was started by the last one, to be administrator.
pub fn started_again() -> bool {
    argument(AFTER).is_some()
}

/// The data folder this copy was told to use, if it was told. The error is that
/// folder when it cannot be opened.
pub fn data_folder() -> Result<Option<PathBuf>, PathBuf> {
    usable(argument(DATA).map(PathBuf::from))
}

fn usable(folder: Option<PathBuf>) -> Result<Option<PathBuf>, PathBuf> {
    match folder {
        Some(folder) if std::fs::read_dir(&folder).is_err() => Err(folder),
        folder => Ok(folder),
    }
}

/// Another copy has the data folder.
#[derive(Debug)]
pub struct AlreadyOpen;

/// Marks the data folder as in use for as long as the file is kept open. A
/// copy that runs as administrator is invisible to the usual check, so two
/// could change the same packs.
pub fn claim(file: &Path) -> Result<Option<File>, AlreadyOpen> {
    if let Some(folder) = file.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    // Without the file there is nothing to go by. The app will say what is
    // wrong with the folder when it saves something.
    let Ok(open) = File::options().create(true).write(true).truncate(false).open(file) else { return Ok(None) };
    match open.try_lock() {
        Err(TryLockError::WouldBlock) => Err(AlreadyOpen),
        _ => Ok(Some(open)),
    }
}

/// Says why this copy closes again, when there is no window yet to say it in.
#[cfg(windows)]
pub fn say(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_SETFOREGROUND};
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let (text, title) = (wide(text), wide("Soundsmith"));
    // Safe because both texts end with a zero and live until the box is closed.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONINFORMATION | MB_SETFOREGROUND) };
}

#[cfg(not(windows))]
pub fn say(_: &str) {}

/// Only one copy of the app runs at a time, so a new one that was started as
/// administrator waits until the old one is gone.
pub fn wait_for_the_last_one() {
    if let Some(process) = argument(AFTER).and_then(|a| a.parse::<u32>().ok()) {
        wait_for(process);
    }
}

#[cfg(windows)]
fn wait_for(process: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    const LONGEST: u32 = 10_000;
    // Safe because the handle is checked and closed once.
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, process);
        if !handle.is_null() {
            WaitForSingleObject(handle, LONGEST);
            CloseHandle(handle);
        }
    }
}

#[cfg(not(windows))]
fn wait_for(_: u32) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_cannot_be_opened_is_not_ignored() {
        let here = std::env::temp_dir();
        assert_eq!(usable(None), Ok(None));
        assert_eq!(usable(Some(here.clone())), Ok(Some(here.clone())));
        // Such as a network drive, which the administrator does not have.
        let gone = here.join("soundsmith-no-such-folder");
        assert_eq!(usable(Some(gone.clone())), Err(gone));
    }

    #[test]
    fn a_folder_is_only_claimed_once() {
        let file = std::env::temp_dir().join(format!("soundsmith-claim-{}", std::process::id())).join("in-use");
        let first = claim(&file);
        assert!(matches!(first, Ok(Some(_))));
        assert!(claim(&file).is_err());
        drop(first);
        assert!(matches!(claim(&file), Ok(Some(_))));
        // A folder that cannot be written to is no reason to stay closed.
        assert!(matches!(claim(file.parent().unwrap()), Ok(None)));
        std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
    }
}
