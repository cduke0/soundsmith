//! New versions of the app: finding one on GitHub, downloading it, and putting
//! it in. `docs/releasing.md` tells how one gets there.
//!
//! A new version goes in when the player presses the button for it. If they
//! close the app instead, it goes in at the next start, before the window
//! opens. Not while the app closes, although that would save a moment: the
//! installer writes over the program itself and ends every copy that is open.
//! When Windows is shutting down it could be cut off halfway, and somebody who
//! opens the app again right away would find it broken or lose it again. At the
//! start nothing is open that could get lost, the installer shows how far it
//! is, and it starts the app when it is done.

use crate::elevate;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use studio::Studio;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Error, Update, UpdaterBuilder, UpdaterExt};
use tauri_plugin_window_state::AppHandleExt;

/// The app's page on GitHub. `Cargo.toml` is the only place that has it.
const HOME: &str = env!("CARGO_PKG_REPOSITORY");
/// By then the app has read the game and its sounds.
const FIRST_LOOK: Duration = Duration::from_secs(8);
const LOOK_AGAIN: Duration = Duration::from_secs(4 * 60 * 60);
/// When nothing arrives for this long, the connection is gone.
const PATIENCE: Duration = Duration::from_secs(30);
/// After this many starts that did not get it in, only the button tries again.
const MOST_TRIES: u32 = 2;

const PACKAGE: &str = "setup.exe";
const ABOUT: &str = "update.json";

/// The commands that this answers. All others are for `studio`.
pub const COMMANDS: [&str; 4] = ["update", "check_update", "install_update", "open_download"];

/// `Update` in `app/ui/src/lib/api.ts`.
#[derive(Clone, Default, Serialize)]
struct News {
    installed: bool,
    found: Option<Found>,
    doing: Option<Doing>,
    done: f32,
}

#[derive(Clone, Serialize)]
struct Found {
    version: String,
    notes: String,
    ready: bool,
}

impl Found {
    fn new(update: &Update, ready: bool) -> Self {
        Found { version: update.version.clone(), notes: update.body.clone().unwrap_or_default(), ready }
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
enum Doing {
    Looking,
    Loading,
}

/// Kept beside the downloaded file, which stays when the app is closed.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct About {
    /// What GitHub said about it, with the signature the file has to fit.
    release: Value,
    /// How many starts tried to put it in.
    tries: u32,
}

pub struct Updates {
    news: Mutex<News>,
    /// Held while looking, so nothing is downloaded twice at once.
    looking: tauri::async_runtime::Mutex<()>,
}

impl Updates {
    fn news(&self) -> News {
        self.news.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Changes what is known, and tells the screens.
    fn tell(&self, app: &AppHandle, change: impl FnOnce(&mut News)) {
        let mut news = self.news.lock().unwrap_or_else(PoisonError::into_inner);
        change(&mut news);
        let _ = app.emit("update", &*news);
    }
}

/// Puts in what an earlier start downloaded. If there is nothing, the app opens
/// as usual, and this looks for something new now and then.
pub fn start(app: &AppHandle) {
    let news = News { installed: is_installed(app), ..News::default() };
    let installed = news.installed;
    app.manage(Updates { news: Mutex::new(news), looking: Default::default() });
    let studio = app.state::<Arc<Studio>>().inner().clone();
    if installed {
        put_in_at_start(app, &studio);
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_LOOK);
        loop {
            if studio.auto_update() {
                // Nobody asked, so nobody has to hear that it did not work.
                let _ = tauri::async_runtime::block_on(look(&app));
            }
            std::thread::sleep(LOOK_AGAIN);
        }
    });
}

/// Every answer is what is known afterwards.
pub async fn call(app: &AppHandle, command: &str) -> Result<Value, String> {
    match command {
        "check_update" => look(app).await?,
        "install_update" => {
            let app = app.clone();
            let work = tauri::async_runtime::spawn_blocking(move || put_in_now(&app));
            work.await.unwrap_or_else(|_| Err("Something went wrong inside the app.".into()))?;
        }
        "open_download" => open_download()?,
        _ => {}
    }
    Ok(json!(app.state::<Updates>().news()))
}

fn builder(app: &AppHandle) -> Result<UpdaterBuilder, Error> {
    let address = format!("{HOME}/releases/latest/download/latest.json");
    let builder = app.updater_builder().endpoints(vec![address.parse()?])?;
    // The same words from everyone. They tell nothing about the player or the PC.
    let builder = builder.header("User-Agent", "Soundsmith")?;
    Ok(builder.configure_client(|client| client.connect_timeout(PATIENCE).read_timeout(PATIENCE)))
}

async fn look(app: &AppHandle) -> Result<(), String> {
    let updates = app.state::<Updates>();
    let _alone = updates.looking.lock().await;
    updates.tell(app, |n| n.doing = Some(Doing::Looking));
    let result = fetch(app, &updates).await;
    updates.tell(app, |n| (n.doing, n.done) = (None, 0.0));
    result
}

