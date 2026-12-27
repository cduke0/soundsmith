//! Room sound: the first echoes from the walls, then a fading tail.

use crate::dsp::{fade, peak};
use crate::fft::convolve;
use crate::filter::{Filter, SMOOTH};
use std::f32::consts::TAU;

/// The first echoes: milliseconds after the sound, and how strong.
const ECHOES: [(f32, f32); 9] = [
    (3.7, 0.8),
    (6.9, -0.62),
    (10.3, 0.7),
    (15.1, -0.5),
    (19.6, 0.52),
    (26.3, 0.4),
    (33.8, -0.36),
    (42.9, 0.3),
    (55.7, -0.22),
];

/// Adds a room around the sound. `amount` makes it larger and louder.
pub fn room(samples: &mut Vec<f32>, rate: u32, amount: f32) {
    let energy = |s: &[f32]| s.iter().map(|v| *v as f64 * *v as f64).sum::<f64>();
    let dry = energy(samples);
    if amount == 0.0 || dry == 0.0 {
        return;
    }
    let wet = convolve(samples, &reply(rate as f32, amount));
    // Set by energy, so a deep sound and a sharp one get the same amount.
    let gain = amount * 0.8 * (dry / energy(&wet).max(1e-20)).sqrt() as f32;
    let length = samples.len();
    samples.resize(wet.len(), 0.0);
    for (s, w) in samples.iter_mut().zip(&wet) {
        *s += w * gain;
    }
    // Drop the part of the tail nobody can hear.
    let quiet = peak(samples) * 0.001;
    let heard = samples.iter().rposition(|s| s.abs() > quiet).map_or(0, |i| i + 1);
    samples.truncate(heard.max(length));
    let added = samples.len() - length;
    fade(samples, 0, added.min(rate as usize / 40));
}

/// What the room answers to a single click.
fn reply(rate: f32, amount: f32) -> Vec<f32> {
    // Time until the tail is 60 dB down.
    let seconds = 0.2 + 0.9 * amount;
    let size = 0.6 + 0.7 * amount;
    let length = (seconds * rate) as usize;
    let mut out = vec![0.0; length];

    // Smooth noise is what thousands of small echoes add up to. It comes up
    // slowly enough to stay out of the way of the attack.
    let level = 1.6 / (seconds * rate / 13.8).sqrt();
    let mut seed = 1u32;
    for (i, o) in out.iter_mut().enumerate() {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = (seed >> 8) as f32 / (1 << 23) as f32 - 1.0;
        let t = i as f32 / rate;
        *o = noise * level * 1.7 * (-6.9 * t / seconds).exp() * (1.0 - (-t / 0.015).exp());
    }
    for (ms, strength) in ECHOES {
        if let Some(o) = out.get_mut((ms * size * rate / 1000.0) as usize) {
            *o += strength;
        }
    }
    // Walls and air take the high tones first.
    let mut held = 0.0;
    for (i, o) in out.iter_mut().enumerate() {
        let hz = 1500.0 + 8500.0 * (-(i as f32) / rate / (0.12 * seconds)).exp();
        held += (*o - held) * (1.0 - (-TAU * hz / rate).exp());
        *o = held;
    }
    // Deep tones would only make it muddy.
    Filter::high_pass(rate, 110.0, SMOOTH).run(&mut out);
    out
}
