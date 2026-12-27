//! Tone filters, from the Audio EQ Cookbook.

use std::f64::consts::{FRAC_1_SQRT_2, PI};

/// The usual amount of edge for one gentle low-pass or high-pass.
pub const SMOOTH: f64 = FRAC_1_SQRT_2;
/// Two filters with these are steeper (24 dB per octave) and still smooth.
const STEEP: [f64; 2] = [0.5412, 1.3066];

/// A filter that remembers two samples.
#[derive(Clone, Copy)]
pub struct Filter {
    pub b: [f64; 3],
    pub a: [f64; 2],
}

impl Filter {
    fn new(b: [f64; 3], a: [f64; 3]) -> Self {
        Filter { b: b.map(|v| v / a[0]), a: [a[1] / a[0], a[2] / a[0]] }
    }

    pub fn low_pass(rate: f32, hz: f32, q: f64) -> Self {
        let (cos, alpha) = angle(rate, hz, q);
        let edge = (1.0 - cos) / 2.0;
        Self::new([edge, edge * 2.0, edge], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
    }

    pub fn high_pass(rate: f32, hz: f32, q: f64) -> Self {
        let (cos, alpha) = angle(rate, hz, q);
        let edge = (1.0 + cos) / 2.0;
        Self::new([edge, edge * -2.0, edge], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
    }

    /// Changes what is around `hz`. A lower `q` is wider.
    pub fn bell(rate: f32, hz: f32, q: f64, db: f32) -> Self {
        let (cos, alpha) = angle(rate, hz, q);
        let a = 10f64.powf(db as f64 / 40.0);
        Self::new([1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a], [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a])
    }

    /// Changes everything below `hz`.
    pub fn low_shelf(rate: f32, hz: f32, db: f32) -> Self {
        Self::shelf(rate, hz, db, 1.0)
    }

    /// Changes everything above `hz`.
    pub fn high_shelf(rate: f32, hz: f32, db: f32) -> Self {
        Self::shelf(rate, hz, db, -1.0)
    }

    /// The high shelf is the low shelf with some signs flipped.
    fn shelf(rate: f32, hz: f32, db: f32, sign: f64) -> Self {
        let (cos, alpha) = angle(rate, hz, SMOOTH);
        let a = 10f64.powf(db as f64 / 40.0);
        let (c, k, up, down) = (cos * sign, 2.0 * a.sqrt() * alpha, a + 1.0, a - 1.0);
        Self::new(
            [a * (up - down * c + k), 2.0 * a * (down - up * c) * sign, a * (up - down * c - k)],
            [up + down * c + k, -2.0 * (down + up * c) * sign, up + down * c - k],
        )
    }

    pub fn run(&self, samples: &mut [f32]) {
        let ([b0, b1, b2], [a1, a2]) = (self.b, self.a);
        let (mut z1, mut z2) = (0.0, 0.0);
        for s in samples {
            let x = *s as f64;
            let y = b0 * x + z1;
            z1 = b1 * x - a1 * y + z2;
            z2 = b2 * x - a2 * y;
            *s = y as f32;
        }
    }
}

/// Removes what is below `hz`.
pub fn low_cut(samples: &mut [f32], rate: f32, hz: f32) {
    STEEP.iter().for_each(|q| Filter::high_pass(rate, hz, *q).run(samples));
}

/// Removes what is above `hz`.
pub fn high_cut(samples: &mut [f32], rate: f32, hz: f32) {
    // A sound has nothing above half its rate.
    if hz < rate * 0.49 {
        STEEP.iter().for_each(|q| Filter::low_pass(rate, hz, *q).run(samples));
    }
}

/// The filter's frequency as an angle, kept where filters still work.
fn angle(rate: f32, hz: f32, q: f64) -> (f64, f64) {
    let w = 2.0 * PI * hz.min(rate * 0.49) as f64 / rate as f64;
    (w.cos(), w.sin() / (2.0 * q))
}
