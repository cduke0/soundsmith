//! Textures as the game keeps them, ready for the graphics card.

use crate::resource::{Fields, View};
use anyhow::Result;
use rage_formats::TextureFormat;
use std::borrow::Cow;

const TEXTURE: usize = 0x90;

/// How the pixels are packed. The names are what the screen gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Bc1,
    Bc2,
    Bc3,
    Bc4,
    Bc5,
    Bc7,
    Rgba8,
}

#[derive(Clone, Debug)]
pub struct Texture<'a> {
    pub name: String,
    pub width: usize,
    pub height: usize,
    kind: TextureFormat,
    levels: usize,
    /// Every size of it, the largest first.
    pub pixels: &'a [u8],
}

/// One size of a texture.
pub struct Level<'a> {
    pub width: usize,
    pub height: usize,
    pub pixels: Cow<'a, [u8]>,
}

/// The textures of a dictionary. Damaged ones are left out, because a model
/// without one of its textures is better than no model.
pub fn read<'a>(view: &View<'a>, dictionary: u64) -> Result<Vec<Texture<'a>>> {
    let Some(head) = view.maybe(dictionary, 0x40)? else { return Ok(vec![]) };
    let places = view.addresses(head.address(0x30), head.u16(0x38) as usize)?;
    Ok(places.into_iter().filter_map(|at| texture(view, view.bytes(at, TEXTURE).ok()?)).collect())
}

fn texture<'a>(view: &View<'a>, head: Fields) -> Option<Texture<'a>> {
    let (width, height) = (head.u16(0x50) as usize, head.u16(0x52) as usize);
    let kind = TextureFormat::from_u32(head.u32(0x58));
    let levels = usable_levels(kind, width, height, head.u8(0x5D) as usize)?;
    let size = (0..levels).map(|n| level_size(kind, width >> n, height >> n)).sum();
    let pixels = view.bytes(head.address(0x70), size).ok()?.0;
    Some(Texture { name: view.text(head.address(0x28)), width, height, kind, levels, pixels })
}

/// The game counts every level as a quarter of the one before. That is too
/// little for the last few, which are smaller than a block, so those are left
/// out. A graphics card does not need them.
fn usable_levels(kind: TextureFormat, width: usize, height: usize, levels: usize) -> Option<usize> {
    let least = if kind.is_block_compressed() { 4 } else { 1 };
    let fits = |n: &usize| (width >> n) >= least && (height >> n) >= least;
    let all = (0..levels.max(1)).take_while(fits).count();
    (all > 0 && kind != TextureFormat::Unknown).then_some(all)
}

fn level_size(kind: TextureFormat, width: usize, height: usize) -> usize {
    rage_formats::level_size(kind, width as u16, height as u16)
}

impl<'a> Texture<'a> {
    pub fn format(&self) -> Format {
        match self.kind {
            TextureFormat::DXT1 => Format::Bc1,
            TextureFormat::DXT3 => Format::Bc2,
            TextureFormat::DXT5 => Format::Bc3,
            TextureFormat::ATI1 => Format::Bc4,
            TextureFormat::ATI2 => Format::Bc5,
            TextureFormat::BC7 => Format::Bc7,
            _ => Format::Rgba8,
        }
    }

    /// Its sizes from the first that is not larger than `largest`. The smallest
    /// is always there.
    pub fn levels(&self, largest: usize) -> impl Iterator<Item = Level<'a>> + '_ {
        let mut at = 0;
        let all = (0..self.levels).map(move |n| {
            let (width, height) = (self.width >> n, self.height >> n);
            let from = at;
            at += level_size(self.kind, width, height);
            (n, Level { width, height, pixels: self.as_rgba(&self.pixels[from..at]) })
        });
        all.filter(move |(n, l)| l.width.max(l.height) <= largest || n + 1 == self.levels).map(|(_, l)| l)
    }

    /// Simple pixels in the order the screen wants. The game has them in the
    /// order of old versions of Direct3D.
    fn as_rgba(&self, pixels: &'a [u8]) -> Cow<'a, [u8]> {
        let each = |size: usize, turn: &dyn Fn(&[u8]) -> [u8; 4]| pixels.chunks_exact(size).flat_map(turn).collect();
        match self.kind {
            TextureFormat::A8R8G8B8 => each(4, &|p| [p[2], p[1], p[0], p[3]]),
            TextureFormat::X8R8G8B8 => each(4, &|p| [p[2], p[1], p[0], 255]),
            TextureFormat::A1R5G5B5 => each(2, &|p| {
                let word = u16::from_le_bytes([p[0], p[1]]) as u32;
                let part = |shift: u32| ((word >> shift & 31) * 255 / 31) as u8;
                [part(10), part(5), part(0), if word >> 15 == 1 { 255 } else { 0 }]
            }),
            TextureFormat::A8 => each(1, &|p| [0, 0, 0, p[0]]),
            TextureFormat::L8 => each(1, &|p| [p[0], p[0], p[0], 255]),
            _ => Cow::Borrowed(pixels),
        }
    }
}
