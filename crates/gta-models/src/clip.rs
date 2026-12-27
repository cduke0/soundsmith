//! Clip dictionaries (`.ycd`): the game's animations.
//!
//! A dictionary holds recorded animations and clips. A clip is a stretch of one
//! recording, or of several that play together, with a name and tags. Many clips
//! can share a recording: all the ways to reload a gun are often one long take.

mod channels;
mod file;
mod motion;

use anyhow::{bail, ensure, Context, Result};
use file::{Budget, File};
use motion::Motion;
use std::collections::HashMap;
use std::rc::Rc;

/// How many numbers may be decoded at once (400 MB). Three dictionaries of the
/// 20,000 in the game have more, all of them hours of a DJ at work. Their clips
/// can still be read a few at a time with [`read_clips_where`].
const MAX_VALUES: usize = 100_000_000;

/// One animation, with a value for every frame.
///
/// The name is without folder and ending and in lower case (`fire_med`). A clip
/// that plays several recordings together (the body from one, the face from
/// another) is still one `Clip`, with the tracks of them all.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub name: String,
    pub seconds: f32,
    /// Values per track. The first is at 0 and the last at `seconds`.
    pub frames: usize,
    pub tracks: Vec<Track>,
    pub tags: Vec<Tag>,
}

/// How one bone moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// The bone's tag, see `Bone::tag`.
    pub bone: u16,
    /// 0 is the position (3 numbers), 1 the rotation (4 numbers, x y z w), 2 the
    /// scale (3 numbers), all inside the bone's parent. 5 and 6 are the position and
    /// rotation of the whole model, on bone 0. 7 and 8 are those of a camera, 22 and
    /// 24 to 26 move a face. Others are as the game numbers them.
    pub kind: u8,
    /// Numbers per frame.
    pub width: usize,
    /// Rotations have length 1 and never flip their sign from one frame to the next.
    pub values: Vec<f32>,
}

/// Something that happens during an animation, such as a sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub name: u32,
    /// In seconds.
    pub start: f32,
    pub end: f32,
    /// Hashes and numbers that belong to it, by the hash of their name. Each is the
    /// 32 bits as stored: a hash, a whole number, 0 or 1, or the bits of an `f32`.
    /// Text is given as its hash, and a vector as several values of one name.
    pub values: Vec<(u32, u32)>,
}

/// Every animation in a `.ycd`, by name. `data` is the whole file as it is stored,
/// with its 16-byte header.
pub fn read_clips(data: &[u8]) -> Result<Vec<Clip>> {
    read_clips_where(data, |_| true)
}

