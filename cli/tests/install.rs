//! Builds, installs and restores a pack with the real program.
//!
//! `SOUNDSMITH_TEST_GAME=D:/some/copy cargo test -p soundsmith -- --ignored`
//!
//! Never point this at the game you play. It is put back at the end, but it is
//! only run on request, because other tests use the same copy.

use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use studio::{Reply, Studio};

/// Puts the game back and removes the test's own files, also when a check fails.
struct PutBack {
    game: PathBuf,
    data: PathBuf,
}

impl Drop for PutBack {
    fn drop(&mut self) {
        let backup = self.data.join("backup");
        if backup.exists() {
            let done = pack_builder::install::restore(&self.game, &backup);
            println!("put back: {done:?}");
        }
        let _ = std::fs::remove_dir_all(&self.data);
    }
}

#[test]
#[ignore]
fn the_app_knows_what_was_installed_from_a_terminal() {
    let Some(game) = std::env::var_os("SOUNDSMITH_TEST_GAME").map(PathBuf::from) else { return };
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-{}", std::process::id()));
    std::fs::create_dir_all(&data).unwrap();
    let _put_back = PutBack { game: game.clone(), data: data.clone() };
    let run = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_soundsmith"));
        let out = command.args(args).arg("--game").arg(&game).env("SOUNDSMITH_DATA", &data).output().unwrap();
        let text = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned();
        println!("> {}\n{text}", args.join(" "));
        (out.status.success(), text)
    };
    // The app is open all the time.
    let app = Studio::new(data.clone(), Some(game.clone()));
    let ask = |command: &str| match app.call(command, json!({})).unwrap() {
        Reply::Json(answer) => answer,
        Reply::Bytes(_) => panic!("{command} gave a sound"),
    };
    let state = || ask("state");
    ask("start");
    assert_eq!(state()["now"], json!("original"), "put the test game back first");
    // It makes a safe copy of the game's files on the side.
    while !data.join("backup/originals.json").exists() {
        std::thread::sleep(Duration::from_millis(100));
    }

    let pack = data.join("pack.json");
    let write = |name: &str, change: &str| {
        std::fs::write(
            &pack,
            format!(r#"{{"name": "{name}", "changes": [{{"slot": "RESIDENT/weather", {change}}}]}}"#),
        )
        .unwrap();
    };
    let build = || assert!(run(&["build", &pack.to_string_lossy()]).0);
    assert!(!run(&["install"]).0, "there is nothing to install yet");
    write("No rain", r#""mute": true"#);
    build();
    let installed = run(&["install"]);
    let there = state();
    // Building something else does not make the app think the game changed.
    write("Less rain", r#""gain_db": -3"#);
    build();
    let later = state();
    let status = run(&["status"]);
    let restored = run(&["restore"]);
    let after = state();

    assert!(restored.0 && installed.0 && status.0);
    for state in [there, later] {
        assert_eq!(
            (&state["now"], &state["pack"]["name"], &state["pack"]["id"]),
            (&json!("ours"), &json!("No rain"), &json!(""))
        );
    }
    assert!(status.1.contains("RESIDENT.rpf: this pack"), "{}", status.1);
    assert_eq!((&after["now"], &after["pack"]), (&json!("original"), &Value::Null));
}
