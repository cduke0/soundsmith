//! The `.awc` container.
//!
//! Layout: a 16-byte header, a table of chunk indices, a table of sounds, a
//! table of chunks, then the chunks. Everything we do not understand is kept
//! as raw bytes, so an unedited file is written back byte for byte.

use crate::{cipher, AwcKey, Sound, ID_MASK};
use anyhow::{bail, ensure, Context, Result};
use std::collections::HashMap;

const MAGIC: &[u8; 4] = b"ADAT";
const HAS_CHUNK_INDICES: u16 = 1;
/// Per-sound encryption, multi-channel audio, multi-channel encryption.
const UNSUPPORTED_FLAGS: u16 = 2 | 4;

pub const CHUNK_DATA: u8 = 0x55;
pub const CHUNK_FORMAT: u8 = 0xFA;
pub const CHUNK_PEAK: u8 = 0x36;
const CHUNK_MARKERS: u8 = 0xBD;
const CHUNK_MIDI: u8 = 0x68;

const PEAK_BLOCK: usize = 4096;
const CODEC_PCM: u8 = 0;

#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    pub kind: u8,
    pub data: Vec<u8>,
    /// Position in the file relative to other chunks.
    order: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub id: u32,
    pub chunks: Vec<Chunk>,
}

#[derive(Clone, Debug)]
pub struct Awc {
    version: u16,
    flags: u16,
    /// Whether the file was encrypted when read.
    pub was_encrypted: bool,
    pub streams: Vec<Stream>,
}

fn u16_at(b: &[u8], at: usize) -> Result<u16> {
    let s = b.get(at..at + 2).context("sound file is cut short")?;
    Ok(u16::from_le_bytes(s.try_into().unwrap()))
}
fn u32_at(b: &[u8], at: usize) -> Result<u32> {
    let s = b.get(at..at + 4).context("sound file is cut short")?;
    Ok(u32::from_le_bytes(s.try_into().unwrap()))
}

fn align_of(kind: u8) -> usize {
    match kind {
        CHUNK_DATA | CHUNK_MIDI => 16,
        CHUNK_MARKERS => 4,
        _ => 1,
    }
}

/// Where the first chunk can start, after the header and the tables.
fn table_end(has_indices: bool, sounds: usize, chunks: usize) -> usize {
    16 + if has_indices { sounds * 2 } else { 0 } + sounds * 4 + chunks * 8
}

/// Puts chunks one after another from `start`, tells `placed` where each one
/// goes, and returns the size of the whole file.
fn lay_out(start: usize, chunks: impl Iterator<Item = (u8, usize)>, mut placed: impl FnMut(usize)) -> usize {
    let mut end = start;
    for (kind, len) in chunks {
        let align = align_of(kind);
        end = end.div_ceil(align) * align;
        placed(end);
        end += len;
    }
    end.div_ceil(4) * 4
}

impl Awc {
    pub fn parse(raw: &[u8], key: &AwcKey) -> Result<Self> {
        ensure!(raw.len() >= 16, "sound file is too small");
        let mut owned;
        let was_encrypted = &raw[..4] != MAGIC;
        let b: &[u8] = if was_encrypted {
            owned = raw.to_vec();
            cipher::decrypt(&mut owned, key);
            &owned
        } else {
            raw
        };
        ensure!(&b[..4] == MAGIC, "not a GTA V sound file");
        let version = u16_at(b, 4)?;
        let flags = u16_at(b, 6)?;
        if flags & UNSUPPORTED_FLAGS != 0 {
            bail!("this kind of sound file (flags {flags:#06x}) is not supported");
        }
        let count = u32_at(b, 8)? as usize;
        ensure!(count <= b.len() / 4, "sound file has an impossible sound count");

        let mut at = 16;
        if flags & HAS_CHUNK_INDICES != 0 {
            at += count * 2;
        }
        let mut heads = Vec::with_capacity(count);
        for _ in 0..count {
            let v = u32_at(b, at)?;
            heads.push((v & ID_MASK, (v >> 29) as usize));
            at += 4;
        }

        let mut offsets = Vec::new();
        let mut total = 0;
        let mut streams = Vec::with_capacity(count);
        for (id, chunk_count) in heads {
            let mut chunks = Vec::with_capacity(chunk_count);
            for _ in 0..chunk_count {
                let v = u32_at(b, at)? as u64 | (u32_at(b, at + 4)? as u64) << 32;
                at += 8;
                let offset = (v & 0xFFF_FFFF) as usize;
                let size = (v >> 28 & 0xFFF_FFFF) as usize;
                // A broken file could name the same data again and again.
                total += size;
                ensure!(total <= b.len().saturating_mul(4), "sound file has impossible sizes");
                let data = b.get(offset..offset + size).context("sound file points outside itself")?.to_vec();
                chunks.push(Chunk { kind: (v >> 56) as u8, data, order: offsets.len() });
                offsets.push(offset);
            }
            streams.push(Stream { id, chunks });
        }

        // Replace table order with position in the file.
        let mut by_offset: Vec<usize> = (0..offsets.len()).collect();
        by_offset.sort_by_key(|&i| (offsets[i], i));
        let mut rank = vec![0; offsets.len()];
        for (r, i) in by_offset.into_iter().enumerate() {
            rank[i] = r;
        }
        for c in streams.iter_mut().flat_map(|s| &mut s.chunks) {
            c.order = rank[c.order];
        }
        Ok(Awc { version, flags, was_encrypted, streams })
    }

