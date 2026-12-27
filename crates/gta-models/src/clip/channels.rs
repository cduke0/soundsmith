//! The packed numbers of one sequence.
//!
//! ```text
//! head (32 bytes)
//! settings   what each channel needs once: fixed values, scales, tables
//! frames     a row of bits for every frame, the same length each
//! lists      how many channels there are of each of the 9 kinds, then which they are
//! shortcuts  where the channels of the whole body's movement are (not needed here)
//! ```
//!
//! A channel is one number of a track, or a whole value that stays the same. The
//! settings and the bits in a row are in the order of the lists.

use super::file::{Budget, File};
use super::Track;
use anyhow::{bail, ensure, Context, Result};
use std::ops::Range;

const KINDS: usize = 9;
const HEAD: usize = 32;

/// Which numbers of a track have been read, one bit each.
#[derive(Clone, Copy, Default)]
struct Filled {
    parts: u8,
    /// Which number of a rotation was left out, because it follows from the others.
    missing: Option<usize>,
}

const WHOLE: u8 = 0b1000_0000;

/// Reads the sequence at `at` into `frames` of the tracks.
pub fn read(file: &File, at: usize, frames: Range<usize>, tracks: &mut [Track], budget: &mut Budget) -> Result<()> {
    let count = frames.len();
    let size = file.u32(at + 4)? as usize;
    let data = file.bytes(at + HEAD, size)?;
    budget.spend(size)?;
    let rows_at = file.u32(at + 0xC)? as usize;
    ensure!(file.u16(at + 0x16)? == count, "animation has the wrong number of frames");
    let row_size = file.u16(at + 0x18)?;
    let chunk = file.u8(at + 0x1E)? as usize;

    let lists_at = rows_at + count * row_size;
    let cut = "animation is cut short";
    let mut settings = Settings { data: data.get(..rows_at).context(cut)? };
    let mut rows = Rows { data: data.get(rows_at..lists_at).context(cut)?, row_bits: row_size * 8, next: 0 };
    let lists: Vec<usize> =
        data.get(lists_at..).context(cut)?.as_chunks().0.iter().map(|b| u16::from_le_bytes(*b) as usize).collect();

    let mut filled = vec![Filled::default(); tracks.len()];
    let mut list = KINDS;
    for kind in 0..KINDS {
        let channels = *lists.get(kind).context(cut)?;
        for &id in lists.get(list..list + channels).context(cut)? {
            let (track, part) = (id >> 2, id & 3);
            let done = filled.get_mut(track).context("animation moves a bone it does not name")?;
            let track = &mut tracks[track];
            let width = track.width;
            let values = &mut track.values[frames.start * width..frames.end * width];
            match kind {
                0 | 1 => {
                    ensure!(done.parts == 0 && width == [4, 3][kind], "animation has a value of the wrong kind");
                    let [x, y, z] = [settings.f32()?, settings.f32()?, settings.f32()?];
                    let w = (1.0 - x * x - y * y - z * z).max(0.0).sqrt();
                    values.chunks_exact_mut(width).for_each(|v| v.copy_from_slice(&[x, y, z, w][..width]));
                    done.parts = WHOLE;
                    continue;
                }
                7 => {
                    ensure!(width == 4 && done.missing.is_none(), "animation has a value of the wrong kind");
                    done.missing = Some(part);
                    continue;
                }
                // Says that all four numbers of a rotation are there, which we see anyway.
                8 => continue,
                _ => {}
            }
            ensure!(part < width && done.parts & (1 << part | WHOLE) == 0, "animation has the same value twice");
            done.parts |= 1 << part;
            let out = values[part..].iter_mut().step_by(width);
            match kind {
                2 => {
                    let v = settings.f32()?;
                    out.for_each(|o| *o = v);
                }
                3 => out.zip(rows.column(32)?).for_each(|(o, v)| *o = f32::from_bits(v)),
                4 => {
                    let bits = settings.u32()?;
                    let scale = settings.scale()?;
                    out.zip(rows.column(bits)?).for_each(|(o, v)| *o = scale.apply(v as f32));
                }
                5 => {
                    let (index_bits, value_bits) = (settings.u32()?, settings.u32()?);
                    let words = settings.u32()? as usize;
                    let scale = settings.scale()?;
                    let table = settings.words(words)?;
                    ensure!(value_bits <= 32, "animation has numbers that are too long");
                    for (o, index) in out.zip(rows.column(index_bits)?) {
                        let at = index as usize * value_bits as usize;
                        ensure!(at + value_bits as usize <= table.len() * 8, "animation has a table that is too short");
                        *o = scale.apply(bits(table, at, value_bits) as f32);
                    }
                }
                _ => {
                    // The length counts these four settings too.
                    let words = settings.u32()?.checked_sub(4).context(cut)? as usize;
                    let widths = settings.u32()?.to_le_bytes().map(u32::from);
                    let scale = settings.scale()?;
                    curve(settings.words(words)?, count, chunk, widths, out, scale)?;
                }
            }
        }
        // Each list is filled up to a multiple of four.
        list += channels.next_multiple_of(4);
    }

    for (track, done) in tracks.iter_mut().zip(filled) {
        let values = &mut track.values[frames.start * track.width..frames.end * track.width];
        match (track.width, done.parts, done.missing) {
            (_, WHOLE, None) | (1, 0b1, _) | (3, 0b111, _) | (4, 0b1111, None) => {}
            (4, 0b111, Some(part)) => values.as_chunks_mut().0.iter_mut().for_each(|q| complete(q, part)),
            _ => bail!("animation lacks the values of a bone"),
        }
    }
    Ok(())
}

