//! A stereo mix, used only for previews. The game's own sounds are mono.

use crate::filter::{Filter, SMOOTH};
use crate::{dsp, resample, Clip, CEILING};

#[derive(Clone, Debug)]
pub struct Stereo {
    pub rate: u32,
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl Stereo {
    pub fn new(rate: u32) -> Self {
        Stereo { rate, left: vec![], right: vec![] }
    }

    /// The gain for each ear from a level in dB and a side: -1 is left, 0 the
    /// middle, 1 right. A sound is equally loud everywhere.
    pub fn gains(db: f32, side: f32) -> [f32; 2] {
        let angle = (side.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
        // In the middle both ears get the sound unchanged.
        let gain = 10f32.powf(db / 20.0) * std::f32::consts::SQRT_2;
        [angle.cos() * gain, angle.sin() * gain]
    }

    /// Adds a sound at a time in seconds, with a gain for each ear.
    pub fn add(&mut self, clip: &Clip, at: f32, gains: [f32; 2]) {
        self.voice(clip, at, gains, 0.0, None);
    }

    /// Like [`Stereo::add`], with the changes the game makes while playing: a
    /// pitch in cents (100 is a semitone), and removing what is above
    /// `low_pass` Hz.
    pub fn voice(&mut self, clip: &Clip, at: f32, gains: [f32; 2], cents: f32, low_pass: Option<f32>) {
        let ratio = self.rate as f64 / clip.rate as f64 / 2f64.powf(cents as f64 / 1200.0);
        let mut samples = if ratio == 1.0 {
            std::borrow::Cow::from(&clip.samples)
        } else {
            resample::resample(&clip.samples, ratio).into()
        };
        if let Some(hz) = low_pass.filter(|hz| *hz < self.rate as f32 * 0.49) {
            Filter::low_pass(self.rate as f32, hz.max(20.0), SMOOTH).run(samples.to_mut());
        }
        let from = (at.max(0.0) * self.rate as f32).round() as usize;
        for (ear, gain) in [&mut self.left, &mut self.right].into_iter().zip(gains) {
            ear.resize(ear.len().max(from + samples.len()), 0.0);
            for (o, s) in ear[from..].iter_mut().zip(samples.iter()) {
                *o += s * gain;
            }
        }
    }

    /// The bytes of a 16-bit WAV. Moments that are too loud are turned down,
    /// both ears together so that nothing moves to the side.
    pub fn to_wav(&self) -> Vec<u8> {
        let levels: Vec<f32> = self.left.iter().zip(&self.right).map(|(l, r)| l.abs().max(r.abs())).collect();
        let gains = dsp::safe_gains(&levels, self.rate, CEILING);
        let bytes = self.left.len() as u32 * 4;
        let mut out = Vec::with_capacity(44 + bytes as usize);
        out.extend(b"RIFF");
        out.extend((36 + bytes).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16u32.to_le_bytes());
        out.extend([1, 0, 2, 0]); // PCM, two channels.
        out.extend(self.rate.to_le_bytes());
        out.extend((self.rate * 4).to_le_bytes());
        out.extend([4, 0, 16, 0]); // Four bytes per frame, 16 bits.
        out.extend(b"data");
        out.extend(bytes.to_le_bytes());
        for ((l, r), gain) in self.left.iter().zip(&self.right).zip(gains) {
            for s in [l, r] {
                out.extend(((s * gain * 32767.0).round() as i16).to_le_bytes());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_sounds::*;

    /// Both ears from the bytes of a WAV.
    fn ears(wav: &[u8]) -> [Vec<f32>; 2] {
        let all: Vec<f32> = wav[44..].as_chunks().0.iter().map(|b| i16::from_le_bytes(*b) as f32 / 32767.0).collect();
        [0, 1].map(|ear| all.iter().skip(ear).step_by(2).copied().collect())
    }

    #[test]
    fn a_loud_moment_leaves_the_rest_alone() {
        let mut mix = Stereo::new(48000);
        mix.add(&tone(48000, 500.0, 2.0, 0.2), 0.0, [1.0, 0.5]);
        mix.add(&tone(48000, 90.0, 0.1, 2.5), 1.0, [1.0, 0.2]);
        let [left, right] = ears(&mix.to_wav());
        assert!(left.iter().chain(&right).all(|s| s.abs() <= CEILING + 1e-3));
        for (i, (l, r)) in left.iter().zip(&right).enumerate() {
            let quiet = !(47_000..=72_000).contains(&i);
            assert!(!quiet || (l - mix.left[i]).abs() < 0.002, "{i}");
            // One gain for both ears.
            assert!((l * mix.right[i] - r * mix.left[i]).abs() < 0.002, "{i}");
        }
        assert_eq!(Stereo::new(48000).to_wav().len(), 44);
    }

    #[test]
    fn a_voice_is_moved_pitched_and_muffled() {
        let mut mix = Stereo::new(48000);
        mix.voice(&tone(24000, 1000.0, 0.5, 0.5), 0.25, [1.0, 0.0], 1200.0, None);
        assert_eq!(mix.left.len(), 12_000 + 12_000);
        assert!(mix.left[..11_990].iter().chain(&mix.right).all(|s| *s == 0.0));
        let ups = mix.left[12_000..].windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((ups as i32 - 500).abs() <= 2, "{ups} waves");

        let dull = |hz| {
            let mut mix = Stereo::new(48000);
            mix.voice(&tone(48000, hz, 0.5, 0.5), 0.0, [1.0; 2], 0.0, Some(1000.0));
            level(&mix.left[4800..]) - level(&tone(48000, hz, 0.5, 0.5).samples[4800..])
        };
        assert!(dull(200.0).abs() < 0.2 && dull(8000.0) < -30.0);
    }

    #[test]
    fn gains_keep_the_loudness() {
        assert!(Stereo::gains(0.0, 0.0).iter().all(|g| (g - 1.0).abs() < 1e-6));
        let [left, right] = Stereo::gains(-6.0, 1.0);
        assert!(left.abs() < 1e-6 && (right - 0.7088).abs() < 1e-3);
    }
}
