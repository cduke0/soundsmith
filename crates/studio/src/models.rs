//! What the 3D scene of the Range shows. It all comes out of the player's own
//! game at the moment it is asked for. Only a list of where things are is kept.

use crate::build::{Progress, Step};
use crate::error::{coded, Code};
use crate::files;
use crate::recent::lock;
use crate::Studio;
use anyhow::{Error, Result};
use gta_models::{GunLook, Index, Library, NotInGame, Packed, Wish};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Goes up whenever the list of models changes shape or meaning.
const FORMAT: u32 = 3;

/// The models of the game that is open.
#[derive(Default)]
pub struct Models {
    /// With the folder and version of the game that it is for.
    open: Mutex<Option<(PathBuf, String, Arc<Library>)>>,
    /// Held while a game is looked through, so it is not done twice.
    opening: Mutex<()>,
    /// How far that is.
    progress: Progress,
}

#[derive(Deserialize)]
pub struct OfGun {
    gun: String,
}

#[derive(Deserialize)]
pub struct One {
    name: String,
    #[serde(flatten)]
    wish: Wish,
}

#[derive(Deserialize)]
pub struct Many {
    names: Vec<String>,
    #[serde(flatten)]
    wish: Wish,
}

#[derive(Deserialize)]
pub struct Animations {
    dictionary: String,
    names: Option<Vec<String>>,
}

#[derive(Serialize)]
struct Clips {
    clips: Vec<Clip>,
}

#[derive(Serialize)]
struct Clip {
    name: String,
    seconds: f32,
    /// Values of each track. The first is at 0 and the last at `seconds`.
    frames: usize,
    tracks: Vec<Track>,
    tags: Vec<Tag>,
}

/// `at` is the place in the block of `frames` times `width` numbers (f32).
#[derive(Serialize)]
struct Track {
    bone: u16,
    kind: u8,
    width: usize,
    at: usize,
}

#[derive(Serialize)]
struct Tag {
    name: u32,
    start: f32,
    end: f32,
    values: Vec<(u32, u32)>,
}

impl Studio {
    fn models(&self) -> Result<Arc<Library>> {
        let game = self.game()?;
        let ready = || {
            let open = lock(&self.models.open);
            let ours = open.as_ref().filter(|(folder, version, _)| *folder == game.folder && *version == game.version);
            ours.map(|(.., library)| library.clone())
        };
        if let Some(library) = ready() {
            return Ok(library);
        }
        let _opening = lock(&self.models.opening);
        if let Some(library) = ready() {
            return Ok(library);
        }
        let file = self.places.cache(&format!("models-{FORMAT}-{}.json", game.version));
        let index = match files::read_json::<Index>(&file) {
            Ok(Some(index)) if index.fits(&game.folder) => index,
            _ => {
                let text = "Looking through your game";
                let working = self.models.progress.start(text);
                let index = Library::scan(&game.folder, &*game.keys()?, &|done| working.say(text, done))?;
                // Older ones are for a game that is not there any more.
                let old = files::list(&self.places.cache(""));
                for old in old.iter().filter(|p| files::file_name(p).starts_with("models-")) {
                    let _ = std::fs::remove_file(old);
                }
                files::write_cache(&file, &index);
                index
            }
        };
        let library = Arc::new(Library::new(game.folder.clone(), index));
        *lock(&self.models.open) = Some((game.folder.clone(), game.version.clone(), library.clone()));
        Ok(library)
    }

    /// Answers at once, also while a game is looked through for the first time.
    pub(crate) fn models_progress(&self) -> Step {
        self.models.progress.now()
    }

    pub(crate) fn gun_look(&self, a: OfGun) -> Result<GunLook> {
        let look = self.models()?.gun(&a.gun).cloned();
        look.ok_or_else(|| coded(Code::NotInGame, format!("your game has no model for {}", a.gun)))
    }

    pub(crate) fn model(&self, a: One) -> Result<Vec<u8>> {
        self.models()?.model(&a.name, &a.wish).map_err(with_code)
    }

    pub(crate) fn scene(&self, a: Many) -> Result<Vec<u8>> {
        self.models()?.scene(&a.names, &a.wish).map_err(with_code)
    }

    pub(crate) fn clips(&self, a: Animations) -> Result<Vec<u8>> {
        let clips = self.models()?.clips(&a.dictionary, a.names.as_deref()).map_err(with_code)?;
        let mut packed = Packed::default();
        let mut track =
            |t: gta_models::Track| Track { bone: t.bone, kind: t.kind, width: t.width, at: packed.floats(t.values) };
        let clips = clips.into_iter().map(|c| Clip {
            name: c.name,
            seconds: c.seconds,
            frames: c.frames,
            tracks: c.tracks.into_iter().map(&mut track).collect(),
            tags: c
                .tags
                .into_iter()
                .map(|t| Tag { name: t.name, start: t.start, end: t.end, values: t.values })
                .collect(),
        });
        let clips = Clips { clips: clips.collect() };
        Ok(packed.finish(&clips)?)
    }
}