    /// Writes the file. `key` encrypts it, as the game's own files are.
    pub fn write(&self, key: Option<&AwcKey>) -> Result<Vec<u8>> {
        let chunk_total: usize = self.streams.iter().map(|s| s.chunks.len()).sum();
        let has_indices = self.flags & HAS_CHUNK_INDICES != 0;
        let count = self.streams.len();
        let table_end = table_end(has_indices, count, chunk_total);

        let mut ordered: Vec<&Chunk> = self.streams.iter().flat_map(|s| &s.chunks).collect();
        ordered.sort_by_key(|c| c.order);
        ensure!(ordered.iter().enumerate().all(|(i, c)| c.order == i), "sound file chunk order is broken");
        let mut place = Vec::with_capacity(chunk_total);
        let total = lay_out(table_end, ordered.iter().map(|c| (c.kind, c.data.len())), |at| place.push(at));
        ensure!(total < 1 << 28, "sound file would be over the 256 MB format limit");

        let mut out = Vec::with_capacity(total);
        out.extend(MAGIC);
        out.extend(self.version.to_le_bytes());
        out.extend(self.flags.to_le_bytes());
        out.extend((count as u32).to_le_bytes());
        out.extend((table_end as u32).to_le_bytes());
        if has_indices {
            let mut first = 0usize;
            for s in &self.streams {
                out.extend(u16::try_from(first).context("too many chunks")?.to_le_bytes());
                first += s.chunks.len();
            }
        }
        for s in &self.streams {
            ensure!(s.chunks.len() < 8, "a sound has too many chunks");
            out.extend((s.id | (s.chunks.len() as u32) << 29).to_le_bytes());
        }
        for c in self.streams.iter().flat_map(|s| &s.chunks) {
            let v = place[c.order] as u64 | (c.data.len() as u64) << 28 | (c.kind as u64) << 56;
            out.extend(v.to_le_bytes());
        }
        for (i, c) in ordered.iter().enumerate() {
            out.resize(place[i], 0);
            out.extend(&c.data);
        }
        out.resize(total, 0);
        if let Some(key) = key {
            cipher::encrypt(&mut out, key);
        }
        Ok(out)
    }

    pub fn stream(&self, id: u32) -> Option<&Stream> {
        self.streams.iter().find(|s| s.id == id)
    }

