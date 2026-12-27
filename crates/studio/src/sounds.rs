//! Showing and playing single sounds.

use crate::recent::lock;
use crate::{files, Studio};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sound_engine::Clip;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use pack_builder::spec::Source;

#[derive(Deserialize)]
pub struct OutlineOf {
    source: Source,
    slices: usize,
    #[serde(default)]
    from: Option<f32>,
    #[serde(default)]
    to: Option<f32>,
}

#[derive(Deserialize)]
pub struct Render {
    source: Source,
}

#[derive(Deserialize)]
pub struct ExportWav {
    source: Source,
    path: PathBuf,
}

#[derive(Deserialize)]
pub struct ExportWavs {
    sources: Vec<Source>,
    name: String,
    folder: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Outline {
    /// Of the part that was asked for.
    pub seconds: f32,
    pub bands: Vec<f64>,
}

impl Outline {
    pub fn new(clip: &Clip, slices: usize, from: Option<f32>, to: Option<f32>) -> Self {
        let at = |seconds: f32| ((seconds.max(0.0) * clip.rate as f32) as usize).min(clip.samples.len());
        let (start, end) = (from.map_or(0, at), to.map_or(clip.samples.len(), at));
        // A long recording is only copied when a part of it is asked for.
        let part = if (start, end) == (0, clip.samples.len()) {
            Cow::Borrowed(clip)
        } else {
            Cow::Owned(Clip { rate: clip.rate, samples: clip.samples.get(start..end).unwrap_or_default().to_vec() })
        };
        // Three digits are enough for a picture, and much less to send.
        let short = |v: f32| (v as f64 * 1000.0).round() / 1000.0;
        let bands = part.bands(slices.clamp(1, 4000)).into_iter().flatten().map(short).collect();
        Outline { seconds: part.samples.len() as f32 / clip.rate as f32, bands }
    }
}

impl Studio {
    /// The untouched sound behind an id.
    pub(crate) fn clip(&self, id: &str) -> Result<Arc<Clip>> {
        if let Some(open) = self.open_recording(id) {
            return Ok(open);
        }
        self.prepare([id])?;
        self.sources.clip(id, Path::new(""))
    }

    /// The sound with its edits and layers.
    pub(crate) fn finished(&self, source: &Source) -> Result<Clip> {
        // The open recording can be huge, so its parts are cut out here
        // instead of loading the whole file again.
        match source {
            Source::File(id) => return Ok((*self.clip(id)?).clone()),
            Source::Edited { file, edit } => {
                if let Some(open) = self.open_recording(file) {
                    return edit.apply(&open);
                }
            }
            Source::Layered { .. } => {}
        }
        self.prepare(source.ids())?;
        self.sources.finished(source, Path::new(""))
    }

    /// Game sounds need the keys, which may still be on their way.
    fn prepare<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> Result<()> {
        if ids.into_iter().any(|id| id.starts_with("game:")) {
            self.unlock_game_sounds()?;
        }
        Ok(())
    }

    pub(crate) fn outline(&self, a: OutlineOf) -> Result<Arc<Outline>> {
        let stamps = self.stamps_of(a.source.ids());
        let key = format!("{} {} {:?} {:?} {stamps}", serde_json::to_string(&a.source)?, a.slices, a.from, a.to);
        if let Some(known) = self.outlines.get(&key) {
            return Ok(known);
        }
        let outline = match &a.source {
            Source::File(id) => Outline::new(&*self.clip(id)?, a.slices, a.from, a.to),
            source => Outline::new(&self.finished(source)?, a.slices, a.from, a.to),
        };
        let outline = Arc::new(outline);
        self.outlines.put(key, outline.clone());
        Ok(outline)
    }

    pub(crate) fn render(&self, a: Render) -> Result<Vec<u8>> {
        Ok(self.finished(&a.source)?.to_sound().to_wav())
    }

    pub(crate) fn export_wav(&self, a: ExportWav) -> Result<()> {
        ensure!(a.path.is_absolute(), "choose where to save the sound");
        let wav = self.finished(&a.source)?.to_sound().to_wav();
        files::write(&a.path, &wav).context("the sound was not saved")
    }

    /// Saves the takes of a set next to each other. Files that are there are not replaced.
    pub(crate) fn export_wavs(&self, a: ExportWavs) -> Result<usize> {
        ensure!(a.folder.is_absolute(), "choose a folder for the sounds");
        let name = files::safe_name(&a.name);
        for source in &a.sources {
            let wav = self.finished(source)?.to_sound().to_wav();
            let free = files::free_name(&name, &|n| a.folder.join(format!("{n}.wav")).exists());
            files::write(&a.folder.join(format!("{free}.wav")), &wav).context("the sounds were not saved")?;
        }
        Ok(a.sources.len())
    }

    /// Changes when one of the files is changed, by this app or another.
    pub(crate) fn stamps_of<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> String {
        let files = ids.into_iter().filter_map(|id| self.path_of(id));
        files.map(|p| files::stamp_of(&p).unwrap_or_default()).collect::<Vec<_>>().join(" ")
    }

    /// For when files may have changed.
    pub(crate) fn forget_sounds(&self) {
        self.sources.forget();
        self.outlines.clear();
        self.stage.clear();
        *lock(&self.game_sounds) = None;
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::{bytes, call, fails, wav, Temp};
    use serde_json::json;

    #[test]
    fn outlines_and_renders() {
        let t = Temp::new();
        t.write("presets/guns/A.wav", &wav(1.0));
        let s = t.studio();
        let whole = call(&s, "outline", json!({ "source": "my:guns/A.wav", "slices": 50 }));
        assert_eq!(whole["bands"].as_array().unwrap().len(), 150);
        assert!((whole["seconds"].as_f64().unwrap() - 1.0).abs() < 0.01);
        let part = call(&s, "outline", json!({ "source": "my:guns/A.wav", "slices": 50, "from": 0.5, "to": 99 }));
        assert_eq!(part["bands"].as_array().unwrap().len(), 150);
        assert!((part["seconds"].as_f64().unwrap() - 0.5).abs() < 0.01);
        let cut = json!({ "file": "my:guns/A.wav", "edit": { "end": 0.25 } });
        assert!(
            (call(&s, "outline", json!({ "source": cut, "slices": 9 }))["seconds"].as_f64().unwrap() - 0.25).abs()
                < 0.01
        );

        let sound = bytes(&s, "render", json!({ "source": cut }));
        assert_eq!(&sound[..4], b"RIFF");
        assert!(sound.len() < wav(1.0).len() / 3);
        let out = t.other_folder("out").join("saved.wav");
        call(&s, "export_wav", json!({ "source": cut, "path": out }));
        assert_eq!(std::fs::read(&out).unwrap(), sound);
        // A set goes next to it, and leaves it alone.
        let folder = out.parent().unwrap();
        let set = json!({ "sources": ["my:guns/A.wav", "my:guns/A.wav"], "name": "saved", "folder": folder });
        assert_eq!(call(&s, "export_wavs", set), 2);
        assert_eq!(std::fs::read(&out).unwrap(), sound);
        assert!(folder.join("saved 2.wav").exists() && folder.join("saved 3.wav").exists());
        assert!(fails(&s, "render", json!({ "source": "my:guns/None.wav" })).contains("None.wav"));
        assert!(fails(&s, "render", json!({ "source": 5 })).len() > 5);
    }
}
