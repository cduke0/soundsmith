//! Loads sound files and applies the user's edits.

mod analysis;
mod clean;
mod decode;
mod dsp;
mod edit;
mod fft;
mod filter;
mod moments;
mod resample;
mod room;
mod shape;
mod spectrum;
mod split;
mod stereo;
#[cfg(test)]
mod test_sounds;

use anyhow::{ensure, Result};
use gta_audio::Sound;
use serde::{Deserialize, Serialize};

pub use analysis::{Band, Tag, Traits};
pub use decode::{length, load, load_bytes, load_short};
pub use edit::Edit;
pub use moments::{Moment, MomentKind};
pub use stereo::Stereo;

/// The game's own sounds go up to this rate.
const MAX_RATE: u32 = 48_000;
/// Loudest allowed sample, just under full scale.
const CEILING: f32 = 0.98;

/// What a sound is for. Also the name of its folder in the library.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Guns,
    Headshots,
    /// Bodies, melee and bullet impacts.
    Hits,
    Ragdoll,
    Footsteps,
    Reloads,
    Other,
}

impl Kind {
    pub const ALL: [Kind; 7] =
        [Kind::Guns, Kind::Headshots, Kind::Hits, Kind::Ragdoll, Kind::Footsteps, Kind::Reloads, Kind::Other];

    pub fn key(self) -> &'static str {
        match self {
            Kind::Guns => "guns",
            Kind::Headshots => "headshots",
            Kind::Hits => "hits",
            Kind::Ragdoll => "ragdoll",
            Kind::Footsteps => "footsteps",
            Kind::Reloads => "reloads",
            Kind::Other => "other",
        }
    }
}

/// Mono audio, normally between -1 and 1.
#[derive(Clone, Debug)]
pub struct Clip {
    pub rate: u32,
    pub samples: Vec<f32>,
}

/// Plays several sounds at once. Each has a start time in seconds. The result
/// has the highest rate among them, up to 48 kHz, and is limited.
pub fn mix(parts: &[(Clip, f32)]) -> Result<Clip> {
    ensure!(!parts.is_empty(), "there is nothing to mix");
    ensure!(
        parts.iter().all(|p| p.1.is_finite() && (0.0..=10.0).contains(&p.1)),
        "a layer starts at an impossible time"
    );
    let rate = parts.iter().map(|p| p.0.rate).max().unwrap_or(MAX_RATE).min(MAX_RATE);
    let mut out = Clip { rate, samples: vec![] };
    for (clip, at) in parts {
        let samples = clip.at_rate(rate);
        let from = (at * rate as f32).round() as usize;
        out.samples.resize(out.samples.len().max(from + samples.len()), 0.0);
        for (o, s) in out.samples[from..].iter_mut().zip(samples.iter()) {
            *o += s;
        }
    }
    dsp::limit(&mut out.samples, rate, CEILING);
    Ok(out)
}

