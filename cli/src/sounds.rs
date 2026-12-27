//! Built-in sounds, new ones, and saving any of them as a file.

use crate::game::{library, Game};
use crate::packs::write;
use anyhow::{bail, Context, Result};
use pack_builder::spec::Source;
use sound_engine::Kind;
use sound_forge::Recipe;
use std::path::Path;

pub fn kind(text: &str) -> Result<Kind, String> {
    let all = Kind::ALL.map(Kind::key);
    Kind::ALL.into_iter().find(|k| k.key() == text).ok_or_else(|| format!("choose one of {}", all.join(", ")))
}

/// Reads `body=0.5`.
pub fn setting(text: &str) -> Result<(String, f32), String> {
    let parts =
        text.split_once('=').and_then(|(key, value)| Some((key.trim().to_string(), value.trim().parse().ok()?)));
    parts
        .filter(|(_, v): &(String, f32)| (0.0..=1.0).contains(v))
        .ok_or_else(|| "write it like body=0.5, from 0 to 1".into())
}

pub fn list(kind: Option<Kind>) -> Result<()> {
    let wanted = |k: Kind| kind.is_none_or(|w| w == k);
    for (pack, s) in popular_sounds::packs().iter().flat_map(|p| p.sounds.iter().map(move |s| (p, s))) {
        if wanted(s.kind) {
            println!("{:36} {}{}", s.id(), pack.name, takes(s.takes.len()));
        }
    }
    for b in sound_forge::builtins().iter().filter(|b| wanted(b.kind)) {
        let id = format!("builtin:{}/{}", b.kind.key(), b.name);
        println!("{id:36} {}{}", b.about, takes(b.takes.len()));
    }
    Ok(())
}

fn takes(n: usize) -> String {
    if n > 1 {
        format!(" ({n} sounds, /1 to /{n})")
    } else {
        String::new()
    }
}

pub fn render(game: &dyn Fn() -> Result<Game>, data: &Path, sound: &str, out: &Path) -> Result<()> {
    let source: Source = match sound.trim_start().starts_with('{') {
        true => serde_json::from_str(sound).context("that is not a sound this program understands")?,
        false => Source::File(sound.into()),
    };
    // Only sounds out of the game need the game.
    let sources = if source.ids().any(|id| id.starts_with("game:")) {
        let game = game()?;
        game.sources(&game.keys()?)
    } else {
        library(data)
    };
    let clip = sources.finished(&source, Path::new(""))?;
    save(&clip, out)
}

pub fn forge(model: String, seed: u32, settings: Vec<(String, f32)>, out: &Path) -> Result<()> {
    let models = sound_forge::models();
    let Some(known) = models.iter().find(|m| m.key == model) else {
        let all: Vec<_> = models.iter().map(|m| m.key).collect();
        bail!("there is no model called {model}. There are: {}", all.join(", "));
    };
    if let Some((key, _)) = settings.iter().find(|(k, _)| !known.params.iter().any(|p| p.key == k)) {
        let all: Vec<_> = known.params.iter().map(|p| p.key).collect();
        bail!("{model} has no slider called {key}. It has: {}", all.join(", "));
    }
    let clip = sound_forge::render(&Recipe { model, seed, values: settings.into_iter().collect() })?;
    save(&clip, out)
}

fn save(clip: &sound_engine::Clip, out: &Path) -> Result<()> {
    write(out, &clip.to_sound().to_wav())?;
    println!("Wrote {}, {:.2} seconds", out.display(), clip.samples.len() as f32 / clip.rate as f32);
    Ok(())
}
