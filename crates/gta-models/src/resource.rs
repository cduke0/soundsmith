//! Opens a resource (`RSC7`): the two parts it has in memory, and safe ways to
//! follow the addresses in them.

use anyhow::{ensure, Context, Result};
use flate2::read::DeflateDecoder;
use rage_formats::resource::{f32_le, u16_le, u32_le, u64_le, ResReader};
use rage_formats::resource_size_from_flags;
use std::io::Read;

const MAGIC: &[u8] = b"RSC7";
const HEADER: usize = 16;
/// The largest texture dictionaries of the game take about 90 MB.
const MOST_BYTES: usize = 256 << 20;

/// A list in memory: an address, how many are used, and room for how many.
const LIST: usize = 16;

pub struct Resource {
    data: Vec<u8>,
    /// Where the second part starts, which holds pixels and corners.
    system: usize,
}

impl Resource {
    pub fn open(file: &[u8]) -> Result<Self> {
        ensure!(file.len() >= HEADER && file.starts_with(MAGIC), "this is not a model or texture file of GTA V");
        let system = resource_size_from_flags(u32_le(file, 8));
        let all = system + resource_size_from_flags(u32_le(file, 12));
        ensure!(system > 0 && all <= MOST_BYTES, "the file has an impossible size");
        // A lie about the size only costs what is really unpacked.
        let mut data = Vec::with_capacity(all.min(file.len().saturating_mul(8)));
        let unpacked = DeflateDecoder::new(&file[HEADER..]).take(all as u64).read_to_end(&mut data);
        unpacked.context("the file is damaged")?;
        ensure!(data.len() >= system, "the file is cut short");
        Ok(Resource { data, system })
    }

    #[cfg(test)]
    pub fn of(data: Vec<u8>) -> Self {
        Resource { data, system: 0 }
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn view(&self) -> View<'_> {
        let (system, graphics) = self.data.split_at(self.system);
        View(ResReader { system, graphics })
    }
}

/// Checks a file before it goes to a parser that unpacks without a limit.
pub fn checked(file: &[u8]) -> Result<&[u8]> {
    Resource::open(file).map(|_| file)
}

/// Every read is checked, so a damaged file gives an error.
pub struct View<'a>(ResReader<'a>);

impl<'a> View<'a> {
    pub fn bytes(&self, at: u64, len: usize) -> Result<Fields<'a>> {
        self.0.resolve(at, len).map(Fields).context("the file points outside itself")
    }

    /// `None` for an empty address.
    pub fn maybe(&self, at: u64, len: usize) -> Result<Option<Fields<'a>>> {
        if at == 0 {
            return Ok(None);
        }
        self.bytes(at, len).map(Some)
    }

    /// Empty when there is no text there.
    pub fn text(&self, at: u64) -> String {
        self.0.string_at(at).unwrap_or_default()
    }

    /// `count` items of `size` bytes each.
    pub fn items(&self, at: u64, count: usize, size: usize) -> Result<impl Iterator<Item = Fields<'a>>> {
        let all = if count == 0 { &[][..] } else { self.bytes(at, count * size)?.0 };
        Ok(all.chunks_exact(size).map(Fields))
    }

    pub fn addresses(&self, at: u64, count: usize) -> Result<Vec<u64>> {
        Ok(self.items(at, count, 8)?.map(|f| f.address(0)).filter(|a| *a != 0).collect())
    }

    /// The addresses in a list whose own head is at `at`.
    pub fn list(&self, at: u64) -> Result<Vec<u64>> {
        match self.maybe(at, LIST)? {
            Some(head) => self.addresses(head.address(0), head.u16(8) as usize),
            None => Ok(vec![]),
        }
    }
}

/// Bytes that were checked to be there. Asking for a place past their end is a
/// mistake in this code, not in the file.
#[derive(Clone, Copy)]
pub struct Fields<'a>(pub &'a [u8]);

impl Fields<'_> {
    pub fn u8(&self, at: usize) -> u8 {
        self.0[at]
    }
    pub fn u16(&self, at: usize) -> u16 {
        u16_le(self.0, at)
    }
    pub fn u32(&self, at: usize) -> u32 {
        u32_le(self.0, at)
    }
    pub fn address(&self, at: usize) -> u64 {
        u64_le(self.0, at)
    }
    pub fn f32(&self, at: usize) -> f32 {
        f32_le(self.0, at)
    }
    pub fn floats<const N: usize>(&self, at: usize) -> [f32; N] {
        std::array::from_fn(|i| self.f32(at + i * 4))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use rage_formats::build_rsc7;

    #[test]
    fn opens_only_what_fits() {
        let file = build_rsc7(165, &[7; 600], &[9; 100]);
        let open = Resource::open(&file).unwrap();
        assert_eq!(open.view().bytes(0x5000_0000, 600).unwrap().0, [7; 600]);
        assert_eq!(open.view().bytes(0x6000_0000, 100).unwrap().0, [9; 100]);
        assert!(open.view().bytes(0x5000_0000, 5000).is_err());
        assert!(open.view().bytes(12, 4).is_err());

        let refused = |file: &[u8]| Resource::open(file).err().unwrap().to_string();
        assert!(refused(b"RSC7").contains("not a model"));
        let mut huge = file.clone();
        huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(refused(&huge).contains("impossible"));
        assert!(refused(&file[..20]).contains("cut short") || refused(&file[..20]).contains("damaged"));
        // Says it is larger than what is in it.
        let mut empty = file;
        empty[8..12].copy_from_slice(&0x0008_0000u32.to_le_bytes());
        assert!(refused(&empty).contains("cut short"));
    }
}
