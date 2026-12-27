//! Splits a sound into low, middle and high, and measures each in small steps.
//! Works through the sound without keeping the split parts, so half an hour is
//! no problem.

use crate::filter::{Filter, SMOOTH};

/// Where low ends, and where high starts, in Hz.
pub const EDGES: [f32; 2] = [250.0, 2500.0];

/// One step of the sound.
#[derive(Clone, Copy, Default)]
pub struct Step {
    pub peak: f32,
    /// Peak of the low, middle and high part.
    pub peaks: [f32; 3],
    /// Average power of the low, middle and high part.
    pub power: [f32; 3],
}

/// Measures every `size` samples.
pub fn steps(samples: &[f32], rate: u32, size: usize) -> Vec<Step> {
    let mut out = vec![Step::default(); samples.len().div_ceil(size)];
    let threads = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 8));
    // A thread takes at least a few seconds of sound, or it is not worth starting.
    let share = out.len().div_ceil(threads).max(500_000 / size).max(1);
    let measure = |part: &mut [Step], first: usize| {
        let mut splitter = Splitter::new(rate as f32);
        // The filters need a moment of the sound before to settle.
        let from = first * size;
        samples[from.saturating_sub(rate as usize / 20)..from].iter().for_each(|s| _ = splitter.next(*s));
        for (step, samples) in part.iter_mut().zip(samples[from..].chunks(size)) {
            *step = splitter.measure(samples);
        }
    };
    if share >= out.len() {
        measure(&mut out, 0);
        return out;
    }
    std::thread::scope(|scope| {
        for (n, part) in out.chunks_mut(share).enumerate() {
            let measure = &measure;
            scope.spawn(move || measure(part, n * share));
        }
    });
    out
}

/// Four filters side by side, which the processor can do in one go.
type Lanes = [f32; 4];

/// Every part goes through its filters twice, which makes them steep:
/// low-pass for the low part, high-pass for the high part, and for the middle
/// a high-pass and then a low-pass.
struct Splitter {
    b: [Lanes; 3],
    a: [Lanes; 2],
    memory: [[Lanes; 2]; 2],
    /// The middle part after its high-pass, on its way to the low-pass.
    middle: f32,
}

impl Splitter {
    fn new(rate: f32) -> Self {
        let [low, high] = EDGES.map(|hz| hz.min(rate * 0.4));
        let filters = [
            Filter::low_pass(rate, low, SMOOTH),
            Filter::high_pass(rate, high, SMOOTH),
            Filter::high_pass(rate, low, SMOOTH),
            Filter::low_pass(rate, high, SMOOTH),
        ];
        Splitter {
            b: [0, 1, 2].map(|i| filters.map(|f| f.b[i] as f32)),
            a: [0, 1].map(|i| filters.map(|f| f.a[i] as f32)),
            memory: Default::default(),
            middle: 0.0,
        }
    }

    /// The low, middle and high part of the next sample.
    #[inline]
    fn next(&mut self, sample: f32) -> [f32; 3] {
        let mut x = [sample, sample, sample, self.middle];
        for [z1, z2] in &mut self.memory {
            let mut y = [0.0; 4];
            for i in 0..4 {
                y[i] = self.b[0][i] * x[i] + z1[i];
                z1[i] = self.b[1][i] * x[i] - self.a[0][i] * y[i] + z2[i];
                z2[i] = self.b[2][i] * x[i] - self.a[1][i] * y[i];
            }
            x = y;
        }
        self.middle = x[2];
        [x[0], x[3], x[1]]
    }

    fn measure(&mut self, samples: &[f32]) -> Step {
        let mut step = Step::default();
        for s in samples {
            step.peak = step.peak.max(s.abs());
            let parts = self.next(*s);
            for i in 0..3 {
                step.peaks[i] = step.peaks[i].max(parts[i].abs());
                step.power[i] += parts[i] * parts[i];
            }
        }
        step.power.iter_mut().for_each(|p| *p /= samples.len() as f32);
        step
    }
}
