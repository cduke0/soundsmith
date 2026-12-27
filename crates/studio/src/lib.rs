//! Everything the screens can ask for, without any window. The desktop app and
//! the development bridge both call [`Studio::call`].

mod build;
mod clips;
mod error;
mod files;
mod forge;
mod game;
mod game_sounds;
mod library;
mod models;
mod opened;
mod packs;
mod places;
mod play;
mod recent;
mod settings;
mod shell;
mod sounds;
#[cfg(test)]
mod testing;
mod traits;

use anyhow::{anyhow, bail, Context, Result};
use gta_archive::Keys;
use pack_builder::Sources;
use recent::Recent;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub use error::{Code, Problem};
pub use places::default_folder;

pub enum Reply {
    Json(Value),
    /// Audio as the bytes of a WAV file, or a model for the 3D scene.
    Bytes(Vec<u8>),
}

/// Many threads share one. Each part has its own lock, so a long command does
/// not hold up the others.
pub struct Studio {
    places: places::Places,
    /// A game folder given at the start, instead of the one in the settings.
    given_game: Option<PathBuf>,
    /// Changes with every version, see [`files::program_stamp`].
    program: String,
    settings: Mutex<files::Kept<settings::Settings>>,
    favourites: Mutex<files::Kept<BTreeSet<String>>>,

    game: Mutex<Option<Arc<game::Game>>>,
    /// Held while a game folder is read, so it is not read twice.
    opening: Mutex<()>,
    keeper: Arc<game::Keeper>,
    game_sounds: Mutex<Option<Arc<Vec<library::Item>>>>,

    sources: Sources,
    /// Where `sources` reads game sounds from, once the keys are there.
    unlocked: Mutex<Option<(PathBuf, Arc<Keys>)>>,
    traits: traits::Cache,
    outlines: Recent<String, Arc<sounds::Outline>>,
    stage: play::Stage,
    models: models::Models,
    shelf: Arc<opened::Shelf>,
    recording: Mutex<Option<clips::OpenClip>>,
    fetching: clips::Fetching,

    /// Held while a long recording is looked at.
    long_file: Mutex<()>,
    /// Held while pack files change.
    packs: Mutex<()>,
    /// Held while game files are written.
    writing: Mutex<()>,
    progress: build::Progress,
}

impl Studio {
    /// `game` is used instead of the folder in the settings.
    pub fn new(data: PathBuf, game: Option<PathBuf>) -> Self {
        let places = places::Places::new(data);
        let sources = Sources::new(&places.mine());
        let shelf = opened::shelf();
        let opened = shelf.clone();
        sources.serve("pack:", Box::new(move |id| opened::load(&opened, id)));
        Studio {
            given_game: game,
            program: files::program_stamp(),
            settings: Mutex::new(files::Kept::new(places.settings())),
            favourites: Mutex::new(files::Kept::new(places.favourites())),
            game: Mutex::new(None),
            opening: Mutex::new(()),
            keeper: Arc::new(game::Keeper::new(places.backup())),
            game_sounds: Mutex::new(None),
            sources,
            unlocked: Mutex::new(None),
            traits: traits::Cache::new(places.cache("traits.json")),
            outlines: Recent::new(400),
            stage: play::Stage::new(),
            models: models::Models::default(),
            shelf,
            recording: Mutex::new(None),
            fetching: clips::Fetching::default(),
            long_file: Mutex::new(()),
            packs: Mutex::new(()),
            writing: Mutex::new(()),
            progress: build::Progress::default(),
            places,
        }
    }

    pub fn from_env() -> Self {
        Studio::new(default_folder(), None)
    }

    pub fn data_folder(&self) -> &Path {
        &self.places.root
    }

    /// A file the window keeps locked while it is open.
    pub fn in_use(&self) -> PathBuf {
        self.places.in_use()
    }

    /// Runs one command from `app/ui/src/lib/api.ts`.
    pub fn call(&self, command: &str, args: Value) -> Result<Reply> {
        // A strange file can trip up a decoder. That must not end the app.
        catch_unwind(AssertUnwindSafe(|| self.run(command, args)))
            .unwrap_or_else(|_| Err(anyhow!("something went wrong inside the app while it did this ({command})")))
    }

