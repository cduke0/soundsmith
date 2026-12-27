//! Read-only access to any game archive, including archives inside archives.
//! Only file lists are loaded; contents are read on demand, because some game
//! archives are several gigabytes.

use crate::Keys;
use anyhow::{bail, ensure, Context, Result};
use flate2::read::DeflateDecoder;
use rpf_archive::crypto::cipher::{decrypt_aes, decrypt_ng};
use std::fs::File;
use std::io::Read;
use std::path::Path;

const MAGIC: u32 = 0x5250_4637;
const RESOURCE_MAGIC: u32 = 0x3743_5352;
const FOLDER_MARK: u32 = 0x7FFF_FF00;
/// File lists larger than this mean the header was misread.
const MAX_TABLE: usize = 64 << 20;
/// Limits for archives from other people. The game's longest list has about
/// 1,600 files and folders, and its names are short.
pub(crate) const MOST_ENTRIES: usize = 1 << 16;
pub(crate) const MOST_NAME: usize = 255;
const MOST_PATH: usize = 1024;
/// The largest file one read gives back. Not even a whole sound archive of the
/// game is this large.
const MOST_BYTES: usize = 128 << 20;
/// Every resource starts with this many bytes of its own.
const RESOURCE_HEADER: usize = 16;
/// What the list says when a resource is too large for its three bytes.
const TOO_LARGE_TO_SAY: u32 = 0xFF_FFFF;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Encryption {
    None,
    Aes,
    Ng,
}

#[derive(Clone, Debug)]
pub struct VolumeFile {
    /// Lower-case path inside the volume, with `/`. Nested archives appear as folders.
    pub path: String,
    offset: u64,
    stored: usize,
    size: usize,
    compressed: bool,
    encryption: Encryption,
}

/// A model, a texture dictionary or another file that the game loads straight
/// into memory. They are listed apart, because sounds and settings never are.
#[derive(Clone, Debug)]
pub struct ResourceFile {
    /// Like [`VolumeFile::path`].
    pub path: String,
    pub place: Place,
}

/// Where a resource is. Resources are not encrypted (scripts are, and nothing
/// here needs those), so this is enough to read one again later without the
/// keys or the archive's file list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub offset: u64,
    /// Bytes in the archive, or `0xFFFFFF` when the resource itself says.
    pub stored: u32,
    /// How large its two parts are in memory, as the game packs it.
    pub flags: [u32; 2],
}

/// What a volume is read from.
enum Source {
    File(File),
    Bytes(Vec<u8>),
}

pub struct Volume {
    source: Source,
    pub files: Vec<VolumeFile>,
    pub resources: Vec<ResourceFile>,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
fn u24_at(b: &[u8], at: usize) -> usize {
    b[at] as usize | (b[at + 1] as usize) << 8 | (b[at + 2] as usize) << 16
}

impl VolumeFile {
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap()
    }

    /// Bytes it takes when it is read. This is what the archive says, so it can
    /// be anything.
    pub fn size(&self) -> usize {
        self.size
    }
}

impl ResourceFile {
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap()
    }
}

impl Volume {
    /// `enter` decides which nested archives to look inside, by path.
    pub fn open(path: &Path, keys: &Keys, enter: &dyn Fn(&str) -> bool) -> Result<Self> {
        let file = File::open(path).with_context(|| format!("could not read {}", path.display()))?;
        let size = file.metadata()?.len();
        let name = path.file_name().context("not a file")?.to_string_lossy().to_lowercase();
        let mut v = Volume { source: Source::File(file), files: vec![], resources: vec![] };
        v.scan(0, size, &name, "", keys, enter).with_context(|| format!("could not open {}", path.display()))?;
        Ok(v)
    }

    /// An archive with empty lists, to read resources from known places.
    pub fn unlisted(path: &Path) -> Result<Self> {
        let file = File::open(path).with_context(|| format!("could not read {}", path.display()))?;
        Ok(Volume { source: Source::File(file), files: vec![], resources: vec![] })
    }

