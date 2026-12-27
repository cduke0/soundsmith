//! Removes steady background noise, for sounds cut out of videos.

use crate::fft::Fft;
use std::collections::VecDeque;
use std::f32::consts::PI;
use std::ops::Range;

/// How much a full clean turns the noise down.
const DEPTH_DB: f32 = 36.0;
/// How far around the cut to listen for the noise.
const LISTEN_SECONDS: f32 = 2.0;
/// Each block of the sound overlaps the next ones this many times.
const OVERLAP: usize = 4;

/// Cuts `part` out of `source` and turns down every frequency that is no
/// louder than the background around the cut.
pub fn clean(source: &[f32], rate: u32, part: Range<usize>, amount: f32) -> Vec<f32> {
    // Blocks of about 20 ms: short enough for attacks, long enough to tell tones apart.
    let size = (rate as usize / 45).next_power_of_two().max(64);
    let hop = size / OVERLAP;
    let blocks = Blocks::new(source, size);
    let noise = background(&blocks, rate, &part, amount);

    let (bins, count) = (size / 2 + 1, part.len().div_ceil(hop) + OVERLAP - 1);
    // Where block `n` starts, counted from the start of the cut.
    let place = |n: usize| (n as isize + 1) * hop as isize - size as isize;
    let first = part.start as isize;
    let floor = 10f32.powf(-DEPTH_DB * amount / 20.0);
    // Openings close over about 40 ms, so tails fade instead of being chopped.
    let close = (-(hop as f32) / (rate as f32 * 0.04)).exp();

    let mut out = vec![0f32; part.len()];
    let mut open = vec![0f32; bins];
    let mut near: VecDeque<Block> = (-1..=0).map(|n| blocks.at(first + n * hop as isize + place(0))).collect();
    for n in 0..count {
        near.push_back(blocks.at(first + place(n + 1)));
        let level = smooth(&near);
        for ((open, level), noise) in open.iter_mut().zip(&level).zip(&noise) {
            let wanted = (1.0 - noise * (1.0 + amount) / level.max(1e-20)).max(0.0).sqrt();
            *open = wanted.max(*open * close);
        }
        let sound = blocks.back(&near[1], |bin| floor + (1.0 - floor) * open[bin]);
        for (i, s) in sound.iter().enumerate() {
            let at = place(n) + i as isize;
            if at >= 0 && (at as usize) < out.len() {
                out[at as usize] += s;
            }
        }
        near.pop_front();
    }
    out
}

/// The level of the background in each frequency, from the quieter moments
/// around the cut.
fn background(blocks: &Blocks, rate: u32, part: &Range<usize>, amount: f32) -> Vec<f32> {
    let (size, hop) = (blocks.size, blocks.size / OVERLAP);
    let listen = (LISTEN_SECONDS * rate as f32) as usize;
    let end = blocks.source.len();
    let before = part.start.saturating_sub(listen)..part.start;
    let after = part.end..(part.end + listen).min(end);
    // A few times the usual movement is taken for noise too: steady noise
    // hardly moves, but music does. The loudest quarter is left out, since it
    // may be another shot.
    let (mut keep, mut reach) = (0.75, 1.0 + 3.0 * amount);
    // Before the cut is best: after it there is often an echo.
    let places = if before.len() >= listen / 4 {
        [before, 0..0]
    } else if before.len() + after.len() >= listen / 8 {
        [before, after]
    } else {
        // Nothing to go by but the sound itself, so only its quietest moments count.
        (keep, reach) = (0.15, 1.0);
        [before.start..after.end, 0..0]
    };
    let mut heard: Vec<(f32, Vec<f32>)> = Vec::new();
    for place in places {
        let starts: Vec<usize> = (place.start..).step_by(hop).take_while(|s| s + size <= place.end).collect();
        let mut near: VecDeque<Block> = starts.iter().take(2).map(|s| blocks.at(*s as isize)).collect();
        for s in starts.iter().skip(2) {
            near.push_back(blocks.at(*s as isize));
            let level = smooth(&near);
            heard.push((level.iter().sum(), level));
            near.pop_front();
        }
    }
    let bins = size / 2 + 1;
    if heard.is_empty() {
        return vec![0.0; bins];
    }
    heard.sort_by(|a, b| a.0.total_cmp(&b.0));
    heard.truncate((heard.len() as f32 * keep).ceil() as usize);
    let count = heard.len() as f32;
    (0..bins)
        .map(|bin| {
            let mean = heard.iter().map(|h| h.1[bin]).sum::<f32>() / count;
            let spread = heard.iter().map(|h| (h.1[bin] - mean).powi(2)).sum::<f32>() / count;
            mean + spread.sqrt() * reach
        })
        .collect()
}

/// The power in each frequency, averaged over three blocks and the
/// frequencies next to it. Without this, leftover noise would twinkle.
fn smooth(near: &VecDeque<Block>) -> Vec<f32> {
    let bins = near[0].re.len() / 2 + 1;
    let mut power = vec![0f32; bins];
    for block in near {
        for ((p, r), i) in power.iter_mut().zip(&block.re).zip(&block.im) {
            *p += r * r + i * i;
        }
    }
    let side = 2;
    (0..bins)
        .map(|bin| {
            let around = &power[bin.saturating_sub(side)..(bin + side + 1).min(bins)];
            around.iter().sum::<f32>() / (around.len() * near.len()) as f32
        })
        .collect()
}

/// One block of sound as frequencies.
struct Block {
    re: Vec<f32>,
    im: Vec<f32>,
}

/// Turns pieces of the source into frequencies and back.
struct Blocks<'a> {
    source: &'a [f32],
    size: usize,
    fft: Fft,
    window: Vec<f32>,
}

impl<'a> Blocks<'a> {
    fn new(source: &'a [f32], size: usize) -> Self {
        let window = (0..size).map(|i| (PI * (i as f32 + 0.5) / size as f32).sin()).collect();
        Blocks { source, size, fft: Fft::new(size), window }
    }

    /// The block that starts at `from`. Silence is used where the source has nothing.
    fn at(&self, from: isize) -> Block {
        let skip = (-from).max(0) as usize;
        let sound = self.source.get(from.max(0) as usize..).unwrap_or(&[]);
        let mut re = vec![0.0; self.size];
        for ((r, w), s) in re.iter_mut().zip(&self.window).skip(skip).zip(sound) {
            *r = s * w;
        }
        let mut im = vec![0.0; self.size];
        self.fft.run(&mut re, &mut im);
        Block { re, im }
    }

    /// Back to sound, with a gain for each frequency.
    fn back(&self, block: &Block, gain: impl Fn(usize) -> f32) -> Vec<f32> {
        let (mut re, mut im) = (block.re.clone(), block.im.clone());
        // The second half mirrors the first.
        for bin in 0..self.size {
            let gain = gain(bin.min(self.size - bin));
            re[bin] *= gain;
            im[bin] *= gain;
        }
        self.fft.run(&mut im, &mut re);
        let scale = 2.0 / (self.size * OVERLAP) as f32;
        re.iter().zip(&self.window).map(|(s, w)| s * w * scale).collect()
    }
}
