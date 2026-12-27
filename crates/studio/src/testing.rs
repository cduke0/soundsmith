//! Helpers for tests. Every test has a data folder of its own.

use crate::{files, Problem, Reply, Studio};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct Temp {
    all: PathBuf,
    /// The data folder.
    pub root: PathBuf,
}

impl Temp {
    pub fn new() -> Self {
        let all = std::env::temp_dir().join(format!("soundsmith-studio-{}", files::token(10)));
        let root = all.join("data");
        std::fs::create_dir_all(&root).unwrap();
        Temp { all, root }
    }

    pub fn path(&self, inside: &str) -> PathBuf {
        self.root.join(Path::new(inside).components().collect::<PathBuf>())
    }

    pub fn write(&self, inside: &str, data: &[u8]) {
        let path = self.path(inside);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, data).unwrap();
    }

    /// A folder that is not part of the app's data.
    pub fn other_folder(&self, name: &str) -> PathBuf {
        let folder = self.all.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// Starts the app again on the same data.
    pub fn studio(&self) -> Studio {
        Studio::new(self.root.clone(), None)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.all);
    }
}

pub fn call(s: &Studio, command: &str, args: Value) -> Value {
    match s.call(command, args) {
        Ok(Reply::Json(v)) => v,
        Ok(Reply::Bytes(_)) => panic!("{command} gave a sound"),
        Err(e) => panic!("{command}: {e:#}"),
    }
}

pub fn bytes(s: &Studio, command: &str, args: Value) -> Vec<u8> {
    match s.call(command, args) {
        Ok(Reply::Bytes(b)) => b,
        Ok(Reply::Json(_)) => panic!("{command} gave no sound"),
        Err(e) => panic!("{command}: {e:#}"),
    }
}

/// The message of a command that has to fail.
pub fn fails(s: &Studio, command: &str, args: Value) -> String {
    match s.call(command, args) {
        Ok(_) => panic!("{command} should have failed"),
        Err(e) => Problem::from(&e).message,
    }
}

/// A fading tone as a WAV file.
pub fn wav(seconds: f32) -> Vec<u8> {
    let count = (seconds * 48_000.0) as usize;
    let sample = |i: usize| ((i as f32 * 0.06).sin() * 20_000.0 * (1.0 - i as f32 / count as f32)) as i16;
    gta_audio::Sound { rate: 48_000, samples: (0..count).map(sample).collect() }.to_wav()
}