    /// An archive that is already in memory. `name` is the file name it was
    /// made for, because Rockstar's encryption depends on it.
    pub fn from_bytes(data: Vec<u8>, name: &str, keys: &Keys) -> Result<Self> {
        let size = data.len() as u64;
        let mut v = Volume { source: Source::Bytes(data), files: vec![], resources: vec![] };
        v.scan(0, size, &name.to_lowercase(), "", keys, &|_| false)?;
        Ok(v)
    }

    /// Gives back what [`Volume::from_bytes`] took.
    pub fn into_bytes(self) -> Option<Vec<u8>> {
        match self.source {
            Source::Bytes(data) => Some(data),
            Source::File(_) => None,
        }
    }

    fn scan(
        &mut self,
        base: u64,
        size: u64,
        name: &str,
        prefix: &str,
        keys: &Keys,
        enter: &dyn Fn(&str) -> bool,
    ) -> Result<()> {
        let head = self.read_at(base, 16)?;
        ensure!(u32_at(&head, 0) == MAGIC, "{name} is not a GTA V archive");
        let count = u32_at(&head, 4) as usize;
        let names_len = u32_at(&head, 8) as usize;
        ensure!(count <= MOST_ENTRIES && names_len < MAX_TABLE, "{name} has an impossible file list");
        let mut entries = self.read_at(base + 16, count * 16)?;
        let mut names = self.read_at(base + 16 + count as u64 * 16, names_len)?;
        let encryption = match u32_at(&head, 12) {
            0 | 0x4E45_504F => Encryption::None,
            0x0FFF_FFF9 => Encryption::Aes,
            0x0FEF_FFFF => Encryption::Ng,
            other => bail!("{name} has unknown encryption {other:#010X}"),
        };
        for table in [&mut entries, &mut names] {
            *table = match encryption {
                Encryption::None => continue,
                Encryption::Aes => decrypt_aes(table, &keys.game.aes_key),
                Encryption::Ng => decrypt_ng(table, &keys.game, name, size as u32),
            };
        }
        ensure!(count > 0 && u32_at(&entries, 4) == FOLDER_MARK, "{name} has an unreadable file list");

        let mut nested = Vec::new();
        let mut folders = vec![(0usize, prefix.to_string())];
        let mut listed = 0;
        while let Some((index, path)) = folders.pop() {
            let e = &entries[index * 16..index * 16 + 16];
            let (first, n) = (u32_at(e, 8) as usize, u32_at(e, 12) as usize);
            ensure!(first + n <= count, "{name} has a broken folder");
            // Every entry is in one folder. Lists that share entries or go
            // round in circles could go on until the memory is full.
            listed += n;
            ensure!(listed < count, "{name} lists its files more than once");
            for i in first..first + n {
                let e = &entries[i * 16..i * 16 + 16];
                let start = u16::from_le_bytes([e[0], e[1]]) as usize;
                let text = names.get(start..).context("broken name table")?;
                let end = text.iter().take(MOST_NAME + 1).position(|&b| b == 0).context("broken name table")?;
                let child = String::from_utf8_lossy(&text[..end]).to_lowercase();
                let full = format!("{path}{child}");
                ensure!(full.len() <= MOST_PATH, "{name} has folders that are too deep");
                if u32_at(e, 4) == FOLDER_MARK {
                    folders.push((i, full + "/"));
                    continue;
                }
                if e[7] & 0x80 != 0 {
                    let offset = base + (u24_at(e, 5) & 0x7F_FFFF) as u64 * 512;
                    let flags = [u32_at(e, 8), u32_at(e, 12)];
                    let place = Place { offset, stored: u24_at(e, 2) as u32, flags };
                    self.resources.push(ResourceFile { path: full, place });
                    continue;
                }
                let compressed = u24_at(e, 2) != 0;
                let size = u32_at(e, 8) as usize;
                let f = VolumeFile {
                    offset: base + u24_at(e, 5) as u64 * 512,
                    stored: if compressed { u24_at(e, 2) } else { size },
                    size,
                    compressed,
                    encryption: if u32_at(e, 12) == 1 { encryption } else { Encryption::None },
                    path: full,
                };
                if child.ends_with(".rpf") && !compressed && enter(&f.path) {
                    nested.push((f, child));
                } else {
                    self.files.push(f);
                }
            }
        }
        for (f, child) in nested {
            let prefix = format!("{}/", f.path);
            self.scan(f.offset, f.size as u64, &child, &prefix, keys, enter)?;
        }
        Ok(())
    }