    /// Replaces one sound. The slot's volume trim ("headroom") is kept.
    pub fn replace(&mut self, id: u32, sound: &Sound) -> Result<()> {
        let index = self
            .streams
            .iter()
            .position(|s| s.id == id)
            .with_context(|| format!("no sound {id:#010X} in this file"))?;
        let s = &mut self.streams[index];
        let format = s.format()?;
        ensure!(format.codec == CODEC_PCM, "sound {id:#010X} is not plain PCM");
        ensure!(s.can_replace()?, "sound {id:#010X} has loop points or markers, so it cannot be replaced yet");
        ensure!(!sound.samples.is_empty(), "the new sound is empty");
        ensure!(sound.samples.len() * 2 < 1 << 28, "the new sound is too long");
        let rate = u16::try_from(sound.rate).context("sample rate is over 65535 Hz")?;

        let peaks = peaks(&sound.samples);
        let new_format = {
            let old = &s.chunk(CHUNK_FORMAT).unwrap().data;
            let mut f = old.clone();
            f[0..4].copy_from_slice(&(sound.samples.len() as u32).to_le_bytes());
            f[8..10].copy_from_slice(&rate.to_le_bytes());
            f[20..24].copy_from_slice(&(peaks[0] as u32).to_le_bytes());
            f
        };
        let mut pcm = to_bytes(&sound.samples);
        let rest = peak_bytes(&peaks);

        let mut removed = None;
        let mut format_order = 0;
        for c in &mut s.chunks {
            match c.kind {
                CHUNK_DATA => c.data = std::mem::take(&mut pcm),
                CHUNK_FORMAT => {
                    c.data = new_format.clone();
                    format_order = c.order;
                }
                CHUNK_PEAK => {
                    c.data = rest.clone();
                    if rest.is_empty() {
                        removed = Some(c.order);
                    }
                }
                _ => {}
            }
        }
        let had_peak = s.chunk(CHUNK_PEAK).is_some();
        if let Some(gone) = removed {
            s.chunks.retain(|c| c.kind != CHUNK_PEAK);
            self.shift_orders(gone, false);
        } else if !had_peak && !rest.is_empty() {
            let at = format_order + 1;
            self.shift_orders(at, true);
            // The game lists chunks in ascending type order.
            let chunks = &mut self.streams[index].chunks;
            let pos = chunks.iter().position(|c| c.kind > CHUNK_PEAK).unwrap_or(chunks.len());
            chunks.insert(pos, Chunk { kind: CHUNK_PEAK, data: rest, order: at });
        }
        Ok(())
    }

    /// Changes the audio of a sound but not its length, so loops and markers
    /// keep working.
    pub fn redraw(&mut self, id: u32, samples: &[i16]) -> Result<()> {
        let s = self
            .streams
            .iter_mut()
            .find(|s| s.id == id)
            .with_context(|| format!("no sound {id:#010X} in this file"))?;
        let format = s.format()?;
        ensure!(format.codec == CODEC_PCM, "sound {id:#010X} is not plain PCM");
        ensure!(format.samples as usize == samples.len(), "sound {id:#010X} has to keep its length");
        let peaks = peaks(samples);
        for c in &mut s.chunks {
            match c.kind {
                CHUNK_DATA => c.data = to_bytes(samples),
                CHUNK_PEAK => c.data = peak_bytes(&peaks),
                CHUNK_FORMAT => c.data[20..24].copy_from_slice(&(peaks[0] as u32).to_le_bytes()),
                _ => {}
            }
        }
        Ok(())
    }

    /// Silences one sound. It is also made very short to free space, unless it
    /// loops or has markers, which depend on its length.
    pub fn mute(&mut self, id: u32) -> Result<()> {
        if let Some(s) = self.stream(id) {
            let f = s.format()?;
            let short = s.muted_samples()?;
            if short < f.samples as usize {
                return self.replace(id, &Sound { rate: f.rate as u32, samples: vec![0; short] });
            }
        }
        let s = self
            .streams
            .iter_mut()
            .find(|s| s.id == id)
            .with_context(|| format!("no sound {id:#010X} in this file"))?;
        ensure!(s.format()?.codec == CODEC_PCM, "sound {id:#010X} is not plain PCM");
        for c in &mut s.chunks {
            match c.kind {
                CHUNK_DATA | CHUNK_PEAK => c.data.fill(0),
                CHUNK_FORMAT => c.data[20..24].fill(0),
                _ => {}
            }
        }
        Ok(())
    }

    fn shift_orders(&mut self, from: usize, up: bool) {
        for c in self.streams.iter_mut().flat_map(|s| &mut s.chunks) {
            if up && c.order >= from {
                c.order += 1;
            } else if !up && c.order > from {
                c.order -= 1;
            }
        }
    }
}