/// Works out the number that was left out of a rotation. The others are in the
/// first three places.
fn complete(q: &mut [f32; 4], part: usize) {
    let w = (1.0 - q[0] * q[0] - q[1] * q[1] - q[2] * q[2]).max(0.0).sqrt();
    q[3] = w;
    q[part..].rotate_right(1);
}

struct Scale {
    step: f32,
    lowest: f32,
}

impl Scale {
    fn apply(&self, v: f32) -> f32 {
        v * self.step + self.lowest
    }
}

/// What channels need once, one after another.
struct Settings<'a> {
    data: &'a [u8],
}

impl<'a> Settings<'a> {
    fn words(&mut self, count: usize) -> Result<&'a [u8]> {
        let (taken, rest) = self.data.split_at_checked(count * 4).context("animation is cut short")?;
        self.data = rest;
        Ok(taken)
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.words(1)?.try_into().unwrap()))
    }

    fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.u32()?))
    }

    fn scale(&mut self) -> Result<Scale> {
        Ok(Scale { step: self.f32()?, lowest: self.f32()? })
    }
}

/// What changes from frame to frame.
struct Rows<'a> {
    data: &'a [u8],
    row_bits: usize,
    next: usize,
}

impl<'a> Rows<'a> {
    /// The next `width` bits of every row.
    fn column(&mut self, width: u32) -> Result<impl Iterator<Item = u32> + 'a> {
        let first = self.next;
        ensure!(width <= 32, "animation has numbers that are too long");
        self.next += width as usize;
        ensure!(self.next <= self.row_bits, "animation has frames that are too short");
        let (data, row_bits) = (self.data, self.row_bits);
        Ok((0..).map(move |row| bits(data, row * row_bits + first, width)))
    }
}

/// `count` bits from bit `at` on, at most 32, lowest first. Zeros after the end.
fn bits(data: &[u8], at: usize, count: u32) -> u32 {
    ((word(data, at / 8) >> (at % 8)) & ((1 << count) - 1)) as u32
}

fn word(data: &[u8], at: usize) -> u64 {
    if let Some(all) = data.get(at..at + 8) {
        return u64::from_le_bytes(all.try_into().unwrap());
    }
    let rest = data.get(at..).unwrap_or(&[]);
    let mut all = [0; 8];
    all[..rest.len()].copy_from_slice(rest);
    u64::from_le_bytes(all)
}

/// How many zero bits there are from bit `at` to the next one that is set.
fn zeros(data: &[u8], at: usize) -> Option<usize> {
    let mut from = at;
    while from < data.len() * 8 {
        let left = word(data, from / 8) >> (from % 8);
        if left != 0 {
            return Some(from - at + left.trailing_zeros() as usize);
        }
        from += 64 - from % 8;
    }
    None
}

/// A smooth curve. Only how much its slope changes is stored, which is mostly
/// nothing or very little and so takes few bits.
///
/// Every `chunk` frames it starts anew. First come the places where the chunks
/// start, then their first values, then the changes: some low bits, as many zeros
/// as the rest of the number, a one, and the sign unless the change is zero.
fn curve<'a>(
    data: &[u8],
    count: usize,
    chunk: usize,
    [place_bits, value_bits, low_bits, _]: [u32; 4],
    mut out: impl Iterator<Item = &'a mut f32>,
    scale: Scale,
) -> Result<()> {
    ensure!(chunk > 0 && place_bits.max(value_bits).max(low_bits) <= 32, "animation has a broken curve");
    let chunks = count.div_ceil(chunk);
    let values_at = chunks * place_bits as usize;
    let changes_at = values_at + chunks * value_bits as usize;
    let mut end = changes_at;
    for c in 0..chunks {
        let mut at = changes_at + bits(data, c * place_bits as usize, place_bits) as usize;
        // Chunks follow each other. Without this a broken file could have us read
        // the same long run of bits for every chunk.
        ensure!(at >= end, "animation has a broken curve");
        let mut value = bits(data, values_at + c * value_bits as usize, value_bits) as i64;
        let mut slope = 0i64;
        for frame in 0..chunk.min(count - c * chunk) {
            if frame > 0 {
                let low = bits(data, at, low_bits);
                at += low_bits as usize;
                let high = zeros(data, at).context("animation has a broken curve")?;
                at += high + 1;
                let mut change = (high as i64) << low_bits | low as i64;
                if change != 0 {
                    if bits(data, at, 1) == 1 {
                        change = change.wrapping_neg();
                    }
                    at += 1;
                }
                slope = slope.wrapping_add(change);
                value = value.wrapping_add(slope);
            }
            if let Some(out) = out.next() {
                *out = scale.apply(value as f32);
            }
        }
        end = at;
    }
    ensure!(end <= data.len() * 8, "animation has a broken curve");
    Ok(())
}