    pub fn read(&self, f: &VolumeFile, keys: &Keys) -> Result<Vec<u8>> {
        ensure!(f.size <= MOST_BYTES, "{} is far too large", f.path);
        let mut data = self.read_at(f.offset, f.stored)?;
        data = match f.encryption {
            Encryption::None => data,
            Encryption::Aes => decrypt_aes(&data, &keys.game.aes_key),
            Encryption::Ng => decrypt_ng(&data, &keys.game, f.name(), f.size as u32),
        };
        if f.compressed {
            let mut out = Vec::with_capacity(f.size.min(MAX_TABLE));
            DeflateDecoder::new(&data[..])
                .take(f.size as u64 + 1)
                .read_to_end(&mut out)
                .with_context(|| format!("could not unpack {}", f.path))?;
            ensure!(out.len() == f.size, "{} unpacked to the wrong size", f.path);
            data = out;
        }
        Ok(data)
    }

    /// A resource as a file of its own: the `RSC7` header, then the bytes as
    /// they are stored, which are still packed.
    pub fn read_resource(&self, place: Place) -> Result<Vec<u8>> {
        let mut stored = place.stored;
        if stored == TOO_LARGE_TO_SAY {
            let head = self.read_at(place.offset, RESOURCE_HEADER)?;
            stored = u32::from_le_bytes([head[7], head[14], head[5], head[2]]);
        }
        let stored = stored as usize;
        ensure!((RESOURCE_HEADER..=MOST_BYTES).contains(&stored), "a resource has an impossible size");
        let mut data = self.read_at(place.offset, stored)?;
        // What is stored there can be anything. The list is what the game uses.
        let [system, graphics] = place.flags;
        let version = system >> 28 << 4 | graphics >> 28;
        for (word, to) in [RESOURCE_MAGIC, version, system, graphics].iter().zip(data.as_chunks_mut().0) {
            *to = word.to_le_bytes();
        }
        Ok(data)
    }

    fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>> {
        let end = offset.checked_add(len as u64).context("archive is cut short")?;
        let file = match &self.source {
            Source::File(file) => file,
            Source::Bytes(data) => {
                return Ok(data.get(offset as usize..end as usize).context("archive is cut short")?.to_vec());
            }
        };
        ensure!(end <= file.metadata()?.len(), "archive is cut short");
        let mut out = vec![0; len];
        let mut done = 0;
        while done < len {
            match read_part(file, &mut out[done..], offset + done as u64)? {
                0 => bail!("archive is cut short"),
                n => done += n,
            }
        }
        Ok(out)
    }
}