async fn fetch(app: &AppHandle, updates: &Updates) -> Result<(), String> {
    let updater = builder(app).and_then(UpdaterBuilder::build).map_err(plain)?;
    let Some(update) = updater.check().await.map_err(plain)? else {
        // One that was there before has been taken back, so it should not go in.
        forget(app);
        return Ok(());
    };
    let news = updates.news();
    if news.found.is_some_and(|f| f.ready && f.version == update.version) {
        return Ok(());
    }
    updates.tell(app, |n| n.found = Some(Found::new(&update, false)));
    if !news.installed {
        return Ok(());
    }
    updates.tell(app, |n| n.doing = Some(Doing::Loading));
    let (mut here, mut told) = (0, 0);
    let count = |part: usize, whole: Option<u64>| {
        here += part as u64;
        let percent = here * 100 / whole.unwrap_or(u64::MAX).max(1);
        if percent > told {
            told = percent;
            updates.tell(app, |n| n.done = percent as f32 / 100.0);
        }
    };
    let package = update.download(count, || {}).await.map_err(plain)?;
    let about = About { release: update.raw_json.clone(), tries: 0 };
    let saved = folder(app).is_some_and(|f| save(&f, &about, &package).is_ok());
    if !saved {
        return Err("The new version could not be saved. Make room on the drive with Windows and try again.".into());
    }
    updates.tell(app, |n| n.found = Some(Found::new(&update, true)));
    Ok(())
}

/// What went wrong, for a player who pressed a button.
fn plain(e: Error) -> String {
    let text = match e {
        Error::Reqwest(_) | Error::Network(_) => {
            "Soundsmith could not reach GitHub. Check your internet connection and try again."
        }
        Error::ReleaseNotFound => "GitHub does not know of any version right now. Try again later.",
        Error::Minisign(_) | Error::SignedVersionMismatch { .. } | Error::MissingSignedVersion => {
            "The download was not the version it should be, so it was thrown away. Try again later."
        }
        Error::Io(_) => "Windows did not let the new version in. Try again, or start Soundsmith again first.",
        _ => "That did not work. Try again later.",
    };
    text.into()
}

// ---- The downloaded version ----

fn folder(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_local_data_dir().ok()?.join("update"))
}

fn save(folder: &Path, about: &About, package: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    std::fs::write(folder.join(PACKAGE), package)?;
    note(folder, about)
}

fn note(folder: &Path, about: &About) -> std::io::Result<()> {
    std::fs::write(folder.join(ABOUT), serde_json::to_vec(about)?)
}

fn read(folder: &Path) -> Option<(About, Vec<u8>)> {
    let about = serde_json::from_slice(&std::fs::read(folder.join(ABOUT)).ok()?).ok()?;
    Some((about, std::fs::read(folder.join(PACKAGE)).ok()?))
}

fn forget(app: &AppHandle) {
    if let Some(folder) = folder(app) {
        let _ = std::fs::remove_dir_all(folder);
    }
    app.state::<Updates>().tell(app, |n| n.found = None);
}

/// Only when it is newer than this version and exactly what was signed.
fn waiting(app: &AppHandle, builder: UpdaterBuilder) -> Option<(About, Update, Vec<u8>)> {
    let (about, package) = read(&folder(app)?)?;
    let update = builder.build().ok()?.restore_update(about.release.clone()).ok()??;
    update.verify(&package).ok()?;
    Some((about, update, package))
}

// ---- Putting it in ----

/// Comes back when the app should open as it is. Otherwise the plugin starts
/// the installer and ends the app on the spot. The installer then opens the
/// new version with the same arguments, such as a pack to open.
fn put_in_at_start(app: &AppHandle, studio: &Studio) {
    let Some((about, update, package)) = builder(app).ok().and_then(|b| waiting(app, b)) else {
        return forget(app);
    };
    if goes_in_at_start(studio.auto_update(), elevate::started_again(), about.tries) {
        // Written down first, or one that never gets in would keep the app from opening.
        let about = About { tries: about.tries + 1, ..about };
        if folder(app).is_some_and(|f| note(&f, &about).is_ok()) {
            let _ = update.install(&package);
        }
    }
    app.state::<Updates>().tell(app, |n| n.found = Some(Found::new(&update, true)));
}

/// A player who has just started it again as administrator is in the middle of
/// something, and the installer would open it without those rights.
fn goes_in_at_start(auto_update: bool, started_again: bool, tries: u32) -> bool {
    auto_update && !started_again && tries < MOST_TRIES
}