    fn run(&self, command: &str, args: Value) -> Result<Reply> {
        let args = Args { command, args };
        match command {
            "start" => json(self.start()?),
            "find_games" => json(self.find_games()),
            "set_game" => json(self.set_game(args.read()?)?),
            "state" => json(self.state()?),
            "use_originals" => json(self.use_originals(args.read()?)?),
            "save_settings" => json(self.save_settings(args.read()?)?),

            "library" => json(self.library()),
            "game_sounds" => json(self.game_sounds()?),
            "analyse" => json(self.analyse(args.read()?)?),
            "add_sounds" => json(self.add_sounds(args.read()?)?),
            "save_sound" => json(self.save_sound(args.read()?)?),
            "rename_item" => json(self.rename_item(args.read()?)?),
            "delete_item" => json(self.delete_item(args.read()?)?),
            "set_favourite" => json(self.set_favourite(args.read()?)?),
            "add_folder" => json(self.add_folder(args.read()?)?),
            "remove_folder" => json(self.remove_folder(args.read()?)?),

            "outline" => json(&*self.outline(args.read()?)?),
            "render" => Ok(Reply::Bytes(self.render(args.read()?)?)),
            "export_wav" => json(self.export_wav(args.read()?)?),
            "export_wavs" => json(self.export_wavs(args.read()?)?),
            "original" => Ok(Reply::Bytes(self.original(args.read()?)?)),
            "original_outline" => json(self.original_outline(args.read()?)?),
            "shot" => Ok(Reply::Bytes(self.shot(args.read()?)?)),
            "event" => Ok(Reply::Bytes(self.event(args.read()?)?)),

            "models_progress" => json(self.models_progress()),
            "gun_look" => json(self.gun_look(args.read()?)?),
            "model" => Ok(Reply::Bytes(self.model(args.read()?)?)),
            "scene" => Ok(Reply::Bytes(self.scene(args.read()?)?)),
            "clips" => Ok(Reply::Bytes(self.clips(args.read()?)?)),

            "packs" => json(self.packs()?),
            "read_pack" => json(self.read_pack(&args.read::<packs::ById>()?.id)?),
            "open_pack" => json(self.open_pack(args.read()?)?),
            "save_pack" => json(self.save_pack(args.read()?)?),
            "create_pack" => json(self.create_pack(args.read()?)?),
            "duplicate_pack" => json(self.duplicate_pack(args.read()?)?),
            "delete_pack" => json(self.delete_pack(args.read()?)?),
            "import_pack" => json(self.import_pack(args.read()?)?),
            "export_pack" => json(self.export_pack(args.read()?)?),
            "export_files" => json(self.export_files(args.read()?)?),

            "check" => json(self.check(args.read()?)?),
            "install" => json(self.install(args.read()?)?),
            "restore" => json(self.restore()?),
            "progress" => json(self.progress.now()),

            "inspect_pack" => json(self.inspect_pack(args.read()?)?),
            "adopt_pack" => json(self.adopt_pack(args.read()?)?),
            "take_changes" => json(self.take_changes(args.read()?)?),
            "save_opened" => json(self.save_opened(args.read()?)?),
            "install_opened" => json(self.install_opened(args.read()?)?),

            "open_clip" => json(self.open_clip(args.read()?)?),
            "can_fetch" => json(self.can_fetch()),
            "fetch_clip" => json(self.fetch_clip(args.read()?)?),
            "stop_fetch" => {
                self.stop_fetch();
                json(Value::Null)
            }

            "forge_models" => json(sound_forge::models()),
            "forge_random" => json(self.forge_random(args.read()?)?),
            "kits" => json(self.kits()),

            "reveal" => json(self.reveal(args.read()?)?),
            // The window does this itself, because it has to close.
            "restart_as_admin" => bail!("only the app itself can start again as administrator"),
            // The same goes for these. They are in `app/src-tauri/src/update.rs`.
            "update" | "check_update" | "install_update" | "open_download" => bail!("only the app itself can update"),
            _ => bail!("there is no command called {command}"),
        }
    }

    fn start(&self) -> Result<Value> {
        let game = self.first_game();
        let open = self.first_pack()?;
        Ok(json!({
            "version": env!("CARGO_PKG_VERSION"),
            "data_folder": self.places.root,
            "problem": game.as_ref().err().map(|e| Problem::from(e).message),
            "game": game.ok(),
            "packs": self.packs()?,
            "open": open,
            "settings": self.settings(),
        }))
    }
}

struct Args<'a> {
    command: &'a str,
    args: Value,
}

impl Args<'_> {
    /// Extra arguments are ignored. A missing one is a mistake in the screens.
    fn read<T: DeserializeOwned>(self) -> Result<T> {
        let args = if self.args.is_null() { json!({}) } else { self.args };
        serde_json::from_value(args).with_context(|| format!("the app asked for \"{}\" in the wrong way", self.command))
    }
}

fn json(value: impl Serialize) -> Result<Reply> {
    Ok(Reply::Json(serde_json::to_value(value)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{call, fails, Temp};

    #[test]
    fn is_shared_between_threads() {
        fn shared<T: Send + Sync>() {}
        shared::<Studio>();
    }

    #[test]
    fn mistakes_get_a_clear_error() {
        let s = Temp::new().studio();
        assert!(fails(&s, "nope", json!({})).contains("nope"));
        assert!(fails(&s, "open_pack", Value::Null).contains("`id`"));
        assert!(fails(&s, "restart_as_admin", json!({})).contains("administrator"));
        assert_eq!(call(&s, "progress", json!({ "extra": 1 })), json!({ "text": null, "done": 0.0 }));
    }

    #[test]
    fn starts_without_a_game() {
        let t = Temp::new();
        let s = Studio::new(t.root.clone(), Some(t.path("no-game")));
        let start = call(&s, "start", json!({}));
        assert!(start["problem"].as_str().unwrap().contains("GTA5.exe"));
        assert_eq!((&start["game"], start["packs"].as_array().unwrap().len()), (&Value::Null, 1));
        assert_eq!(start["open"]["id"], start["packs"][0]["id"]);
        let e = s.call("state", json!({})).err().unwrap();
        assert_eq!(Problem::from(&e).code, Some(Code::NoGame));
    }
}
