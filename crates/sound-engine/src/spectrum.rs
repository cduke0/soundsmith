//! How the energy of a sound is spread over the frequencies.

use crate::fft::Fft;
use std::f32::consts::TAU;
use std::ops::Range;

/// Samples looked at together.
const BLOCK: usize = 2048;
const BINS: usize = BLOCK / 2;

/// Loud parts count for more, simply because they have more energy.
pub struct Spectrum {
    /// Hz from one entry to the next.
    step: f32,
    power: Vec<f32>,
    /// The part of `power` that belongs to clear pitches.
    pitched: Vec<f32>,
    /// All the power, with what was there before.
    whole: f32,
}

impl Spectrum {
    pub fn of(sound: &[f32], rate: u32) -> Self {
        Self::above(sound, &[], rate)
    }

    /// What `sound` has on top of `before`, such as a shot over music.
    pub fn above(sound: &[f32], before: &[f32], rate: u32) -> Self {
        let fft = Fft::new(BLOCK);
        let mut out =
            Spectrum { step: rate as f32 / BLOCK as f32, power: vec![0.0; BINS], pitched: vec![0.0; BINS], whole: 0.0 };
        // Twice the average, since what was there before goes up and down.
        let mut ground = vec![0.0; BINS];
        let scale = 2.0 * BINS as f32 / before.len().max(1) as f32;
        blocks(before, &fft, |power| ground.iter_mut().zip(power).for_each(|(g, p)| *g += *p * scale));
        blocks(sound, &fft, |power| {
            out.whole += power.iter().sum::<f32>();
            power.iter_mut().zip(&ground).for_each(|(p, g)| *p = (*p - g).max(0.0));
            out.add(power);
        });
        out
    }

    fn add(&mut self, power: &[f32]) {
        // Running totals make the averages below cheap.
        let mut total = vec![0.0; BINS + 1];
        for (i, p) in power.iter().enumerate() {
            total[i + 1] = total[i] + *p as f64;
        }
        let mean = |r: Range<usize>| if r.is_empty() { 0.0 } else { (total[r.end] - total[r.start]) / r.len() as f64 };
        for (i, p) in power.iter().enumerate() {
            self.power[i] += p;
            // A pitch stands far above what is a little to both sides of it.
            let below = mean(i.saturating_sub(16)..i.saturating_sub(4));
            let above = mean((i + 5).min(BINS)..(i + 17).min(BINS));
            if *p as f64 > 6.0 * below.max(above) {
                self.pitched[i] += p;
            }
        }
    }

    /// How much a frequency counts to the ear: deep tones hardly do.
    fn heard(&self, bin: usize) -> f32 {
        (bin as f32 * self.step / 1000.0).min(1.0).powi(2)
    }

    /// How much of the energy was not there before, 0 to 1.
    pub fn new_share(&self) -> f32 {
        self.power.iter().sum::<f32>() / self.whole.max(1e-20)
    }

    /// The middle of the energy, in Hz.
    pub fn centre(&self) -> f32 {
        let total: f32 = self.power.iter().sum();
        self.power.iter().enumerate().map(|(i, p)| i as f32 * self.step * p).sum::<f32>() / total.max(1e-20)
    }

    /// The share of the energy in a range of Hz.
    pub fn share(&self, hz: Range<f32>) -> f32 {
        let inside = |i: usize| hz.contains(&(i as f32 * self.step));
        let part: f32 = self.power.iter().enumerate().filter(|(i, _)| inside(*i)).map(|(_, p)| p).sum();
        part / self.power.iter().sum::<f32>().max(1e-20)
    }

    /// Where the clear pitches are, in Hz. 0 when there are none.
    pub fn pitch(&self) -> f32 {
        let total: f32 = self.pitched.iter().sum();
        self.pitched.iter().enumerate().map(|(i, p)| i as f32 * self.step * p).sum::<f32>() / total.max(1e-20)
    }

    /// 0 is noise, 1 is a pure tone.
    pub fn tonal(&self) -> f32 {
        let weigh = |power: &[f32]| power.iter().enumerate().map(|(i, p)| p * self.heard(i)).sum::<f32>();
        weigh(&self.pitched) / weigh(&self.power).max(1e-20)
    }
}

/// Calls `each` with the power in every frequency, block by block.
fn blocks(sound: &[f32], fft: &Fft, mut each: impl FnMut(&mut [f32])) {
    if sound.is_empty() {
        return;
    }
    // Each block fades in and out. The first one is centred on the start, so
    // that even a click there is heard in full.
    for block in 0..=sound.len().div_ceil(BINS) {
        let mut re = vec![0.0; BLOCK];
        for (i, r) in re.iter_mut().enumerate() {
            if let Some(s) = (block * BINS + i).checked_sub(BINS).and_then(|at| sound.get(at)) {
                *r = s * (0.5 - 0.5 * (TAU * i as f32 / BLOCK as f32).cos());
            }
        }
        let mut im = vec![0.0; BLOCK];
        fft.run(&mut re, &mut im);
        let mut power: Vec<f32> = re.iter().zip(&im).take(BINS).map(|(r, i)| r * r + i * i).collect();
        each(&mut power);
    }
}
