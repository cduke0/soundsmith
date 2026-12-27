//! Tells whether two recordings are the same sound at another volume.

use gta_audio::Sound;
use sound_engine::Clip;
use std::borrow::Cow;

/// Peaks below this, out of 32768, count as silence.
pub(crate) const SILENT: f32 = 300.0;
/// In seconds.
const SHORTEST: f32 = 0.01;
/// A sound this close to full scale may have been held back by a limiter.
const FULL: f32 = 29_000.0;
const WINDOW: usize = 256;
/// How much of the sound has to be explained by the other one. The rest is
/// rounding, and the little a limiter changes within a window.
const ALIKE: f64 = 0.97;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Gain {
    pub db: f32,
    /// The loud parts were held back, so more may have been asked for.
    pub limited: bool,
    /// Nothing changed at all, going by the samples.
    pub same: bool,
}

/// The highest sample. Nobody can hear a sound shorter than [`SHORTEST`], and
/// some places in the game have one, so that counts as silence too.
pub(crate) fn loudest(sound: &Sound) -> f32 {
    if (sound.samples.len() as f32) < SHORTEST * sound.rate as f32 {
        return 0.0;
    }
    sound.samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0) as f32
}

/// How much louder `new` is than `old`, or nothing when it is another sound.
/// It may have a lower rate, and silence at its end may be gone.
pub(crate) fn louder_by(old: &Sound, new: &Sound) -> Option<Gain> {
    let seconds = |s: &Sound| s.samples.len() as f32 / s.rate.max(1) as f32;
    let shorter = seconds(new) / seconds(old);
    if !(0.05..1.5).contains(&shorter) {
        return None;
    }
    let old: Cow<[f32]> = if old.rate == new.rate {
        old.samples.iter().map(|s| *s as f32).collect()
    } else {
        Clip::from_sound(old).at_rate(new.rate).iter().map(|s| s * 32768.0).collect()
    };
    let new: Vec<f32> = new.samples.iter().map(|s| *s as f32).collect();
    let both = old.len().min(new.len());
    let quiet = |rest: &[f32]| rest.iter().all(|s| s.abs() < SILENT);
    if both == 0 || !quiet(&old[both..]) || !quiet(&new[both..]) {
        return None;
    }

    let (mut all, mut explained, mut apart) = (0.0, 0.0, 0.0);
    // The gain of each part, and how loud that part is.
    let mut gains: Vec<(f64, f64)> = Vec::with_capacity(both / WINDOW + 1);
    for (a, b) in old[..both].chunks(WINDOW).zip(new[..both].chunks(WINDOW)) {
        let sum = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(x, y)| (x * y) as f64).sum::<f64>();
        let (aa, bb, ab) = (sum(a, a), sum(b, b), sum(a, b));
        all += bb;
        apart += aa + bb - 2.0 * ab;
        if aa > 0.0 && ab > 0.0 {
            explained += ab * ab / aa;
            gains.push((ab / aa, (aa / a.len() as f64).sqrt()));
        }
    }
    if explained < all * ALIKE || gains.is_empty() {
        return None;
    }
    // Very quiet parts are mostly rounding.
    if gains.iter().any(|g| g.1 > 64.0) {
        gains.retain(|g| g.1 > 64.0);
    }
    // A limiter only turns down, so the parts with the most gain have the real one.
    gains.sort_by(|a, b| b.0.total_cmp(&a.0));
    let gain = gains[gains.len() / 10].0;
    let limited = new.iter().any(|s| s.abs() > FULL);
    Some(Gain { db: 20.0 * gain.log10() as f32, limited, same: apart < all * (1.0 - ALIKE) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fit::louder;

    fn noise(seed: u32, len: usize) -> Sound {
        let mut seed = seed;
        let samples = (0..len).map(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 16) as i16 as f32 * 0.6 * (-(i as f32) / 6000.0).exp()) as i16
        });
        Sound { rate: 48_000, samples: samples.collect() }
    }

    #[test]
    fn finds_the_change_in_volume() {
        let sound = noise(1, 30_000);
        for db in [-20.0, -6.0, 0.0, 3.0, 9.0, 15.0] {
            let gain = louder_by(&sound, &louder(&sound, db).unwrap()).unwrap();
            assert!((gain.db - db).abs() < 0.3, "{db} came back as {gain:?}");
            assert_eq!((gain.limited, gain.same), (db > 3.0, db == 0.0), "{db}");
        }
        // Stored smaller, without the silence at its end.
        let small = Clip::from_sound(&louder(&sound, -4.0).unwrap()).shrink(24_000, f32::MAX).to_sound();
        assert!((louder_by(&sound, &small).unwrap().db + 4.0).abs() < 0.5);
    }

    #[test]
    fn a_sound_too_short_to_hear_is_silence() {
        let loud = |len| Sound { rate: 32_000, samples: vec![20_000; len] };
        assert_eq!((loudest(&loud(1)), loudest(&loud(319)), loudest(&loud(320))), (0.0, 0.0, 20_000.0));
    }

    #[test]
    fn other_sounds_are_other_sounds() {
        let sound = noise(1, 30_000);
        assert_eq!(louder_by(&sound, &noise(2, 30_000)), None);
        // Cut short while it was still loud.
        let cut = Sound { rate: 48_000, samples: sound.samples[..5000].to_vec() };
        assert_eq!(louder_by(&sound, &cut), None);
        let mut other_start = sound.clone();
        other_start.samples.drain(..40);
        assert_eq!(louder_by(&sound, &other_start), None);
        assert_eq!(louder_by(&sound, &Sound { rate: 48_000, samples: vec![] }), None);
    }
}