/// Only the animations whose name is `wanted`, which saves the time and memory for
/// the others.
pub fn read_clips_where(data: &[u8], wanted: impl Fn(&str) -> bool) -> Result<Vec<Clip>> {
    let file = File::open(data)?;
    let motion_map = file.must_follow(0x18)?;
    let motions = match file.u16(motion_map + 0x20)? {
        0 => Vec::new(),
        rows => file.map(file.must_follow(motion_map + 0x18)?, rows, file.u16(motion_map + 0x22)?)?,
    };
    let clips = match file.u16(0x30)? {
        0 => Vec::new(),
        rows => file.map(file.must_follow(0x28)?, rows, file.u16(0x32)?)?,
    };

    let mut reader =
        Reader { file: &file, motions: motions.into_iter().map(|at| (at, None)).collect(), budget: Budget(MAX_VALUES) };
    let mut found = Vec::new();
    for at in clips {
        let name = reader.name(at)?;
        if wanted(&name) {
            found.push(reader.clip(at, &name).with_context(|| format!("cannot read the animation {name}"))?);
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

struct Reader<'a> {
    file: &'a File,
    /// The recordings by their place in the file, read when a clip needs them.
    motions: HashMap<usize, Option<Rc<Motion>>>,
    budget: Budget,
}

/// A stretch of a recording.
struct Part {
    motion: Rc<Motion>,
    start: f64,
    end: f64,
    /// Seconds of the recording per second of the clip. Not 1 when recordings of
    /// slightly different lengths are fitted together.
    rate: f64,
}

impl Reader<'_> {
    /// Names are stored as `pack:/fire_med.clip`.
    fn name(&mut self, at: usize) -> Result<String> {
        let len = self.file.u16(at + 0x20)?;
        self.budget.spend(len)?;
        let stored = match self.file.follow(at + 0x18)? {
            Some(text) => self.file.text(text, len)?.to_lowercase(),
            None => String::new(),
        };
        let name = stored.rsplit(['/', '\\']).next().unwrap_or_default();
        Ok(name.strip_suffix(".clip").unwrap_or(name).to_string())
    }

    fn clip(&mut self, at: usize, name: &str) -> Result<Clip> {
        let file = self.file;
        let mut parts = Vec::new();
        match file.u32(at + 0x10)? {
            1 => parts.push(self.part(at + 0x50, at + 0x58)?),
            2 => {
                let (first, count) = file.list(at + 0x50)?;
                self.budget.spend(count)?;
                for entry in (0..count).map(|i| first + i * 24) {
                    parts.push(self.part(entry + 16, entry)?);
                }
            }
            other => bail!("this kind of clip ({other}) is not supported"),
        }
        let seconds = parts.iter().map(|p| (p.end - p.start) / p.rate).fold(0.0, f64::max);
        let frames = parts.iter().map(Part::frames).max().context("it has nothing to play")?;

        let mut tracks: Vec<Track> = Vec::new();
        for part in &parts {
            let places = part.places(frames, seconds);
            for t in &part.motion.tracks {
                // The game's own files never move a bone twice. If one does, the first counts.
                if parts.len() == 1 || !tracks.iter().any(|have| (have.bone, have.kind) == (t.bone, t.kind)) {
                    self.budget.spend(frames * t.width)?;
                    let values = sample(t, &places);
                    tracks.push(Track { bone: t.bone, kind: t.kind, width: t.width, values });
                }
            }
        }
        let tags = self.tags(at + 0x38, seconds as f32)?;
        Ok(Clip { name: name.to_string(), seconds: seconds as f32, frames, tracks, tags })
    }

    /// `times` is where the start, the end and the rate are.
    fn part(&mut self, pointer: usize, times: usize) -> Result<Part> {
        let file = self.file;
        let at = file.must_follow(pointer)?;
        let known = self.motions.get_mut(&at).context("it plays a recording that is not in the file")?;
        let motion = match known {
            Some(motion) => motion.clone(),
            None => known.insert(Rc::new(Motion::read(file, at, &mut self.budget)?)).clone(),
        };
        let [start, end, rate] = [file.f32(times)?, file.f32(times + 4)?, file.f32(times + 8)?].map(f64::from);
        let last = motion.seconds as f64;
        ensure!(0.0 <= start && start <= end && start <= last && rate > 1e-3, "it has impossible times");
        Ok(Part { motion, start, end: end.min(last), rate })
    }

    fn tags(&mut self, pointer: usize, seconds: f32) -> Result<Vec<Tag>> {
        let file = self.file;
        let Some(list) = file.follow(pointer)? else { return Ok(Vec::new()) };
        let mut tags = Vec::new();
        for at in file.pointers(list)? {
            let mut values = Vec::new();
            for value in file.pointers(at + 0x20)? {
                self.budget.spend(1)?;
                self.values(value, &mut values)?;
            }
            // Parts of the clip. A few in the game start a hair before it does.
            let [start, end] = [file.f32(at + 0x40)?, file.f32(at + 0x44)?].map(|part| part.clamp(0.0, 1.0) * seconds);
            tags.push(Tag { name: file.u32(at + 0x18)?, start, end, values });
        }
        self.budget.spend(tags.len())?;
        Ok(tags)
    }

    fn values(&mut self, at: usize, out: &mut Vec<(u32, u32)>) -> Result<()> {
        let file = self.file;
        let name = file.u32(at + 0x18)?;
        match file.u8(at + 8)? {
            4 => {
                let len = file.u16(at + 0x28)?;
                self.budget.spend(len)?;
                let text = file.follow(at + 0x20)?.map_or(Ok(&[][..]), |text| file.bytes(text, len))?;
                out.push((name, hash(text)));
            }
            kind => {
                let count = match kind {
                    6 => 3,
                    8 => 4,
                    _ => 1,
                };
                for i in 0..count {
                    out.push((name, file.u32(at + 0x20 + i * 4)?));
                }
            }
        }
        Ok(())
    }
}

impl Part {
    /// As many as the recording has in this stretch.
    fn frames(&self) -> usize {
        ((self.end - self.start) * self.motion.frames_per_second()).round() as usize + 1
    }

    /// Where each of `frames` frames is in the recording: a frame, and how far it is
    /// on the way to the next.
    fn places(&self, frames: usize, seconds: f64) -> Vec<(usize, f32)> {
        let last = (self.motion.frames - 1) as f64;
        let step = seconds / (frames - 1).max(1) as f64;
        (0..frames)
            .map(|i| {
                let time = (self.start + i as f64 * step * self.rate).min(self.end);
                let place = (time * self.motion.frames_per_second()).min(last);
                // Times are rounded, so what is meant as a whole frame is just beside it.
                if (place - place.round()).abs() < 0.002 {
                    (place.round() as usize, 0.0)
                } else {
                    (place as usize, place.fract() as f32)
                }
            })
            .collect()
    }
}

fn sample(track: &Track, places: &[(usize, f32)]) -> Vec<f32> {
    let width = track.width;
    let mut out = Vec::with_capacity(places.len() * width);
    for &(frame, on) in places {
        let from = &track.values[frame * width..][..width];
        if on == 0.0 {
            out.extend_from_slice(from);
            continue;
        }
        let to = &track.values[(frame + 1) * width..][..width];
        let first = out.len();
        out.extend(from.iter().zip(to).map(|(a, b)| a + (b - a) * on));
        if width == 4 {
            let q = &mut out[first..];
            let length = q.iter().map(|v| v * v).sum::<f32>().sqrt();
            q.iter_mut().for_each(|v| *v /= length);
        }
    }
    out
}

/// The game's name hash (Jenkins one-at-a-time, lower case).
fn hash(text: &[u8]) -> u32 {
    let mut h = 0u32;
    for b in text {
        h = h.wrapping_add(b.to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Builds a small `.ycd` piece by piece.
    struct Maker(Vec<u8>);

    /// A structure of `size` bytes, from (place, value, bytes) of each field.
    fn record(size: usize, fields: &[(usize, u64, usize)]) -> Vec<u8> {
        let mut out = vec![0; size];
        for &(at, value, len) in fields {
            out[at..at + len].copy_from_slice(&value.to_le_bytes()[..len]);
        }
        out
    }

    fn f(v: f32) -> u64 {
        v.to_bits() as u64
    }

    impl Maker {
        fn new() -> Self {
            Maker(vec![0; 0x40])
        }

        fn add(&mut self, bytes: &[u8]) -> u64 {
            self.0.resize(self.0.len().next_multiple_of(16), 0);
            let at = self.0.len();
            self.0.extend(bytes);
            0x5000_0000 + at as u64
        }

        fn list(&mut self, items: &[u64]) -> u64 {
            self.add(&items.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<_>>())
        }

        /// All in one chain.
        fn map(&mut self, things: &[u64]) -> u64 {
            let first =
                things.iter().rev().fold(0, |next, &thing| self.add(&record(32, &[(8, thing, 8), (16, next, 8)])));
            self.list(&[first])
        }

        fn motion(&mut self, frames: u64, step: u64, bones: &[(u16, u8, u8)], sequences: &[Vec<u8>]) -> u64 {
            let sequences: Vec<u64> = sequences.iter().map(|s| self.add(s)).collect();
            let list = self.list(&sequences);
            let ids: Vec<u8> = bones.iter().flat_map(|b| [b.0 as u8, (b.0 >> 8) as u8, b.1, b.2]).collect();
            let ids = self.add(&ids);
            // Always 10 frames a second.
            let seconds = f((frames - 1) as f32 / 10.0);
            let fields = [(0x14, frames, 2), (0x16, step, 2), (0x18, seconds, 4), (0x40, list, 8)];
            let lists = [(0x48, sequences.len() as u64, 2), (0x50, ids, 8), (0x58, bones.len() as u64, 2)];
            self.add(&record(0x60, &[&fields[..], &lists].concat()))
        }

        /// `parts` are recordings with start, end and rate.
        fn clip(&mut self, name: &str, parts: &[(u64, f32, f32, f32)], tags: &[u64]) -> u64 {
            let len = name.len() as u64;
            let name = self.add(name.as_bytes());
            let count = tags.len() as u64;
            let tags = self.list(tags);
            let tags = self.add(&record(16, &[(0, tags, 8), (8, count, 2)]));
            let mut fields = vec![(0x18, name, 8), (0x20, len, 2), (0x38, tags, 8)];
            if let [(motion, start, end, rate)] = *parts {
                fields.extend([(0x10, 1, 4), (0x50, motion, 8)]);
                fields.extend([(0x58, f(start), 4), (0x5C, f(end), 4), (0x60, f(rate), 4)]);
            } else {
                let entry = |p: &(u64, f32, f32, f32)| {
                    record(24, &[(0, f(p.1), 4), (4, f(p.2), 4), (8, f(p.3), 4), (16, p.0, 8)])
                };
                let list = self.add(&parts.iter().flat_map(entry).collect::<Vec<_>>());
                fields.extend([(0x10, 2, 4), (0x50, list, 8), (0x58, parts.len() as u64, 2)]);
            }
            self.add(&record(0x70, &fields))
        }

        fn finish(mut self, motions: &[u64], clips: &[u64]) -> Vec<u8> {
            let rows = self.map(motions);
            let map = self.add(&record(0x30, &[(0x18, rows, 8), (0x20, 1, 2), (0x22, motions.len() as u64, 2)]));
            let rows = self.map(clips);
            let head = [(0x18, map, 8), (0x28, rows, 8), (0x30, 1, 2), (0x32, clips.len() as u64, 2)];
            self.0[..0x40].copy_from_slice(&record(0x40, &head));
            store(self.0)
        }
    }

    fn store(mut data: Vec<u8>) -> Vec<u8> {
        let pages = data.len().div_ceil(0x2000);
        data.resize(pages * 0x2000, 0);
        let mut out = b"RSC7".to_vec();
        out.extend([46, (pages as u32) << 17, 0].iter().flat_map(|v| v.to_le_bytes()));
        let mut packed = flate2::write::DeflateEncoder::new(out, flate2::Compression::fast());
        packed.write_all(&data).unwrap();
        packed.finish().unwrap()
    }

    /// Bits in a row, from (value, how many bits).
    fn pack(values: impl IntoIterator<Item = (u32, u32)>) -> Vec<u8> {
        let bits: Vec<u8> = values.into_iter().flat_map(|(v, n)| (0..n).map(move |i| (v >> i & 1) as u8)).collect();
        bits.chunks(8).map(|c| c.iter().enumerate().map(|(i, b)| b << i).sum()).collect()
    }

    /// A channel: its kind, track and part, what it needs once, and its bits per frame.
    type Channel<'a> = (usize, u16, u16, Vec<u32>, &'a [(u32, u32)]);

    /// `channels` in the order of their kinds.
    fn sequence(frames: usize, channels: &[Channel]) -> Vec<u8> {
        let mut data: Vec<u8> = channels.iter().flat_map(|c| &c.3).flat_map(|v| v.to_le_bytes()).collect();
        let rows_at = data.len();
        let rows: Vec<Vec<u8>> =
            (0..frames).map(|i| pack(channels.iter().filter_map(|c| c.4.get(i).copied()))).collect();
        data.extend(rows.concat());
        let of_kind = |kind| channels.iter().filter(move |c| c.0 == kind).map(|c| c.1 << 2 | c.2).collect::<Vec<_>>();
        let mut lists: Vec<u16> = (0..9).map(|kind| of_kind(kind).len() as u16).collect();
        for mut list in (0..9).map(of_kind) {
            list.resize(list.len().next_multiple_of(4), 0xFFFF);
            lists.extend(list);
        }
        data.extend(lists.iter().flat_map(|v| v.to_le_bytes()));
        let head = [(4, data.len() as u64, 4), (0xC, rows_at as u64, 4), (0x16, frames as u64, 2)];
        let more = [(0x18, rows[0].len() as u64, 2), (0x1E, 3, 1)];
        [record(32, &[&head[..], &more].concat()), data].concat()
    }

    fn fixed(values: &[f32]) -> Vec<u32> {
        values.iter().map(|v| v.to_bits()).collect()
    }

    /// Five frames with every kind of channel.
    fn every_kind() -> Vec<u8> {
        let words = |bytes: Vec<u8>| -> Vec<u32> {
            let mut b = bytes;
            b.resize(b.len().next_multiple_of(4), 0);
            b.as_chunks().0.iter().map(|w| u32::from_le_bytes(*w)).collect()
        };
        // 3 bits per number: 7, 0, 5.
        let table = words(pack([(7, 3), (0, 3), (5, 3)]));
        // Three frames from 10 on: up 1, then 2 steeper. Then two from 7 on: down 2.
        let curve = words(pack([(0, 3), (7, 3), (10, 4), (7, 4), (0b011, 3), (0b0100, 4), (0b1100, 4)]));
        let scale = |step, lowest| fixed(&[step, lowest]);
        let raw = [1.5f32, -2.0, 0.0, 8.0, 9.0].map(|v| (v.to_bits(), 32));
        sequence(
            5,
            &[
                (0, 1, 0, fixed(&[0.6, 0.0, 0.0]), &[]),
                (1, 0, 0, fixed(&[1.0, 2.0, 3.0]), &[]),
                (2, 2, 0, fixed(&[4.0]), &[]),
                (2, 3, 0, fixed(&[0.0]), &[]),
                (2, 3, 1, fixed(&[0.0]), &[]),
                (2, 3, 2, fixed(&[0.6]), &[]),
                (2, 4, 0, fixed(&[0.0]), &[]),
                (2, 4, 1, fixed(&[-3.0]), &[]),
                (2, 4, 2, fixed(&[0.0]), &[]),
                (2, 4, 3, fixed(&[-4.0]), &[]),
                (3, 2, 1, vec![], &raw),
                (4, 2, 2, [vec![5], scale(0.5, 1.0)].concat(), &[(0, 5), (1, 5), (2, 5), (30, 5), (31, 5)]),
                (
                    5,
                    5,
                    0,
                    [vec![2, 3, table.len() as u32], scale(2.0, -1.0), table].concat(),
                    &[(0, 2), (1, 2), (2, 2), (1, 2), (0, 2)],
                ),
                (6, 6, 0, [vec![curve.len() as u32 + 4, 0x0001_0403], scale(0.5, 0.0), curve].concat(), &[]),
                (7, 3, 1, vec![], &[]),
                (8, 4, 0, vec![], &[]),
            ],
        )
    }

    const BONES: [(u16, u8, u8); 7] =
        [(10, 0, 0), (10, 1, 1), (11, 0, 0), (11, 1, 1), (12, 1, 1), (13, 2, 24), (14, 2, 24)];

    fn close(a: &[f32], b: &[f32]) {
        assert!(a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5), "{a:?} is not {b:?}");
    }

    #[test]
    fn reads_every_kind_of_channel() {
        let mut m = Maker::new();
        let motion = m.motion(5, 15, &BONES, &[every_kind()]);
        let clip = m.clip("pack:/Some/Fire_Med.clip", &[(motion, 0.0, 0.4, 1.0)], &[]);
        let clips = read_clips(&m.finish(&[motion], &[clip])).unwrap();
        let [c] = &clips[..] else { panic!("{clips:?}") };
        assert_eq!((c.name.as_str(), c.frames, c.seconds), ("fire_med", 5, 0.4));
        let ids: Vec<_> = c.tracks.iter().map(|t| (t.bone, t.width as u8, t.kind)).collect();
        assert_eq!(ids, BONES.map(|(bone, shape, kind)| (bone, [3, 4, 1][shape as usize], kind)));
        assert!(c.tracks.iter().all(|t| t.values.len() == 5 * t.width));

        close(&c.tracks[0].values, &[1.0, 2.0, 3.0].repeat(5));
        close(&c.tracks[1].values, &[0.6, 0.0, 0.0, 0.8].repeat(5));
        let moving = [[4.0, 1.5, 1.0], [4.0, -2.0, 1.5], [4.0, 0.0, 2.0], [4.0, 8.0, 16.0], [4.0, 9.0, 16.5]];
        close(&c.tracks[2].values, &moving.concat());
        // The second number was left out, the third is the 0.6.
        close(&c.tracks[3].values, &[0.0, 0.8, 0.0, 0.6].repeat(5));
        close(&c.tracks[4].values, &[0.0, -0.6, 0.0, -0.8].repeat(5));
        close(&c.tracks[5].values, &[13.0, -1.0, 9.0, -1.0, 13.0]);
        close(&c.tracks[6].values, &[5.0, 5.5, 7.0, 3.5, 2.5]);
    }

    /// One track whose values are `values`.
    fn plain(kind: (u8, u8), values: &[&[f32]]) -> Vec<u8> {
        let rows: Vec<Vec<(u32, u32)>> =
            (0..values[0].len()).map(|part| values.iter().map(|v| (v[part].to_bits(), 32)).collect()).collect();
        let mut channels: Vec<Channel> =
            rows.iter().enumerate().map(|(part, r)| (3, 0, part as u16, vec![], &r[..])).collect();
        if kind == (1, 1) {
            channels.push((8, 0, 0, vec![], &[]));
        }
        sequence(values.len(), &channels)
    }

    #[test]
    fn joins_sequences_and_keeps_the_sign() {
        let (a, b, c) = ([0.0, 0.0, 0.0, 1.0], [0.0, 0.6, 0.0, 0.8], [0.0, 0.8, 0.0, 0.6]);
        let minus = |q: [f32; 4]| q.map(|v| -v);
        let mut m = Maker::new();
        // The last frame of the first is the first of the second, here with the other sign.
        let sequences = [plain((1, 1), &[&a, &minus(a), &b]), plain((1, 1), &[&minus(b), &c])];
        let motion = m.motion(4, 2, &[(7, 1, 1)], &sequences);
        let clip = m.clip("pack:/turn.clip", &[(motion, 0.0, 0.3, 1.0)], &[]);
        let clips = read_clips(&m.finish(&[motion], &[clip])).unwrap();
        close(&clips[0].tracks[0].values, &[a, a, b, c].concat());
    }

    #[test]
    fn plays_a_stretch_and_several_recordings_together() {
        let mut m = Maker::new();
        let slow = m.motion(6, 15, &[(1, 2, 24)], &[plain((2, 24), &[&[0.0], &[1.0], &[2.0], &[3.0], &[4.0], &[5.0]])]);
        let other = m.motion(3, 15, &[(2, 2, 24)], &[plain((2, 24), &[&[0.0], &[10.0], &[20.0]])]);
        let stretch = m.clip("pack:/b.clip", &[(slow, 0.2, 0.4, 1.0)], &[]);
        let both = m.clip("pack:/a.clip", &[(slow, 0.1, 0.5, 1.0), (other, 0.0, 0.2, 0.5)], &[]);
        let file = m.finish(&[slow, other], &[stretch, both]);
        let clips = read_clips(&file).unwrap();
        assert_eq!(clips.iter().map(|c| (c.name.as_str(), c.frames)).collect::<Vec<_>>(), [("a", 5), ("b", 3)]);
        close(&[clips[0].seconds, clips[1].seconds], &[0.4, 0.2]);
        close(&clips[0].tracks[0].values, &[1.0, 2.0, 3.0, 4.0, 5.0]);
        close(&clips[0].tracks[1].values, &[0.0, 5.0, 10.0, 15.0, 20.0]);
        close(&clips[1].tracks[0].values, &[2.0, 3.0, 4.0]);

        let some = read_clips_where(&file, |name| name == "b").unwrap();
        assert_eq!(some, clips[1..]);
    }

    #[test]
    fn gives_tags_in_seconds() {
        let mut m = Maker::new();
        let text = m.add(b"PLAYER");
        let values = [
            m.add(&record(0x30, &[(8, 12, 1), (0x18, 5, 4), (0x20, 0xABCD_EF01, 4)])),
            m.add(&record(0x30, &[(8, 4, 1), (0x18, 6, 4), (0x20, text, 8), (0x28, 6, 2)])),
            m.add(&record(0x30, &[(8, 6, 1), (0x18, 7, 4), (0x20, 1, 4), (0x24, 2, 4), (0x28, 3, 4)])),
        ];
        let list = m.list(&values);
        let tag = record(0x50, &[(0x18, 99, 4), (0x20, list, 8), (0x28, 3, 2), (0x40, f(0.25), 4), (0x44, f(0.5), 4)]);
        let tag = m.add(&tag);
        let motion = m.motion(5, 15, &BONES, &[every_kind()]);
        let clip = m.clip("pack:/x.clip", &[(motion, 0.0, 0.4, 1.0)], &[tag]);
        let clips = read_clips(&m.finish(&[motion], &[clip])).unwrap();
        let [tag] = &clips[0].tags[..] else { panic!("{:?}", clips[0].tags) };
        assert_eq!(tag.name, 99);
        close(&[tag.start, tag.end], &[0.1, 0.2]);
        assert_eq!(tag.values, [(5, 0xABCD_EF01), (6, 1_862_763_509), (7, 1), (7, 2), (7, 3)]);
    }

    #[test]
    fn broken_files_give_an_error() {
        let mut m = Maker::new();
        let motion = m.motion(5, 15, &BONES, &[every_kind()]);
        let clip = m.clip("pack:/x.clip", &[(motion, 0.0, 0.4, 1.0)], &[]);
        let used = m.0.len();
        let good = m.finish(&[motion], &[clip]);
        assert!(read_clips(b"").is_err());
        assert!(read_clips(b"RIFF and then some more of it").is_err());
        // The very end of the stream only says that it ends.
        for len in 0..good.len() - 4 {
            assert!(read_clips(&good[..len]).is_err(), "cut to {len}");
        }

        let file = File::open(&good).unwrap();
        let data = file.bytes(0, 0x2000).unwrap().to_vec();
        // An entry of the index that is its own neighbour.
        let mut circle = data.clone();
        let row = file.must_follow(0x28).unwrap();
        let entry = file.must_follow(row).unwrap();
        circle.copy_within(row..row + 8, entry + 16);
        assert_eq!(read_clips(&store(circle)).unwrap_err().to_string(), "animation file has a broken index");

        for at in 0..used {
            for value in [0, 1, 0x7F, 0x80, 0xFF] {
                let mut bad = data.clone();
                bad[at] = value;
                // Many of these are still a file that makes sense. None may panic.
                let _ = read_clips(&store(bad));
            }
        }
    }
}
