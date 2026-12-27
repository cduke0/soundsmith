//! Effects that change how a sound hits: punch and drive.

use crate::dsp::{loudness_db, peak};
use crate::CEILING;
use std::f64::consts::PI;

/// How far full punch moves the attack.
const PUNCH_DB: f32 = 12.0;

/// Raises the attack against the rest, or softens it when `amount` is under 0.
pub fn punch(samples: &mut [f32], rate: f32, amount: f32) {
    let before = peak(samples);
    if amount == 0.0 || before == 0.0 {
        return;
    }
    // Two followers of the level, moved in steps of about 0.7 ms. The slow one
    // needs time to catch up, so the gap between them is the attack.
    let step = (rate / 1500.0).ceil() as usize;
    let pace = |seconds: f32| (-(step as f32) / (rate * seconds)).exp();
    let (fall, rise) = (pace(0.03), 1.0 - pace(0.02));
    let (mut fast, mut slow) = (0f32, 0f32);
    let mut gains: Vec<f32> = samples
        .chunks(step)
        .map(|part| {
            fast = peak(part).max(fast * fall);
            slow += (fast - slow) * rise;
            // The small addition keeps noise before the sound from counting.
            let gap = 20.0 * (fast / (slow + before * 0.003)).log10();
            10f32.powf(amount * gap.clamp(0.0, PUNCH_DB) / 20.0)
        })
        .collect();
    gains.push(gains[gains.len() - 1]);
    // Each step glides to the next one's gain, so there is no click, and the
    // gain is already there when an attack starts.
    for (part, gain) in samples.chunks_mut(step).zip(gains.windows(2)) {
        let slope = (gain[1] - gain[0]) / step as f32;
        for (i, s) in part.iter_mut().enumerate() {
            *s *= gain[0] + slope * i as f32;
        }
    }
    // The raised attack may not fit. Turning everything down for it would make
    // the sound weak, and flattening it would undo the punch, so each does half.
    let over = peak(samples) / before.max(CEILING);
    if over > 1.0 {
        let gain = 1.0 / over.sqrt();
        samples.iter_mut().for_each(|s| *s = round_off(*s * gain, before.max(CEILING)));
    }
}

/// Bends what is near `most` or over it, so that nothing goes past.
fn round_off(sample: f32, most: f32) -> f32 {
    let knee = most * 0.6;
    let over = (sample.abs() - knee).max(0.0);
    let bent = (most - knee) * bend(over / (most - knee));
    if over > 0.0 {
        (knee + bent).copysign(sample)
    } else {
        sample
    }
}

/// Saturation: thicker, dirtier, and about as loud as before.
pub fn drive(samples: &mut [f32], rate: u32, amount: f32) {
    let (before, top) = (loudness_db(samples, rate), peak(samples));
    if amount == 0.0 || top == 0.0 {
        return;
    }
    // From barely bent to 18 dB into the curve.
    let push = 0.25 * 30f32.powf(amount) / top;
    // The curve makes new high tones. At four times the rate they fit, and
    // are removed on the way back instead of folding into false ones.
    let (wide, narrow) = (between_filter(40), between_filter(6));
    let mut high = double(&double(samples, &wide), &narrow);
    high.iter_mut().for_each(|s| *s = bend(*s * push));
    let low = halve(&halve(&high, &narrow), &wide);
    let gain = 10f32.powf((before - loudness_db(&low, rate)) / 20.0);
    for (s, l) in samples.iter_mut().zip(low) {
        *s = l * gain;
    }
}

/// Close to tanh, but much faster.
fn bend(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

/// The filter that finds the value half-way between two samples, from `reach`
/// samples on each side. One side only; the other is the same.
fn between_filter(reach: usize) -> Vec<f32> {
    let raw: Vec<f64> = (0..reach)
        .map(|k| {
            let x = k as f64 + 0.5;
            let place = PI * x / reach as f64;
            (PI * x).sin() / (PI * x) * (0.42 + 0.5 * place.cos() + 0.08 * (2.0 * place).cos())
        })
        .collect();
    let total: f64 = raw.iter().sum::<f64>() * 2.0;
    raw.iter().map(|v| (v / total) as f32).collect()
}

/// The values half-way before each sample, and one after the last.
fn between(samples: &[f32], filter: &[f32]) -> Vec<f32> {
    let reach = filter.len();
    let mut padded = vec![0.0; samples.len() + reach * 2];
    padded[reach..reach + samples.len()].copy_from_slice(samples);
    let mut out = vec![0.0; samples.len() + 1];
    for (k, f) in filter.iter().enumerate() {
        for ((o, a), b) in out.iter_mut().zip(&padded[reach - 1 - k..]).zip(&padded[reach + k..]) {
            *o += f * (a + b);
        }
    }
    out
}

/// Twice as many samples of the same sound.
fn double(samples: &[f32], filter: &[f32]) -> Vec<f32> {
    let middle = between(samples, filter);
    let mut out = vec![0.0; samples.len() * 2];
    for ((o, s), m) in out.as_chunks_mut().0.iter_mut().zip(samples).zip(&middle[1..]) {
        *o = [*s, *m];
    }
    out
}

/// Half as many samples, without what no longer fits.
fn halve(samples: &[f32], filter: &[f32]) -> Vec<f32> {
    let pairs = samples.as_chunks::<2>().0;
    let odd: Vec<f32> = pairs.iter().map(|s| s[1]).collect();
    let middle = between(&odd, filter);
    pairs.iter().zip(&middle).map(|(s, m)| (s[0] + m) / 2.0).collect()
}