/// The screens show something of their own for what a game does not have.
fn with_code(e: Error) -> Error {
    match e.downcast_ref::<NotInGame>() {
        Some(missing) => coded(Code::NotInGame, missing.to_string()),
        None => e,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{bytes, call, fails, Temp};
    use crate::Problem;
    use gun_map::Editable;
    use serde_json::{json, Value};
    use std::time::Instant;

    const BUNKER: [&str; 11] = [
        "gr_bunker_shell",
        "gr_shooter_blends",
        "gr_lane_markings",
        "gr_grdlc_int_02_192",
        "gr_grdlc_int_02_203",
        "gr_shooter_bits",
        "gr_gun_rocks",
        "gr_rock_angleshoot",
        "gr_elecbox_cradleshooter",
        "gr_lamps_floor025",
        "gr_lamps_ns034",
    ];

    fn text(answer: &[u8]) -> Value {
        assert_eq!(&answer[..4], b"SPM1");
        let length = u32::from_le_bytes(answer[4..8].try_into().unwrap()) as usize;
        serde_json::from_slice(&answer[8..8 + length]).unwrap()
    }

    #[test]
    fn needs_a_game() {
        let s = Temp::new().studio();
        for (command, args) in [
            ("gun_look", json!({ "gun": "WEAPON_PISTOL" })),
            ("model", json!({ "name": "w_pi_pistol" })),
            ("scene", json!({ "names": ["w_pi_pistol"] })),
            ("clips", json!({ "dictionary": "dead" })),
        ] {
            assert!(fails(&s, command, args).contains("folder"), "{command}");
        }
    }

    #[test]
    fn shows_a_real_game() {
        let Some(game) = std::env::var_os("SOUNDSMITH_TEST_GAME").map(PathBuf::from) else {
            return println!("skipped: SOUNDSMITH_TEST_GAME is not set");
        };
        let t = Temp::new();
        let s = Studio::new(t.root.clone(), Some(game));
        call(&s, "start", json!({}));
        let quiet = json!({ "text": null, "done": 0.0 });
        assert_eq!(call(&s, "models_progress", json!({})), quiet);
        let timed = |what: &str, command: &str, args: Value| {
            let start = Instant::now();
            let answer = bytes(&s, command, args);
            println!("{what}: {} KB in {:?}", answer.len() / 1024, start.elapsed());
            text(&answer)
        };

        let start = Instant::now();
        let (look, seen) = std::thread::scope(|scope| {
            let look = scope.spawn(|| call(&s, "gun_look", json!({ "gun": "WEAPON_CARBINERIFLE" })));
            let mut seen = Vec::new();
            while !look.is_finished() {
                seen.push((start.elapsed(), call(&s, "models_progress", json!({}))["done"].as_f64().unwrap()));
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            (look.join().unwrap(), seen)
        });
        println!("progress: {seen:.2?}");
        assert!(seen.iter().any(|(_, done)| *done > 0.0 && *done < 1.0));
        assert_eq!(call(&s, "models_progress", json!({})), quiet);
        println!("first look at the game: {:?}\n{look:#}", start.elapsed());
        assert_eq!(look["model"], "w_ar_carbinerifle_hi");
        assert_eq!(look["parts"][0]["bone"], "WAPClip");
        assert_eq!(look["suppressor"]["bone"], "WAPSupp");
        assert!(look["hands"][0].as_str().unwrap().ends_with("carbine_rifle@str"));

        let names = json!([look["model"], look["parts"][0]["model"], look["suppressor"]["model"]]);
        let gun = timed("carbine with parts", "scene", json!({ "names": names }));
        assert_eq!((gun["models"].as_array().unwrap().len(), &gun["failed"]), (3, &json!([])));
        let one = timed("carbine", "model", json!({ "name": "w_ar_carbinerifle_hi" }));
        assert!(one["bones"].as_array().unwrap().iter().any(|b| b["name"] == look["muzzle"]));

        for name in ["s_m_y_swat_01", "u_m_y_zombie_01"] {
            let ped = timed(name, "model", json!({ "name": name }));
            assert!(ped["bones"].as_array().unwrap().len() > 50 && ped["meshes"][0]["skinned"] == true, "{name}");
        }
        let bunker = timed("bunker", "scene", json!({ "names": BUNKER }));
        assert_eq!((bunker["models"].as_array().unwrap().len(), &bunker["failed"]), (BUNKER.len(), &json!([])));
        let some = timed("one that is missing", "scene", json!({ "names": ["gr_gun_rocks", "nope"], "largest": 512 }));
        assert_eq!((some["models"].as_array().unwrap().len(), &some["failed"][0]["name"]), (1, &json!("nope")));

        for dictionary in look["hands"].as_array().unwrap() {
            let clips = timed(dictionary.as_str().unwrap(), "clips", json!({ "dictionary": dictionary }));
            let names: Vec<_> = clips["clips"].as_array().unwrap().iter().map(|c| c["name"].to_string()).collect();
            println!("  {}", names.join(" "));
        }

        for (command, args) in [("model", json!({ "name": "nope" })), ("gun_look", json!({ "gun": "WEAPON_NOPE" }))] {
            let e = s.call(command, args).err().unwrap();
            assert_eq!(Problem::from(&e).code, Some(Code::NotInGame));
        }

        let map = s.game().unwrap().map.clone();
        let real = map.guns.iter().filter(|g| matches!(g.editable(), Editable::Yes | Editable::SharedOnly));
        let without: Vec<_> = real.filter(|g| s.models().unwrap().gun(&g.id).is_none()).map(|g| &g.id).collect();
        assert!(without.is_empty(), "no model for {without:?}");
    }
}