/// Reads from a place in a file without moving a shared position, so several
/// threads can read one archive at once.
fn read_part(file: &File, out: &mut [u8], at: u64) -> std::io::Result<usize> {
    #[cfg(windows)]
    return std::os::windows::fs::FileExt::seek_read(file, out, at);
    #[cfg(unix)]
    return std::os::unix::fs::FileExt::read_at(file, out, at);
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER: u32 = 0;

    /// An archive that is not encrypted, from entries of a folder (its first
    /// entry and how many) or a file (`stored` bytes that say they become `size`).
    fn archive(entries: &[(u32, u32, u32)], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for word in [MAGIC, entries.len() as u32, 16, 0] {
            out.extend(word.to_le_bytes());
        }
        for &(stored, a, b) in entries {
            if stored == FOLDER {
                [0, FOLDER_MARK, a, b].iter().for_each(|w| out.extend(w.to_le_bytes()));
            } else {
                // The name at 2, and the contents in the second block.
                out.extend([2, 0]);
                out.extend(&stored.to_le_bytes()[..3]);
                out.extend([1, 0, 0]);
                out.extend(a.to_le_bytes());
                out.extend(b.to_le_bytes());
            }
        }
        out.extend(b"\0\0a.awc\0\0\0\0\0\0\0\0\0");
        out.resize(512, 0);
        out.extend(data);
        out
    }

    fn open(data: Vec<u8>) -> Result<Volume> {
        Volume::from_bytes(data, "RESIDENT.rpf", &Keys::none())
    }

    #[test]
    fn a_file_cannot_unpack_to_more_than_it_says_or_than_is_allowed() {
        use std::io::Write;
        let mut packed = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
        packed.write_all(&[7; 5000]).unwrap();
        let packed = packed.finish().unwrap();
        let read = |size: u32| {
            let volume = open(archive(&[(FOLDER, 1, 1), (packed.len() as u32, size, 0)], &packed)).unwrap();
            assert_eq!((volume.files[0].name(), volume.files[0].size()), ("a.awc", size as usize));
            volume.read(&volume.files[0], &Keys::none())
        };
        assert_eq!(read(5000).unwrap(), [7; 5000]);
        assert!(read(4999).unwrap_err().to_string().contains("wrong size"));
        assert!(read(u32::MAX).unwrap_err().to_string().contains("too large"));
    }

    #[test]
    fn resources_are_listed_apart_and_read_with_their_header() {
        let (system, graphics) = (0xA002_0000u32, 0x5000_0010u32);
        let resource = |stored: u32, data: &[u8]| {
            let mut all = archive(&[(FOLDER, 1, 2), (3, 3, 0), (stored, system, graphics)], data);
            all[16 + 2 * 16 + 7] = 0x80;
            open(all).unwrap()
        };
        let mut data = vec![0; 16];
        data.extend(b"packed");
        let mut whole = Vec::new();
        [RESOURCE_MAGIC, 165, system, graphics].iter().for_each(|w| whole.extend(w.to_le_bytes()));
        whole.extend(b"packed");

        let volume = resource(22, &data);
        assert_eq!((volume.files.len(), volume.resources.len(), volume.resources[0].name()), (1, 1, "a.awc"));
        assert_eq!(volume.read_resource(volume.resources[0].place).unwrap(), whole);

        // The list has no room for a larger size, so the resource says it.
        (data[7], data[14]) = (22, 0);
        let volume = resource(TOO_LARGE_TO_SAY, &data);
        assert_eq!(volume.read_resource(volume.resources[0].place).unwrap(), whole);
        data[2] = 0x7F;
        let volume = resource(TOO_LARGE_TO_SAY, &data);
        assert!(volume.read_resource(volume.resources[0].place).unwrap_err().to_string().contains("impossible size"));

        let refused = |place| volume.read_resource(place).unwrap_err().to_string();
        let place = volume.resources[0].place;
        assert!(refused(Place { stored: 5000, ..place }).contains("cut short"));
        assert!(refused(Place { stored: 15, ..place }).contains("impossible size"));
        assert!(refused(Place { offset: u64::MAX, stored: 22, ..place }).contains("cut short"));
    }

    #[test]
    fn a_file_list_cannot_repeat_itself() {
        let refused = |entries: &[(u32, u32, u32)]| open(archive(entries, &[])).err().map(|e| e.to_string());
        assert_eq!(refused(&[(FOLDER, 1, 2), (FOLDER, 3, 1), (9, 9, 0), (9, 9, 0)]), None);
        // Two folders with the same files, and a folder inside itself.
        let twice = refused(&[(FOLDER, 1, 2), (FOLDER, 3, 1), (FOLDER, 3, 1), (9, 9, 0)]);
        assert!(twice.unwrap().contains("more than once"));
        assert!(refused(&[(FOLDER, 0, 1)]).unwrap().contains("more than once"));
        let mut long = archive(&[(FOLDER, 1, 0)], &[]);
        long[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(open(long).err().unwrap().to_string().contains("impossible"));
    }
}
