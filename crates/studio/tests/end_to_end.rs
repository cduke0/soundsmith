//! Walks through the whole app with a copy of the game.
//!
//! `SOUNDSMITH_TEST_GAME=D:/some/copy cargo test -p studio --test end_to_end`
//!
//! The copy gets a pack installed and is put back at the end. Never point this
//! at the game you play.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Instant;
use studio::{Reply, Studio};

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(s: &Studio, command: &str, args: Value) -> Reply {
    let start = Instant::now();
    let reply = s.call(command, args).unwrap_or_else(|e| panic!("{command}: {e:#}"));
    println!("{command:18} {:6} ms", start.elapsed().as_millis());
    reply
}

fn call(s: &Studio, command: &str, args: Value) -> Value {
    match run(s, command, args) {
        Reply::Json(v) => v,
        Reply::Bytes(_) => panic!("{command} gave a sound"),
    }
}

/// The samples of a WAV, to tell sounds apart.
fn sound(s: &Studio, command: &str, args: Value) -> Vec<u8> {
    match run(s, command, args) {
        Reply::Bytes(b) => {
            assert_eq!(&b[..4], b"RIFF", "{command}");
            assert!(b.len() > 1000 && b[44..].iter().any(|v| *v != 0), "{command} is silent");
            b
        }
        Reply::Json(_) => panic!("{command} gave no sound"),
    }
}

fn game_files(game: &Path) -> Vec<Vec<u8>> {
    let folder = game.join("x64/audio/sfx");
    ["WEAPONS_PLAYER.rpf", "RESIDENT.rpf"].iter().map(|n| std::fs::read(folder.join(n)).unwrap()).collect()
}

#[test]
fn from_the_first_start_to_putting_the_game_back() {
    let Some(game) = std::env::var_os("SOUNDSMITH_TEST_GAME").map(PathBuf::from) else {
        println!("skipped: SOUNDSMITH_TEST_GAME is not set");
        return;
    };
    let before = game_files(&game);
    let temp = Temp(std::env::temp_dir().join(format!("soundsmith-end-to-end-{}", std::process::id())));
    let s = Studio::new(temp.0.clone(), Some(game.clone()));

    let start = call(&s, "start", json!({}));
    assert_eq!(start["problem"], Value::Null);
    let id = start["open"]["id"].clone();
    let info = call(&s, "set_game", json!({ "folder": game }));
    assert!(info["guns"].as_array().unwrap().len() > 60);
    let state = call(&s, "state", json!({}));
    assert_eq!(
        (&state["now"], &state["originals"]),
        (&json!("original"), &json!(true)),
        "put the test game back first"
    );

    // Every slot the game lists can be heard, and so can a gun of every class.
    for take in 0..2 {
        sound(&s, "original", json!({ "target": "class:rifles", "take": take }));
    }
    for slot in ["headshot", "ragdoll", "footsteps", "reload/rifles/mag_in", "others/pistols"] {
        sound(&s, "event", json!({ "spec": null, "slot": slot, "take": 0 }));
    }
    let outline = call(&s, "original_outline", json!({ "target": "WEAPON_PISTOL", "slices": 60 }));
    assert_eq!(outline["bands"].as_array().unwrap().len() % 3, 0);

    let game_sounds = call(&s, "game_sounds", json!({}));
    assert!(game_sounds.as_array().unwrap().len() > 3000);
    let one = &game_sounds[0]["id"];
    sound(&s, "render", json!({ "source": one }));
    assert!(call(&s, "analyse", json!({ "sounds": [one] }))[one.as_str().unwrap()]["seconds"].is_number());

    let kits = call(&s, "kits", json!({}));
    let kit = &kits[0];
    assert!(!kit["changes"].as_array().unwrap().is_empty());
    let spec = json!({ "name": kit["name"], "changes": kit["changes"] });
    call(&s, "save_pack", json!({ "id": id, "spec": spec }));
    let check = call(&s, "check", json!({ "spec": spec }));
    for f in check["files"].as_array().unwrap() {
        assert!(f["used"].as_u64() <= f["limit"].as_u64(), "{f}");
    }
    call(&s, "check", json!({ "spec": spec }));

    let shot = |spec: &Value, take: u32| {
        sound(&s, "shot", json!({ "spec": spec, "gun": "WEAPON_PISTOL", "place": "close", "take": take }))
    };
    let vanilla = shot(&Value::Null, 0);
    assert_ne!(shot(&spec, 0), vanilla);
    shot(&spec, 1);

    call(&s, "install", json!({ "id": id }));
    let state = call(&s, "state", json!({}));
    assert_eq!((&state["now"], &state["pack"]["id"], &state["pack"]["stale"]), (&json!("ours"), &id, &json!(false)));
    assert_ne!(game_files(&game), before);
    assert_eq!(call(&s, "packs", json!({}))[0]["installed"], json!(true));

    // The finished files can be opened like anyone's pack, and made editable.
    let opened = call(&s, "inspect_pack", json!({ "path": temp.0.join("built") }));
    assert_eq!(opened["installable"], json!(true));
    let targets: Vec<_> = opened["groups"].as_array().unwrap().iter().map(|g| g["target"].clone()).collect();
    assert!(targets.contains(&json!("headshot")), "{targets:?}");
    let taken = call(&s, "take_changes", json!({ "token": opened["token"], "targets": ["headshot"] }));
    let sound_id = taken[0]["sounds"][0].as_str().unwrap();
    assert!(sound_id.starts_with("my:headshots/"), "{sound_id}");
    sound(&s, "render", json!({ "source": sound_id }));
    let adopted = call(&s, "adopt_pack", json!({ "token": opened["token"], "targets": null, "name": "Adopted" }));
    call(&s, "check", json!({ "spec": call(&s, "open_pack", json!({ "id": adopted["id"] })) }));

    // Sharing it and getting it back gives the same pack.
    let file = temp.0.join("shared.soundpack");
    call(&s, "export_pack", json!({ "id": id, "path": file }));
    let imported = call(&s, "import_pack", json!({ "path": file }));
    assert_eq!(imported["changes"], json!(spec["changes"].as_array().unwrap().len()));
    call(&s, "export_files", json!({ "id": id, "path": temp.0.join("files.zip") }));

    let less = json!({ "name": spec["name"], "changes": spec["changes"].as_array().unwrap()[1..] });
    call(&s, "save_pack", json!({ "id": id, "spec": less }));
    assert_eq!(call(&s, "state", json!({}))["pack"]["stale"], json!(true));

    call(&s, "restore", json!({}));
    assert_eq!(call(&s, "state", json!({}))["now"], json!("original"));
    assert!(game_files(&game) == before, "the game is not as it was");
}
