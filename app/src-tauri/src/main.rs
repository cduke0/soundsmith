//! The window. Everything it can do is in the `studio` crate; this only passes
//! the screens' requests on.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod elevate;
mod update;

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use studio::{Problem, Reply, Studio};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tauri_plugin_window_state::StateFlags;

/// The screens show the window once they are drawn. If they never do, it
/// appears anyway after this long, so a mistake there is not invisible.
const SHOW_ANYWAY: Duration = Duration::from_secs(4);

/// The pack the app was started with, until the screens ask for it.
struct OpenedWith(Mutex<Option<PathBuf>>);

/// Kept open for as long as the app runs.
struct Claimed(#[allow(dead_code)] Option<std::fs::File>);

/// Runs one command from `app/ui/src/lib/api.ts`.
#[tauri::command]
async fn call(
    app: AppHandle,
    studio: State<'_, Arc<Studio>>,
    command: String,
    args: Value,
) -> Result<Response, Problem> {
    if command == "restart_as_admin" {
        elevate::start_again(studio.data_folder()).map_err(|message| Problem { message, code: None })?;
        app.exit(0);
        return Ok(Response::new("null".to_string()));
    }
    if update::COMMANDS.contains(&command.as_str()) {
        let news = update::call(&app, &command).await.map_err(|message| Problem { message, code: None })?;
        return Ok(Response::new(news.to_string()));
    }
    let studio = studio.inner().clone();
    // Some commands take seconds, and none of them may hold up the window.
    let work = tauri::async_runtime::spawn_blocking(move || {
        let reply = studio.call(&command, args).map_err(|e| Problem::from(&e))?;
        if let ("open_clip" | "fetch_clip", Some(file)) = (command.as_str(), studio.open_clip_file()) {
            // The screens may show this one video, and no other file.
            let _ = app.asset_protocol_scope().allow_file(file);
        }
        Ok(match reply {
            Reply::Json(value) => Response::new(value.to_string()),
            Reply::Bytes(bytes) => Response::new(bytes),
        })
    });
    work.await.unwrap_or_else(|_| Err(Problem { message: "Something went wrong inside the app.".into(), code: None }))
}

/// The pack file the app was started with, if any. Only answers once.
#[tauri::command]
fn opened_with(file: State<OpenedWith>) -> Option<PathBuf> {
    file.0.lock().ok()?.take()
}

/// A pack file among the arguments. Windows passes one when a player double-clicks it.
fn pack_file(args: impl IntoIterator<Item = String>, folder: &Path) -> Option<PathBuf> {
    let files = args.into_iter().skip(1).map(|a| folder.join(a));
    files.into_iter().find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("soundpack")) && p.is_file())
}

fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// What a new window has in common with the last one.
fn remembered() -> StateFlags {
    StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED
}

fn main() {
    elevate::wait_for_the_last_one();
    let given = pack_file(std::env::args(), &std::env::current_dir().unwrap_or_default());
    let studio = match elevate::data_folder() {
        Ok(folder) => folder.map_or_else(Studio::from_env, |folder| Studio::new(folder, None)),
        // With another folder the player's packs and originals would seem to be gone.
        Err(folder) => {
            elevate::say(&format!(
                "As administrator, Windows does not let Soundsmith open the folder with your packs and the original \
                 game files:\n\n{}\n\nThis happens when it is on a network drive. Close this message and start \
                 Soundsmith normally. To install packs, move your data to a folder on this PC first.",
                folder.display()
            ));
            std::process::exit(1);
        }
    };
    let studio = Arc::new(studio);
    let (in_use, claimed, closing) = (studio.in_use(), studio.clone(), studio.clone());
    tauri::Builder::default()
        // Has to be the first plugin, so a second start ends before it does anything.
        .plugin(tauri_plugin_single_instance::init(|app, args, folder| {
            show(app);
            if let Some(file) = pack_file(args, Path::new(&folder)) {
                let _ = app.emit("open-file", file);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_window_state::Builder::new().with_state_flags(remembered()).build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(studio)
        .manage(OpenedWith(Mutex::new(given)))
        .setup(move |app| {
            // By now the usual check has let this copy through.
            match elevate::claim(&in_use) {
                Ok(file) => _ = app.manage(Claimed(file)),
                Err(elevate::AlreadyOpen) => {
                    elevate::say("Soundsmith is already open as administrator. Use that window, or close it first.");
                    std::process::exit(0);
                }
            }
            claimed.tidy();
            // Only now is it certain that no other copy is open.
            update::start(app.handle());
            let app = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(SHOW_ANYWAY);
                let window = app.get_webview_window("main");
                if window.is_some_and(|w| !w.is_visible().unwrap_or(true)) {
                    show(&app);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call, opened_with])
        .build(tauri::generate_context!())
        .expect("the window could not be opened")
        .run(move |_, event| {
            if let RunEvent::Exit = event {
                closing.close();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_pack_among_the_arguments() {
        let folder = std::env::temp_dir().join(format!("soundsmith-app-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("A b.SoundPack"), "").unwrap();
        let args = |all: &[&str]| all.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        assert_eq!(pack_file(args(&["app.exe", "--x", "A b.SoundPack"]), &folder), Some(folder.join("A b.SoundPack")));
        for none in [&["A b.SoundPack"][..], &["app.exe"], &["app.exe", "gone.soundpack"], &["app.exe", "a.zip"]] {
            assert_eq!(pack_file(args(none), &folder), None, "{none:?}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
