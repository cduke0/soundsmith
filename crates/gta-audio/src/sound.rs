//! A single mono 16-bit sound.

use anyhow::{bail, ensure, Context, Result};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Sound {
    pub rate: u32,
    pub samples: Vec<i16>,
}

impl Sound {
    /// The bytes of a WAV file.
    pub fn to_wav(&self) -> Vec<u8> {
        let bytes = self.samples.len() as u32 * 2;
        let mut out = Vec::with_capacity(44 + bytes as usize);
        out.extend(b"RIFF");
        out.extend((36 + bytes).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16u32.to_le_bytes());
        out.extend([1, 0, 1, 0]); // PCM, one channel.
        out.extend(self.rate.to_le_bytes());
        out.extend((self.rate * 2).to_le_bytes());
        out.extend([2, 0, 16, 0]); // Two bytes per sample, 16 bits.
        out.extend(b"data");
        out.extend(bytes.to_le_bytes());
        out.extend(self.samples.iter().flat_map(|s| s.to_le_bytes()));
        out
    }

    /// Loads a WAV of up to 48 kHz and mixes it to mono.
    pub fn load_wav(path: &Path) -> Result<Self> {
        let named = || format!("could not read {}", path.display());
        let mut r = hound::WavReader::open(path).with_context(named)?;
        let spec = r.spec();
        ensure!(
            (4000..=48000).contains(&spec.sample_rate),
            "{} is {} Hz; use 4000 to 48000 Hz",
            path.display(),
            spec.sample_rate
        );
        let raw: Vec<f32> = match spec.sample_format {
            hound::SampleFormat::Float => r.samples::<f32>().collect::<Result<_, _>>(),
            hound::SampleFormat::Int => {
                let scale = 1.0 / (1i64 << (spec.bits_per_sample - 1)) as f32;
                r.samples::<i32>().map(|v| v.map(|v| v as f32 * scale)).collect()
            }
        }
        .with_context(named)?;
        let channels = spec.channels as usize;
        let samples: Vec<i16> =
            raw.chunks_exact(channels).map(|c| to_i16(c.iter().sum::<f32>() / channels as f32)).collect();
        if samples.is_empty() {
            bail!("{} has no audio in it", path.display());
        }
        Ok(Sound { rate: spec.sample_rate, samples })
    }

    pub fn save_wav(&self, path: &Path) -> Result<()> {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: self.rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(path, spec)?;
        for s in &self.samples {
            w.write_sample(*s)?;
        }
        Ok(w.finalize()?)
    }
}

fn to_i16(v: f32) -> i16 {
    (v * 32768.0).round().clamp(-32768.0, 32767.0) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_round_trip_and_stereo_mix() {
        let dir = std::env::temp_dir().join(format!("soundsmith-wav-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.wav");
        let s = Sound { rate: 22050, samples: vec![0, 1, -1, i16::MAX, i16::MIN] };
        s.save_wav(&p).unwrap();
        assert_eq!(Sound::load_wav(&p).unwrap(), s);

        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 44100,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(&p, spec).unwrap();
        for v in [256 * 1000, 256 * 3000] {
            w.write_sample(v).unwrap();
        }
        w.finalize().unwrap();
        assert_eq!(Sound::load_wav(&p).unwrap().samples, [2000]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