/// The sizes in a file without its audio, to work out how big a changed file
/// will be without building it.
#[derive(Clone, Debug)]
pub struct Shape {
    has_indices: bool,
    /// In the order they are stored. A peak chunk that is not there has length
    /// 0, because a longer sound would add one in that place.
    pieces: Vec<Piece>,
    /// Which pieces hold the audio and the peaks of a sound.
    sounds: HashMap<u32, (usize, usize)>,
    count: usize,
}

#[derive(Clone, Copy, Debug)]
struct Piece {
    kind: u8,
    len: usize,
}

impl Awc {
    pub fn shape(&self) -> Shape {
        let mut ordered: Vec<(&Stream, &Chunk)> =
            self.streams.iter().flat_map(|s| s.chunks.iter().map(move |c| (s, c))).collect();
        ordered.sort_by_key(|(_, c)| c.order);
        let mut pieces = Vec::with_capacity(ordered.len());
        let (mut audio, mut peaks) = (HashMap::new(), HashMap::new());
        for (s, c) in ordered {
            match c.kind {
                CHUNK_DATA => _ = audio.insert(s.id, pieces.len()),
                CHUNK_PEAK => _ = peaks.insert(s.id, pieces.len()),
                _ => {}
            }
            pieces.push(Piece { kind: c.kind, len: c.data.len() });
            if c.kind == CHUNK_FORMAT && s.chunk(CHUNK_PEAK).is_none() {
                peaks.insert(s.id, pieces.len());
                pieces.push(Piece { kind: CHUNK_PEAK, len: 0 });
            }
        }
        let sounds = audio.into_iter().filter_map(|(id, a)| Some((id, (a, *peaks.get(&id)?)))).collect();
        Shape { has_indices: self.flags & HAS_CHUNK_INDICES != 0, pieces, sounds, count: self.streams.len() }
    }
}

impl Shape {
    /// What [`Awc::replace`] with a sound of this many samples does to the size.
    pub fn resize(&mut self, id: u32, samples: usize) -> Result<()> {
        let (audio, peaks) = *self.sounds.get(&id).with_context(|| format!("no sound {id:#010X} in this file"))?;
        self.pieces[audio].len = samples * 2;
        self.pieces[peaks].len = (peak_blocks(samples) - 1) * 2;
        Ok(())
    }

    /// The size [`Awc::write`] would give.
    pub fn size(&self) -> usize {
        let there = || self.pieces.iter().filter(|p| p.kind != CHUNK_PEAK || p.len > 0);
        lay_out(table_end(self.has_indices, self.count, there().count()), there().map(|p| (p.kind, p.len)), |_| {})
    }
}