/// For the button. Only comes back when it did not work, like the one above.
fn put_in_now(app: &AppHandle) -> Result<(), String> {
    let studio = app.state::<Arc<Studio>>();
    // Kept until the app ends, so no install of a pack can begin in between.
    let _still = studio.hold_still().ok_or("Soundsmith is still writing files. Try again when it is done.")?;
    // The plugin would pass on the arguments of this start, and open the same
    // pack file a second time. `/R` alone starts the new version without them.
    let builder = builder(app).map_err(plain)?.restart_after_install(false).installer_arg("/R");
    let Some((_, update, package)) = waiting(app, builder) else {
        forget(app);
        return Err("The downloaded version is gone or damaged. Check for updates again in Settings.".into());
    };
    let _ = app.save_window_state(crate::remembered());
    update.install(&package).map_err(plain)
}

// ---- Windows ----

/// Whether the installer would put a new version over this copy. It leaves any
/// other alone, such as the plain program in a folder of its own, or one that
/// was just built.
fn is_installed(app: &AppHandle) -> bool {
    let name = &app.package_info().name;
    let (Ok(program), Ok(local)) = (std::env::current_exe(), app.path().local_data_dir()) else { return false };
    // It goes where the last version is, and without one to its usual folder.
    let last = uninstaller(name).map(|u| PathBuf::from(u.trim_matches('"')));
    are_together(&program, &last.unwrap_or_else(|| local.join(name).join("uninstall.exe")))
}

fn are_together(a: &Path, b: &Path) -> bool {
    let folder = |file: &Path| Some(std::fs::canonicalize(file).ok()?.parent()?.to_path_buf());
    folder(a).is_some_and(|f| folder(b) == Some(f))
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// What Windows starts to remove the app, in quotes. The installer looks here
/// too, to find the last version.
#[cfg(windows)]
fn uninstaller(name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let key = wide(&format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{name}"));
    let value = wide("UninstallString");
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    // Safe because the names end with a zero, and `size` is the room there is.
    let failed = unsafe {
        let (kind, into) = (std::ptr::null_mut(), text.as_mut_ptr().cast());
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, kind, into, &mut size)
    };
    let text = text.split(|c| *c == 0).next()?;
    (failed == 0).then(|| String::from_utf16_lossy(text))
}

#[cfg(not(windows))]
fn uninstaller(_: &str) -> Option<String> {
    None
}

/// Shows the newest version in the browser, for a copy that cannot be replaced.
#[cfg(windows)]
fn open_download() -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let (verb, page) = (wide("open"), wide(&format!("{HOME}/releases/latest")));
    // Safe because both texts end with a zero and live until the call is over.
    let result = unsafe {
        let none = std::ptr::null();
        ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), page.as_ptr(), none, none, SW_SHOWNORMAL)
    };
    // Windows returns a number over 32 when it worked.
    if result as usize > 32 {
        return Ok(());
    }
    Err(format!("Windows could not open your browser. The new version is at {HOME}/releases"))
}

#[cfg(not(windows))]
fn open_download() -> Result<(), String> {
    Err("This only works on Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("soundsmith-{name}-{}", std::process::id()))
    }

    #[test]
    fn knows_when_to_go_in_by_itself() {
        assert!(goes_in_at_start(true, false, 0));
        assert!(goes_in_at_start(true, false, MOST_TRIES - 1));
        // Turned off, in the middle of something, or it never works.
        assert!(!goes_in_at_start(false, false, 0));
        assert!(!goes_in_at_start(true, true, 0));
        assert!(!goes_in_at_start(true, false, MOST_TRIES));
    }

    #[test]
    fn a_download_is_still_there_later() {
        let folder = temp("update");
        assert!(read(&folder).is_none());
        let about = About { release: json!({ "version": "9.0.0" }), tries: 0 };
        save(&folder, &about, b"MZ").unwrap();
        note(&folder, &About { tries: 1, ..about }).unwrap();
        let (about, package) = read(&folder).unwrap();
        assert_eq!((about.tries, about.release["version"].as_str(), package), (1, Some("9.0.0"), b"MZ".to_vec()));
        std::fs::remove_file(folder.join(PACKAGE)).unwrap();
        assert!(read(&folder).is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn only_the_installed_copy_is_replaced() {
        let folder = temp("installed");
        let other = folder.join("Downloads");
        std::fs::create_dir_all(&other).unwrap();
        for file in [folder.join("app.exe"), folder.join("uninstall.exe"), other.join("app.exe")] {
            std::fs::write(file, "").unwrap();
        }
        assert!(are_together(&folder.join("app.exe"), &folder.join("uninstall.exe")));
        assert!(!are_together(&other.join("app.exe"), &folder.join("uninstall.exe")));
        // It was removed, and only its entry is left.
        assert!(!are_together(&folder.join("app.exe"), &folder.join("gone.exe")));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_address_can_be_added_to() {
        assert!(HOME.starts_with("https://github.com/") && !HOME.ends_with('/'), "{HOME}");
    }
}
