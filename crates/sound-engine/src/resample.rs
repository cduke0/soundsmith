//! Changing the number of samples, for another rate or another pitch.

use std::f64::consts::PI;
use std::sync::OnceLock;

/// Half the length of the filter, in zero crossings.
const CROSSINGS: usize = 32;
/// Steps in the master copy of the filter for each zero crossing.
const FINE: usize = 2048;
/// Ready-made filters for each zero crossing. In between, two are blended;
/// with this many the error is under -110 dB.
const ROWS: f64 = 512.0;
/// Shorter sounds are done before other threads have started.
const WORTH_THREADS: usize = 40_000;

/// Changes the number of samples by `ratio` using a windowed sinc filter.
pub fn resample(input: &[f32], ratio: f64) -> Vec<f32> {
    if input.is_empty() {
        return vec![];
    }
    let len = ((input.len() as f64 * ratio).round() as usize).max(1);
    let table = Table::new(ratio);
    let mut out = vec![0.0; len];
    let threads = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 8));
    if len < WORTH_THREADS || threads == 1 {
        table.fill(&mut out, 0, input, ratio);
        return out;
    }
    let size = len.div_ceil(threads);
    std::thread::scope(|scope| {
        for (n, part) in out.chunks_mut(size).enumerate() {
            let table = &table;
            scope.spawn(move || table.fill(part, n * size, input, ratio));
        }
    });
    out
}

/// The filter for every position between two samples, one row each.
struct Table {
    rows: usize,
    /// Half the length of a row.
    half: usize,
    values: Vec<f32>,
}

impl Table {
    fn new(ratio: f64) -> Self {
        // When shrinking, lower the filter so high tones do not fold down.
        let cutoff = ratio.min(1.0) * 0.96;
        // A lower filter is longer and smoother, so it needs fewer rows.
        let rows = (ROWS * cutoff).ceil().max(8.0) as usize;
        let half = (CROSSINGS as f64 / cutoff).ceil() as usize;
        let master = master();
        let mut values = Vec::with_capacity((rows + 1) * half * 2);
        for row in 0..=rows {
            let part = row as f64 / rows as f64;
            for tap in 0..half * 2 {
                let x = ((tap as f64 + 1.0 - half as f64 - part).abs() * cutoff * FINE as f64) as f32;
                let i = (x as usize).min(master.len() - 2);
                let blend = (x - i as f32).min(1.0);
                values.push((master[i] + (master[i + 1] - master[i]) * blend) * cutoff as f32);
            }
        }
        Table { rows, half, values }
    }

    /// Writes the samples from number `first` on.
    fn fill(&self, out: &mut [f32], first: usize, input: &[f32], ratio: f64) {
        let taps = self.half * 2;
        for (i, o) in out.iter_mut().enumerate() {
            let centre = (first + i) as f64 / ratio;
            let whole = centre as usize;
            let place = (centre - whole as f64) * self.rows as f64;
            let row = (place as usize).min(self.rows - 1);
            // The filter can hang over either end of the sound.
            let start = whole + 1;
            let skip = self.half.saturating_sub(start);
            let from = start + skip - self.half;
            let count = (taps - skip).min(input.len().saturating_sub(from));
            if count == 0 {
                continue;
            }
            let rows = &self.values[row * taps + skip..];
            let (a, b) = dot(&input[from..from + count], &rows[..count], &rows[taps..taps + count]);
            *o = a + (b - a) * (place - row as f64) as f32;
        }
    }
}

/// `input` times `a`, and `input` times `b`, each added up.
fn dot(input: &[f32], a: &[f32], b: &[f32]) -> (f32, f32) {
    const LANES: usize = 8;
    let (mut sa, mut sb) = ([0f32; LANES], [0f32; LANES]);
    let ((xs, last_x), (aa, last_a), (bb, last_b)) =
        (input.as_chunks::<LANES>(), a.as_chunks::<LANES>(), b.as_chunks::<LANES>());
    for ((x, a), b) in xs.iter().zip(aa).zip(bb) {
        for i in 0..LANES {
            sa[i] += x[i] * a[i];
            sb[i] += x[i] * b[i];
        }
    }
    let (mut a, mut b) = (sa.iter().sum::<f32>(), sb.iter().sum::<f32>());
    for ((x, ra), rb) in last_x.iter().zip(last_a).zip(last_b) {
        a += x * ra;
        b += x * rb;
    }
    (a, b)
}

