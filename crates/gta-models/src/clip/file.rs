//! The outside of a `.ycd`: unpacking it and following its pointers.

use anyhow::{bail, ensure, Context, Result};
use flate2::read::DeflateDecoder;
use std::io::Read;

const MAGIC: &[u8; 4] = b"RSC7";
const HEADER: usize = 16;
/// The version of clip dictionaries on PC. The game also carries a few left over
/// from the consoles, with another version and packed another way.
const VERSION: u32 = 46;
/// The largest one in the game is 31 MB unpacked.
const MAX_UNPACKED: usize = 128 << 20;

/// An unpacked file. Places are counted from its start.
pub struct File {
    data: Vec<u8>,
    /// Where the graphics part starts.
    system: usize,
}

/// The size of one part of the file, which its header gives as a page size and
/// how many pages there are of each multiple of it.
fn part_size(flags: u32) -> usize {
    let field = |from: u32, bits: u32| (flags >> from & ((1 << bits) - 1)) as usize;
    let pages = field(4, 1) * 256
        + field(5, 2) * 128
        + field(7, 4) * 64
        + field(11, 6) * 32
        + field(17, 7) * 16
        + field(24, 1) * 8
        + field(25, 1) * 4
        + field(26, 1) * 2
        + field(27, 1);
    pages * (0x200 << field(0, 4))
}

impl File {
    pub fn open(stored: &[u8]) -> Result<Self> {
        ensure!(stored.len() > HEADER && &stored[..4] == MAGIC, "not a GTA V animation file");
        let field = |at: usize| u32::from_le_bytes(stored[at..at + 4].try_into().unwrap());
        ensure!(field(4) == VERSION, "this kind of animation file (version {}) is not supported", field(4));
        let system = part_size(field(8));
        let size = system + part_size(field(12));
        ensure!(size <= MAX_UNPACKED, "animation file is too big");

        let mut data = Vec::new();
        let unpacked = DeflateDecoder::new(&stored[HEADER..]).take(size as u64).read_to_end(&mut data);
        unpacked.context("animation file is damaged")?;
        // The unpacker does not complain when its input just stops.
        ensure!(data.len() == size, "animation file is cut short");
        Ok(File { data, system })
    }

    pub fn bytes(&self, at: usize, len: usize) -> Result<&[u8]> {
        let end = at.checked_add(len).context("animation file points outside itself")?;
        self.data.get(at..end).context("animation file points outside itself")
    }

    fn array<const N: usize>(&self, at: usize) -> Result<[u8; N]> {
        Ok(self.bytes(at, N)?.try_into().unwrap())
    }

    pub fn u8(&self, at: usize) -> Result<u8> {
        Ok(self.array::<1>(at)?[0])
    }

    pub fn u16(&self, at: usize) -> Result<usize> {
        Ok(u16::from_le_bytes(self.array(at)?) as usize)
    }

    pub fn u32(&self, at: usize) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array(at)?))
    }

    pub fn f32(&self, at: usize) -> Result<f32> {
        let v = f32::from_le_bytes(self.array(at)?);
        ensure!(v.is_finite(), "animation file has an impossible number");
        Ok(v)
    }

    /// Where the pointer at `at` leads. `None` for an empty one.
    pub fn follow(&self, at: usize) -> Result<Option<usize>> {
        let pointer = u64::from_le_bytes(self.array(at)?);
        let offset = (pointer & 0xFFF_FFFF) as usize;
        match pointer >> 28 {
            _ if pointer == 0 => Ok(None),
            5 => Ok(Some(offset)),
            6 => Ok(Some(self.system + offset)),
            _ => bail!("animation file has a bad pointer"),
        }
    }

    pub fn must_follow(&self, at: usize) -> Result<usize> {
        self.follow(at)?.context("animation file lacks something it should have")
    }

    /// A list is a pointer and a count. Gives the place of the first item and
    /// how many there are.
    pub fn list(&self, at: usize) -> Result<(usize, usize)> {
        match self.u16(at + 8)? {
            0 => Ok((0, 0)),
            count => Ok((self.must_follow(at)?, count)),
        }
    }

    /// A list of pointers, followed.
    pub fn pointers(&self, at: usize) -> Result<Vec<usize>> {
        let (first, count) = self.list(at)?;
        (0..count).map(|i| self.must_follow(first + i * 8)).collect()
    }

    pub fn text(&self, at: usize, len: usize) -> Result<String> {
        Ok(String::from_utf8_lossy(self.bytes(at, len)?).into_owned())
    }

    /// Everything in a hash map: a row of chains, each entry with a hash, a
    /// pointer to the thing itself and one to the next entry.
    pub fn map(&self, rows: usize, row_count: usize, count: usize) -> Result<Vec<usize>> {
        let mut found = Vec::new();
        for row in 0..row_count {
            let mut entry = self.follow(rows + row * 8)?;
            while let Some(at) = entry {
                // A chain in a broken file can run in a circle.
                ensure!(found.len() < count, "animation file has a broken index");
                found.push(self.must_follow(at + 8)?);
                entry = self.follow(at + 16)?;
            }
        }
        ensure!(found.len() == count, "animation file has a broken index");
        Ok(found)
    }
}

/// How much may still be read. The parts of a broken file can all lead to the same
/// data, so without this a small file could ask for any amount of memory.
pub struct Budget(pub usize);

impl Budget {
    pub fn spend(&mut self, amount: usize) -> Result<()> {
        self.0 = self.0.checked_sub(amount).context("animation file has too much in it to read at once")?;
        Ok(())
    }
}
