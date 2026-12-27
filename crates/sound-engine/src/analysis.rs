//! What a sound looks like and is like: the coloured waveform, and the words
//! used to filter the library.

use crate::spectrum::Spectrum;
use crate::{split, Clip};
use serde::{Deserialize, Serialize};

/// Loudest point of a slice in the low (under 250 Hz), middle, and high (over
/// 2.5 kHz) part of the sound, each 0 to 1.
pub type Band = [f32; 3];

/// Words for the library filters. A sound can have several.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tag {
    /// A very short, bright start and little after it.
    Clicky,
    /// Most of the energy is low.
    Boomy,
    /// Most of the energy is high.
    Crisp,
    /// Rings at a clear pitch, like a bell or a coin.
    Tonal,
    /// Under 0.25 s.
    Short,
    /// Over 1 s.
    Long,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Traits {
    pub seconds: f32,
    /// See [`Clip::loudness_db`].
    pub loudness_db: f32,
    /// Where the middle of the energy is, in Hz. Loud parts count for more.
    pub brightness_hz: f32,
    /// Time from where it can first be heard to its loudest part.
    pub attack_ms: f32,
    /// 0 is noise, 1 is a pure tone.
    pub tonal: f32,
    pub tags: Vec<Tag>,
}

/// Quieter than this is taken for silence.
const SILENCE: f32 = 0.001;
/// The most sound that `traits` looks at, around the loudest part.
const LOOK_SECONDS: usize = 4;

impl Clip {
    /// The coloured waveform, in at most `slices` equal steps. The largest of
    /// the three is the height of the plain waveform there.
    pub fn bands(&self, slices: usize) -> Vec<Band> {
        let size = self.samples.len().div_ceil(slices.clamp(1, 4000)).max(1);
        let steps = split::steps(&self.samples, self.rate, size);
        // A step can be shorter than a bass wave. Looking a little to both
        // sides keeps the colours from flickering with each wave.
        let side = self.rate as usize / 400 / size;
        (0..steps.len())
            .map(|i| {
                let near = &steps[i.saturating_sub(side)..(i + side + 1).min(steps.len())];
                let parts = [0, 1, 2].map(|part| near.iter().fold(0f32, |top, s| top.max(s.peaks[part])));
                let top = parts.iter().copied().fold(1e-9, f32::max);
                parts.map(|p| p / top * steps[i].peak.min(1.0))
            })
            .collect()
    }