/// One side of the filter in fine steps. Made once.
fn master() -> &'static [f32] {
    static MASTER: OnceLock<Vec<f32>> = OnceLock::new();
    MASTER.get_or_init(|| {
        let end = CROSSINGS * FINE;
        let at = |i: usize| {
            let (x, place) = (PI * i as f64 / FINE as f64, PI * i as f64 / end as f64);
            let window = 0.42 + 0.5 * place.cos() + 0.08 * (2.0 * place).cos();
            let sinc = if i == 0 { 1.0 } else { x.sin() / x };
            (sinc * window) as f32
        };
        (0..end).map(at).chain([0.0, 0.0]).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_sounds::{hiss, tone};

    /// The filter worked out in full for every sample, which is slow but exact.
    fn exact(input: &[f32], ratio: f64, i: usize) -> f64 {
        let cutoff = ratio.min(1.0) * 0.96;
        let (centre, reach) = (i as f64 / ratio, CROSSINGS as f64 / cutoff);
        let part = |(j, s): (usize, &f32)| {
            let x = j as f64 - centre;
            if x.abs() > reach {
                return 0.0;
            }
            let window = 0.42 + 0.5 * (PI * x / reach).cos() + 0.08 * (2.0 * PI * x / reach).cos();
            let sinc = if x == 0.0 { 1.0 } else { (PI * x * cutoff).sin() / (PI * x * cutoff) };
            *s as f64 * sinc * window * cutoff
        };
        input.iter().enumerate().map(part).sum()
    }

    #[test]
    fn matches_the_exact_filter() {
        let c = hiss(48000, 0.05, 0.9);
        for ratio in [160.0 / 147.0, 147.0 / 160.0, 0.5, 0.25, 4.0, 2f64.powf(-1.3 / 12.0), 2f64.powf(7.7 / 12.0)] {
            let out = resample(&c.samples, ratio);
            assert_eq!(out.len(), (2400.0 * ratio).round() as usize);
            for i in (0..out.len()).step_by(7).chain([out.len() - 1]) {
                let off = (out[i] as f64 - exact(&c.samples, ratio, i)).abs();
                assert!(off < 1e-5, "{ratio} at {i}: off by {off}");
            }
        }
    }

    #[test]
    fn tiny_and_long_sounds_work() {
        assert!(resample(&[], 2.0).is_empty());
        assert_eq!(resample(&[0.5], 0.1).len(), 1);
        assert_eq!(resample(&[0.5, 0.5], 3.0).len(), 6);
        // Long enough for threads, which must not leave seams.
        let c = tone(44100, 1000.0, 12.0, 0.5);
        let out = resample(&c.samples, 48.0 / 44.1);
        let want = tone(48000, 1000.0, 12.0, 0.5);
        assert!(out.iter().zip(&want.samples).skip(100).take(575_000).all(|(a, b)| (a - b).abs() < 1e-3));
    }

    /// Prints timings. Run it with
    /// `cargo test -p sound-engine how_fast -- --ignored --nocapture`.
    /// For 1.5 s of 48 kHz sound on a Ryzen 5600X, working out the sines for
    /// every sample took 60 to 75 ms on six threads. The table takes 3 to 5 ms
    /// on one thread and about 1.5 ms on six.
    #[test]
    #[ignore = "only prints timings"]
    fn how_fast() {
        let c = hiss(48000, 1.5, 0.5);
        for (name, ratio) in [("44.1 to 48 kHz", 48.0 / 44.1), ("48 to 24 kHz", 0.5), ("3 semitones up", 0.8409)] {
            let best = (0..10).map(|_| {
                let t = std::time::Instant::now();
                resample(&c.samples, ratio);
                t.elapsed()
            });
            println!("{name:<14} {:.1?}", best.min().unwrap());
        }
    }
}
