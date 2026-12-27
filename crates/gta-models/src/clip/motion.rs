//! One recorded animation: which bones it moves and their value in every frame.
//!
//! The frames are cut into sequences of the same length. The last frame of one is
//! the first of the next.

use super::channels;
use super::file::{Budget, File};
use super::Track;
use anyhow::{bail, ensure, Result};

pub struct Motion {
    pub frames: usize,
    pub seconds: f32,
    pub tracks: Vec<Track>,
}

impl Motion {
    pub fn read(file: &File, at: usize, budget: &mut Budget) -> Result<Self> {
        let frames = file.u16(at + 0x14)?;
        let step = file.u16(at + 0x16)?;
        let seconds = file.f32(at + 0x18)?;
        ensure!(frames > 0 && step > 0 && seconds >= 0.0, "animation has an impossible length");
        let sequences = file.pointers(at + 0x40)?;
        ensure!(sequences.len() == (frames - 1).div_ceil(step).max(1), "animation has parts missing");

        let mut tracks = tracks(file, at + 0x50)?;
        budget.spend(frames * tracks.iter().map(|t| t.width).sum::<usize>())?;
        for t in &mut tracks {
            t.values = vec![0.0; frames * t.width];
        }
        for (i, &sequence) in sequences.iter().enumerate() {
            let first = i * step;
            channels::read(file, sequence, first..frames.min(first + step + 1), &mut tracks, budget)?;
        }
        for t in &mut tracks {
            if t.width == 4 {
                tidy_rotations(&mut t.values);
            }
            ensure!(t.values.iter().all(|v| v.is_finite()), "animation has an impossible number");
        }
        Ok(Motion { frames, seconds, tracks })
    }

    pub fn frames_per_second(&self) -> f64 {
        if self.seconds > 0.0 {
            (self.frames - 1) as f64 / self.seconds as f64
        } else {
            0.0
        }
    }
}

fn tracks(file: &File, at: usize) -> Result<Vec<Track>> {
    let (first, count) = file.list(at)?;
    let mut tracks = Vec::with_capacity(count);
    for i in 0..count {
        let at = first + i * 4;
        let width = match file.u8(at + 2)? {
            0 => 3,
            1 => 4,
            2 => 1,
            other => bail!("animation has a kind of value ({other}) that is not supported"),
        };
        tracks.push(Track { bone: file.u16(at)? as u16, kind: file.u8(at + 3)?, width, values: Vec::new() });
    }
    Ok(tracks)
}

/// Makes every rotation length 1. A rotation and its negative are the same, but
/// halfway between them is nothing useful, so each gets the sign that is closest
/// to the one before it.
fn tidy_rotations(values: &mut [f32]) {
    let mut before = [0.0, 0.0, 0.0, 1.0f32];
    for (i, q) in values.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let length = q.iter().map(|v| v * v).sum::<f32>().sqrt();
        if !(length > 1e-6 && length.is_finite()) {
            *q = before;
            continue;
        }
        let flip = i > 0 && q.iter().zip(before).map(|(a, b)| a * b).sum::<f32>() < 0.0;
        let scale = if flip { -1.0 / length } else { 1.0 / length };
        q.iter_mut().for_each(|v| *v *= scale);
        before = *q;
    }
}
