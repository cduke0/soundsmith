//! Made-up sounds for the tests. The same every time.

use crate::Clip;
use std::f32::consts::TAU;

/// Noise from a simple generator.
pub fn noise(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    (*seed >> 8) as f32 / (1 << 23) as f32 - 1.0
}

/// A sound from a formula: `each` gets the time in seconds.
pub fn make(rate: u32, seconds: f32, mut each: impl FnMut(f32) -> f32) -> Clip {
    Clip { rate, samples: (0..(rate as f32 * seconds) as usize).map(|i| each(i as f32 / rate as f32)).collect() }
}

pub fn tone(rate: u32, hz: f32, seconds: f32, level: f32) -> Clip {
    let step = hz as f64 / rate as f64;
    let mut turn = 0.0;
    make(rate, seconds, |_| {
        let s = (turn * std::f64::consts::TAU).sin() as f32 * level;
        turn = (turn + step).fract();
        s
    })
}

pub fn hiss(rate: u32, seconds: f32, level: f32) -> Clip {
    let mut seed = 7;
    make(rate, seconds, |_| noise(&mut seed) * level)
}

/// A crack, a thump and a tail.
pub fn shot(rate: u32, seconds: f32, level: f32) -> Clip {
    let mut seed = 1;
    make(rate, seconds, |t| {
        let crack = noise(&mut seed) * (0.7 * (-t / 0.015).exp() + 0.15 * (-t / 0.12).exp());
        level * (crack + 0.3 * (TAU * 90.0 * t).sin() * (-t / 0.05).exp())
    })
}

/// A small bell.
pub fn ding(rate: u32, seconds: f32, level: f32) -> Clip {
    make(rate, seconds, |t| {
        let ring = |hz: f32, part: f32, fade: f32| part * (TAU * hz * t).sin() * (-t / fade).exp();
        level * (ring(2600.0, 0.5, 0.06) + ring(3950.0, 0.3, 0.05) + ring(7100.0, 0.2, 0.03))
    })
}

/// Adds a sound to a longer one, `at` a time in seconds.
pub fn put(into: &mut Clip, at: f32, sound: &Clip) {
    let from = (at * into.rate as f32) as usize;
    into.samples[from..].iter_mut().zip(&sound.samples).for_each(|(o, s)| *o += s);
}

/// Level of a part, in dB.
pub fn level(samples: &[f32]) -> f32 {
    10.0 * (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).max(1e-12).log10()
}