    pub fn traits(&self) -> Traits {
        let seconds = self.samples.len() as f32 / self.rate as f32;
        let mut out = Traits {
            seconds,
            loudness_db: self.loudness_db(),
            brightness_hz: 0.0,
            attack_ms: 0.0,
            tonal: 0.0,
            tags: vec![],
        };
        let heard = |s: &f32| s.abs() > SILENCE;
        let (Some(first), Some(last)) = (self.samples.iter().position(heard), self.samples.iter().rposition(heard))
        else {
            return out;
        };
        let sound = &self.samples[first..=last];

        // The level every millisecond, smoothed so that single waves do not count.
        let step = (self.rate as usize / 1000).max(1);
        let power: Vec<f32> = sound.chunks(step).map(|c| c.iter().map(|s| s * s).sum()).collect();
        let level: Vec<f32> =
            (0..power.len()).map(|i| power[i.saturating_sub(1)..(i + 2).min(power.len())].iter().sum()).collect();
        let top = level.iter().copied().fold(0.0, f32::max);
        let reaches = |part: f32| level.iter().position(|l| *l >= top * part).unwrap_or(0);
        let begin = reaches(0.01);
        out.attack_ms = (reaches(0.8) - begin) as f32;

        let from = (reaches(1.0) * step).saturating_sub(self.rate as usize / 2);
        let near = &sound[from..(from + self.rate as usize * LOOK_SECONDS).min(sound.len())];
        let spectrum = Spectrum::of(near, self.rate);
        out.brightness_hz = spectrum.centre();
        out.tonal = spectrum.tonal();

        let total: f32 = power.iter().sum();
        let start: f32 = power[begin..(begin + 20).min(power.len())].iter().sum();
        let length = sound.len() as f32 / self.rate as f32;
        let [low, high] = [0.0..split::EDGES[0], split::EDGES[1]..f32::MAX].map(|hz| spectrum.share(hz));
        let tags = [
            (Tag::Clicky, start > total * 0.8 && out.brightness_hz > 1000.0),
            (Tag::Boomy, low > 0.6),
            (Tag::Crisp, high > 0.5),
            (Tag::Tonal, out.tonal > 0.5 && out.brightness_hz > split::EDGES[0]),
            (Tag::Short, length < 0.25),
            (Tag::Long, length > 1.0),
        ];
        out.tags = tags.into_iter().filter(|t| t.1).map(|t| t.0).collect();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_sounds::*;

    #[test]
    fn bands_light_up_where_the_sound_is() {
        for (hz, part) in [(60.0, 0), (800.0, 1), (7000.0, 2)] {
            for slices in [100, 4000] {
                let bands = tone(48000, hz, 1.0, 0.5).bands(slices);
                assert!(bands.len() <= slices);
                for band in &bands[slices / 10..] {
                    let others: f32 = band.iter().sum::<f32>() - band[part];
                    assert!(others < band[part] * 0.1 + 1e-6, "{hz} Hz in {slices}: {band:?}");
                }
                let top = bands[slices / 10..].iter().fold(0f32, |m, b| m.max(b[part]));
                assert!((top - 0.5).abs() < 0.01, "{hz} Hz: {top}");
            }
        }
    }

    #[test]
    fn bands_share_one_scale() {
        // Two tones, the high one half as loud.
        let mut c = tone(48000, 80.0, 1.0, 0.4);
        put(&mut c, 0.0, &tone(48000, 5900.0, 1.0, 0.2));
        for [low, _, high] in &c.bands(50)[5..] {
            assert!((low - 0.6).abs() < 0.02 && (high / low - 0.5).abs() < 0.03, "{low} {high}");
        }
        assert!(Clip { rate: 48000, samples: vec![0.0; 100] }.bands(10).iter().all(|b| *b == [0.0; 3]));
        assert!(Clip { rate: 48000, samples: vec![] }.bands(10).is_empty());
        assert!(shot(48000, 0.5, 3.0).bands(100).iter().flatten().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn long_recordings_have_no_seams() {
        let bands = tone(48000, 300.0, 90.0, 0.5).bands(1000);
        let second: Vec<f32> = bands.iter().map(|b| b[0]).skip(1).collect();
        assert!(second.iter().all(|v| (v - second[0]).abs() < 0.01), "{second:?}");
    }

    fn tags(clip: &Clip) -> Vec<Tag> {
        clip.traits().tags
    }

    #[test]
    fn tags_fit_the_sound() {
        let click = make(48000, 0.3, |t| (t * 1e5).sin() * (-t / 0.002).exp());
        assert_eq!(tags(&click), [Tag::Clicky, Tag::Crisp, Tag::Short]);
        let boom = make(48000, 0.8, |t| (t * 380.0).sin() * (-t / 0.2).exp());
        assert_eq!(tags(&boom), [Tag::Boomy]);
        let bell = make(48000, 1.5, |t| 0.5 * ((t * 7000.0).sin() + (t * 11_300.0).sin()) * (-t / 0.4).exp());
        assert_eq!(tags(&bell), [Tag::Tonal, Tag::Long]);
        assert_eq!(tags(&hiss(48000, 0.5, 0.3)), [Tag::Crisp]);
        assert_eq!(tags(&ding(48000, 0.2, 0.8)), [Tag::Crisp, Tag::Tonal, Tag::Short]);
        assert_eq!(tags(&Clip { rate: 48000, samples: vec![0.0; 4800] }), []);
    }

    #[test]
    fn traits_measure_what_they_say() {
        let pure = tone(48000, 1000.0, 0.5, 0.5).traits();
        assert!((pure.brightness_hz - 1000.0).abs() < 20.0 && pure.tonal > 0.95, "{pure:?}");
        assert!(hiss(48000, 0.5, 0.5).traits().tonal < 0.1);
        assert!(shot(48000, 0.5, 0.8).traits().tonal < 0.2);
        // Silence before the sound is not part of the attack.
        let mut late = Clip { rate: 48000, samples: vec![0.0; 48000] };
        put(&mut late, 0.3, &make(48000, 0.3, |t| (t * 6000.0).sin() * (t / 0.05).min(1.0) * 0.5));
        let attack = late.traits().attack_ms;
        assert!((30.0..50.0).contains(&attack), "{attack}");
        // The loud part decides, not the long quiet one.
        let mut mixed = tone(48000, 200.0, 3.0, 0.03);
        put(&mut mixed, 0.5, &tone(48000, 5000.0, 0.2, 0.6));
        assert!(mixed.traits().brightness_hz > 4000.0);
    }
}