fn to_bytes(samples: &[i16]) -> Vec<u8> {
    samples.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// What goes in the peak chunk. The first peak sits in the format chunk.
fn peak_bytes(peaks: &[u16]) -> Vec<u8> {
    peaks[1..].iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn peak_blocks(samples: usize) -> usize {
    (samples / PEAK_BLOCK).max(1)
}

/// Double the loudest sample of each full 4096-sample block, as the game stores it.
fn peaks(samples: &[i16]) -> Vec<u16> {
    samples
        .chunks(PEAK_BLOCK)
        .take(peak_blocks(samples.len()))
        .map(|b| {
            let top = b.iter().map(|v| v.unsigned_abs() as u32).max().unwrap_or(0);
            (top * 2).min(u16::MAX as u32) as u16
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Format {
    pub samples: u32,
    /// Where the sound starts again after its end, or -1 when it plays once.
    pub loop_point: i32,
    pub rate: u16,
    /// Hundredths of a dB. The game stores every sound close to full scale and
    /// plays it this much quieter, see [`Format::level_db`].
    pub headroom: i16,
    pub codec: u8,
    pub first_peak: u32,
}

impl Format {
    /// How much the game turns the sound up or down when it plays. The sounds
    /// peak at -2 dB and no headroom is below -2.01 dB, which puts the loudest
    /// ones at exactly full scale.
    pub fn level_db(&self) -> f32 {
        -(self.headroom as f32) / 100.0
    }
}

impl Stream {
    /// Whether nothing depends on its length: no loop, no markers.
    pub fn is_plain(&self) -> Result<bool> {
        let f = self.format()?;
        Ok(f.loop_point == -1 && f.codec == CODEC_PCM && self.chunk(CHUNK_MARKERS).is_none())
    }

    /// Whether a sound of another length can take its place. A sound that loops
    /// from its very start still loops afterwards.
    pub fn can_replace(&self) -> Result<bool> {
        let f = self.format()?;
        Ok(f.codec == CODEC_PCM && f.loop_point <= 0 && self.chunk(CHUNK_MARKERS).is_none())
    }

    /// How long the sound is after [`Awc::mute`].
    pub fn muted_samples(&self) -> Result<usize> {
        let f = self.format()?;
        let whole = f.samples as usize;
        Ok(if self.is_plain()? { whole.min((f.rate as usize / 20).max(1)) } else { whole })
    }

    pub fn chunk(&self, kind: u8) -> Option<&Chunk> {
        self.chunks.iter().find(|c| c.kind == kind)
    }

    pub fn format(&self) -> Result<Format> {
        let f = &self.chunk(CHUNK_FORMAT).context("not an ordinary sound")?.data;
        ensure!(f.len() >= 24, "sound has a short format block");
        Ok(Format {
            samples: u32_at(f, 0)?,
            loop_point: u32_at(f, 4)? as i32,
            rate: u16_at(f, 8)?,
            headroom: u16_at(f, 10)? as i16,
            codec: f[19],
            first_peak: u32_at(f, 20)?,
        })
    }

    pub fn sound(&self) -> Result<Sound> {
        Ok(Sound { rate: self.format()?.rate as u32, samples: self.samples()?.collect() })
    }

    /// The audio, without a copy of all of it.
    pub fn samples(&self) -> Result<impl DoubleEndedIterator<Item = i16> + ExactSizeIterator + '_> {
        ensure!(self.format()?.codec == CODEC_PCM, "sound {:#010X} is not plain PCM", self.id);
        let data = &self.chunk(CHUNK_DATA).context("sound has no audio")?.data;
        Ok(data.as_chunks().0.iter().map(|c| i16::from_le_bytes(*c)))
    }

    /// Checks that length and peak data agree with the audio.
    pub fn check(&self) -> Result<()> {
        let f = self.format()?;
        let s = self.sound()?;
        ensure!(f.samples as usize == s.samples.len(), "sound {:#010X}: wrong length", self.id);
        let want = peaks(&s.samples);
        let mut got = vec![f.first_peak];
        if let Some(c) = self.chunk(CHUNK_PEAK) {
            got.extend(c.data.as_chunks().0.iter().map(|c| u16::from_le_bytes(*c) as u32));
        }
        let close = got.len() == want.len() && got.iter().zip(&want).all(|(a, b)| a.abs_diff(*b as u32) <= 2);
        ensure!(close, "sound {:#010X}: wrong peak data", self.id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: AwcKey = [1, 2, 3, 4];

    fn sound(len: usize) -> Sound {
        Sound { rate: 44100, samples: (0..len).map(|i| ((i * 37) % 9000) as i16 - 4500).collect() }
    }

    fn sample_file() -> Awc {
        let format = |order| Chunk { kind: CHUNK_FORMAT, data: vec![0; 24], order };
        let data = |order| Chunk { kind: CHUNK_DATA, data: vec![1, 0, 2, 0], order };
        Awc {
            version: 1,
            flags: 0xFF01,
            was_encrypted: false,
            streams: vec![
                Stream { id: 5, chunks: vec![data(2), format(0)] },
                Stream { id: 9, chunks: vec![data(3), format(1)] },
            ],
        }
    }

    #[test]
    fn replaces_with_longer_and_shorter_sounds() {
        let mut a = sample_file();
        // Below one block, exactly on a boundary, several blocks, then short again.
        for len in [100, 4096, 8192, 50_000, 5000, 8191, 1] {
            a.replace(9, &sound(len)).unwrap();
            for key in [None, Some(&KEY)] {
                let back = Awc::parse(&a.write(key).unwrap(), &KEY).unwrap();
                assert_eq!(back.was_encrypted, key.is_some());
                assert_eq!(back.streams, a.streams, "length {len}");
                back.stream(9).unwrap().check().unwrap();
                assert_eq!(back.stream(9).unwrap().sound().unwrap(), sound(len));
                assert_eq!(back.stream(5).unwrap().sound().unwrap().samples, [1, 2]);
            }
        }
    }

    #[test]
    fn broken_files_are_errors_not_crashes() {
        let mut a = sample_file();
        a.replace(9, &sound(5000)).unwrap();
        let good = a.write(None).unwrap();
        let mut seed = 1u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize
        };
        for _ in 0..20_000 {
            let mut bad = good.clone();
            for _ in 0..1 + random() % 4 {
                // The tables are at the start.
                let at = random() % 100;
                bad[at] = random() as u8;
            }
            bad.truncate(bad.len() - random() % 3 * (random() % bad.len()) / 2);
            let Ok(file) = Awc::parse(&bad, &KEY) else { continue };
            for s in &file.streams {
                let _ = (s.sound(), s.check(), s.muted_samples(), s.can_replace());
            }
            file.shape().size();
        }
    }

    #[test]
    fn mute_shortens_only_plain_sounds() {
        let mut a = sample_file();
        // Loops from the start.
        a.replace(9, &sound(9000)).unwrap();
        a.mute(9).unwrap();
        let s = a.stream(9).unwrap();
        s.check().unwrap();
        assert!(s.sound().unwrap().samples == vec![0; 9000]);
        // Does not loop.
        a.replace(9, &sound(9000)).unwrap();
        let format = a.streams[1].chunks.iter_mut().find(|c| c.kind == CHUNK_FORMAT).unwrap();
        format.data[4..8].fill(0xFF);
        a.mute(9).unwrap();
        let s = a.stream(9).unwrap();
        s.check().unwrap();
        assert!(s.sound().unwrap().samples == vec![0; 2205]);
        assert_eq!(a.stream(5).unwrap().sound().unwrap().samples, [1, 2]);
    }

    #[test]
    fn a_shape_knows_the_size_without_building() {
        let original = sample_file();
        assert_eq!(original.shape().size(), original.write(None).unwrap().len());
        for (a, b) in [(1, 1), (4095, 4097), (8191, 8192), (50_000, 3), (3, 70_001)] {
            let (mut awc, mut shape) = (original.clone(), original.shape());
            for (id, len) in [(5, a), (9, b)] {
                awc.replace(id, &sound(len)).unwrap();
                shape.resize(id, len).unwrap();
            }
            assert_eq!(shape.size(), awc.write(None).unwrap().len(), "lengths {a} and {b}");
            // Peak chunks are there now, so shrinking has to drop them.
            let mut shape = awc.shape();
            shape.resize(5, 10).unwrap();
            awc.replace(5, &sound(10)).unwrap();
            assert_eq!(shape.size(), awc.write(None).unwrap().len());
        }
        assert!(original.shape().resize(7, 1).is_err());
    }

    #[test]
    fn redraw_keeps_the_length_and_the_loop() {
        let mut a = sample_file();
        a.replace(9, &sound(9000)).unwrap();
        let format = a.streams[1].chunks.iter_mut().find(|c| c.kind == CHUNK_FORMAT).unwrap();
        format.data[4..8].copy_from_slice(&500u32.to_le_bytes());
        assert!(a.replace(9, &sound(100)).is_err());
        assert!(a.redraw(9, &[1; 100]).is_err());
        a.redraw(9, &[7; 9000]).unwrap();
        let s = Awc::parse(&a.write(None).unwrap(), &KEY).unwrap().streams.remove(1);
        s.check().unwrap();
        assert_eq!(s.format().unwrap().loop_point, 500);
        assert_eq!(s.sound().unwrap().samples, vec![7; 9000]);
    }

    #[test]
    fn refuses_bad_input() {
        let mut a = sample_file();
        assert!(a.replace(7, &sound(10)).is_err());
        assert!(a.replace(9, &sound(0)).is_err());
        assert!(Awc::parse(&[0; 64], &KEY).is_err());
        let good = a.write(None).unwrap();
        for cut in [10, 20, 40, good.len() - 5] {
            assert!(Awc::parse(&good[..cut], &KEY).is_err(), "cut at {cut}");
        }
    }

    #[test]
    fn loud_peaks_do_not_overflow() {
        assert_eq!(peaks(&[i16::MIN]), [u16::MAX]);
    }
}