impl Clip {
    /// The samples at another rate. Free when the rate already matches.
    pub fn at_rate(&self, rate: u32) -> std::borrow::Cow<'_, [f32]> {
        if rate == self.rate {
            return self.samples.as_slice().into();
        }
        resample::resample(&self.samples, rate as f64 / self.rate as f64).into()
    }

    /// Level of the loudest 50 ms, in dB below full scale.
    pub fn loudness_db(&self) -> f32 {
        dsp::loudness_db(&self.samples, self.rate)
    }

    pub fn from_sound(sound: &Sound) -> Self {
        Clip { rate: sound.rate, samples: sound.samples.iter().map(|s| *s as f32 / 32768.0).collect() }
    }

    /// Makes a sound smaller: at most this rate and length, with a short fade
    /// if it is cut. Near-silence at the end is always dropped.
    pub fn shrink(&self, max_rate: u32, max_seconds: f32) -> Clip {
        const QUIET: f32 = 0.001;
        let heard = self.samples.iter().rposition(|s| s.abs() > QUIET).map_or(1, |i| i + 1);
        let limit = ((max_seconds * self.rate as f32) as usize).max(1);
        let mut out =
            Clip { rate: self.rate, samples: self.samples[..heard.min(limit).min(self.samples.len())].to_vec() };
        if limit < heard {
            let fade = (out.samples.len() / 4).min(self.rate as usize / 10);
            dsp::fade(&mut out.samples, 0, fade);
        }
        if out.rate > max_rate {
            out.samples = resample::resample(&out.samples, max_rate as f64 / out.rate as f64);
            out.rate = max_rate;
            dsp::limit(&mut out.samples, max_rate, CEILING);
        }
        out
    }

    /// Converts to what the game stores.
    pub fn to_sound(&self) -> Sound {
        let (rate, samples) = if self.rate > MAX_RATE {
            let mut s = resample::resample(&self.samples, MAX_RATE as f64 / self.rate as f64);
            dsp::limit(&mut s, MAX_RATE, CEILING);
            (MAX_RATE, s)
        } else {
            let mut s = self.samples.clone();
            // MP3 and float files can go over full scale, and cutting off the
            // tops would distort. Anything else is stored exactly as it is.
            if dsp::peak(&s) > 1.0 {
                dsp::limit(&mut s, self.rate, CEILING);
            }
            (self.rate, s)
        };
        let samples = samples.iter().map(|v| (v * 32768.0).round().clamp(-32768.0, 32767.0) as i16).collect();
        Sound { rate, samples }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_sounds::tone;

    /// Frequency from upward zero crossings.
    pub fn pitch_of(c: &Clip) -> f32 {
        let ups = c.samples.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        ups as f32 * c.rate as f32 / c.samples.len() as f32
    }

    #[test]
    fn high_rates_come_down_to_48k_without_false_tones() {
        let s = tone(96000, 1000.0, 0.5, 0.5).to_sound();
        assert_eq!((s.rate, s.samples.len()), (48000, 24000));
        // 30 kHz does not fit in 48 kHz audio; it must vanish, not fold down.
        let high = tone(96000, 30000.0, 0.5, 0.5).to_sound();
        let mid = &high.samples[1000..23000];
        assert!(mid.iter().all(|v| v.abs() < 60), "{:?}", mid.iter().max());
    }

    #[test]
    fn sounds_over_full_scale_are_turned_down_instead_of_cut_off() {
        for rate in [22_050, 44_100, 48_000, 96_000] {
            let loud = tone(rate, 200.0, 0.5, 1.6).to_sound();
            let top = loud.samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
            assert!((31_000..=32_113).contains(&top), "{rate}: {top}");
            // A sound with its tops cut off stays on them for a while.
            let flat = loud.samples.windows(3).filter(|w| w[0] == w[1] && w[1] == w[2]).count();
            assert_eq!(flat, 0, "{rate}");
        }
        // One that just reaches full scale is stored as it is.
        let full = Clip { rate: 44_100, samples: vec![1.0, -1.0, 0.99, 0.5] };
        assert_eq!(full.to_sound().samples, [32767, -32768, 32440, 16384]);
    }

    #[test]
    fn shrink_drops_silence_then_rate_then_length() {
        let mut c = tone(48000, 500.0, 1.0, 0.5);
        c.samples.extend(vec![0.0; 48000]);
        let s = c.shrink(48000, 10.0);
        assert!((s.samples.len() as i32 - 48000).abs() < 60 && s.rate == 48000);
        let s = c.shrink(24000, 0.5);
        assert_eq!((s.rate, s.samples.len()), (24000, 12000));
        assert!((pitch_of(&s) - 500.0).abs() < 5.0);
        assert!(s.samples.last().unwrap().abs() < 0.01);
    }

    #[test]
    fn loads_wav_and_rejects_rubbish() {
        let dir = std::env::temp_dir().join(format!("soundsmith-decode-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("stereo.wav");
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 44100,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(&p, spec).unwrap();
        for _ in 0..1000 {
            w.write_sample(1 << 21).unwrap();
            w.write_sample(3 << 21).unwrap();
        }
        w.finalize().unwrap();
        let c = load(&p).unwrap();
        assert_eq!((c.rate, c.samples.len()), (44100, 1000));
        assert!((c.samples[500] - 0.5).abs() < 1e-4);
        let bad = dir.join("bad.mp3");
        std::fs::write(&bad, b"not a sound").unwrap();
        assert!(load(&bad).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
