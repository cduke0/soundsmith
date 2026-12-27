//! What the tests with a real game share.
#![allow(dead_code)]

use gta_archive::Keys;
use gun_map::GunMap;
use pack_builder::backup::ensure_backup;
use pack_builder::source::GameSounds;
use pack_builder::{vanilla, PackSpec, Sources};
use sound_engine::Clip;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

pub struct Game {
    pub folder: PathBuf,
    pub keys: Arc<Keys>,
    pub map: Arc<GunMap>,
    /// Clean copies of the originals, shared by the tests that only read them.
    pub backup: PathBuf,
}

/// The game to test with, or nothing.
pub fn game() -> Option<&'static Game> {
    static GAME: OnceLock<Option<Game>> = OnceLock::new();
    GAME.get_or_init(|| {
        let folder = PathBuf::from(std::env::var_os("SOUNDSMITH_TEST_GAME")?);
        let keys = Keys::from_exe(&folder.join("GTA5.exe")).unwrap();
        let map = gun_map::scan(&folder, &keys).unwrap();
        let backup = ensure_backup(&folder, &Path::new(env!("CARGO_TARGET_TMPDIR")).join("backup")).unwrap();
        if let Some(pain) = pain() {
            if !backup.join("PAIN.rpf").exists() {
                std::fs::copy(pain, backup.join("PAIN.rpf")).unwrap();
            }
        }
        Some(Game { folder, keys: Arc::new(keys), map: Arc::new(map), backup })
    })
    .as_ref()
}

pub fn pain() -> Option<PathBuf> {
    std::env::var_os("SOUNDSMITH_TEST_PAIN").map(PathBuf::from)
}

impl Game {
    pub fn sources(&self) -> Sources {
        let sources = Sources::new(Path::new("no library"));
        sources.set_game(GameSounds { originals: self.backup.clone(), keys: self.keys.clone() });
        sources
    }

    /// A small game of its own, for tests that install into it.
    pub fn copy(&self, name: &str) -> Folder {
        let folder = Folder::new(name);
        let sfx = vanilla::sfx_folder(&folder.0);
        std::fs::create_dir_all(&sfx).unwrap();
        std::fs::copy(self.folder.join("GTA5.exe"), folder.0.join("GTA5.exe")).unwrap();
        for file in pack_builder::MANAGED {
            if self.backup.join(file).exists() {
                std::fs::copy(self.backup.join(file), sfx.join(file)).unwrap();
            }
        }
        folder
    }
}

/// A folder that is gone after the test.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        // Tests run side by side, and some use the same name.
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}-{number}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A pack with these changes, as in a pack file.
pub fn spec(changes: &str) -> PackSpec {
    PackSpec::parse(&format!(r#"{{"name": "Test", "changes": {changes}}}"#), Path::new("")).unwrap()
}

/// Noise that dies away, different for every length.
pub fn noise(seconds: f32) -> Clip {
    let mut seed = seconds.to_bits();
    let n = (seconds * 44_100.0) as usize;
    let samples = (0..n).map(|i| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((seed >> 8) as f32 / (1 << 23) as f32 - 1.0) * 0.7 * (1.0 - 0.9 * i as f32 / n as f32)
    });
    Clip { rate: 44_100, samples: samples.collect() }
}

pub fn tone(seconds: f32) -> Clip {
    let samples = (0..(seconds * 32_000.0) as usize).map(|i| (i as f32 * 0.1).sin() * 0.5);
    Clip { rate: 32_000, samples: samples.collect() }
}
