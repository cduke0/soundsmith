//! Reads the fields of corners, which the game packs in several ways.

use crate::drawable::Corners;
use anyhow::{ensure, Result};

/// What a corner can have, by the bit that says it is there.
#[derive(Clone, Copy)]
#[repr(usize)]
pub enum Field {
    Position = 0,
    Weights = 1,
    Joints = 2,
    Normal = 3,
    Color0 = 4,
    Color1 = 5,
    Uv = 6,
    Uv2 = 7,
    Tangent = 14,
}

/// How a field is stored. The numbers are the game's.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Halves(usize),
    Floats(usize),
    Bytes,
    SignedBytes,
}

impl Kind {
    fn new(number: u64) -> Option<Self> {
        Some(match number {
            1 => Kind::Halves(2),
            2 => Kind::Floats(1),
            3 => Kind::Halves(4),
            5 => Kind::Floats(2),
            6 => Kind::Floats(3),
            7 => Kind::Floats(4),
            8 | 9 => Kind::Bytes,
            10 => Kind::SignedBytes,
            _ => return None,
        })
    }

    fn size(self) -> usize {
        match self {
            Kind::Halves(n) => n * 2,
            Kind::Floats(n) => n * 4,
            Kind::Bytes | Kind::SignedBytes => 4,
        }
    }
}

/// Where each field is in a corner.
pub struct Reader<'a> {
    corners: Corners<'a>,
    fields: [Option<(usize, Kind)>; 16],
}

impl<'a> Reader<'a> {
    pub fn new(corners: Corners<'a>) -> Result<Self> {
        let mut fields = [None; 16];
        let mut at = 0;
        for (i, field) in fields.iter_mut().enumerate().filter(|(i, _)| corners.kinds >> i & 1 == 1) {
            if let Some(kind) = Kind::new(corners.types >> (i * 4) & 15) {
                *field = Some((at, kind));
                at += kind.size();
            }
        }
        ensure!(at <= corners.stride, "the model has corners that do not fit");
        Ok(Reader { corners, fields })
    }

    fn each(&self, field: Field) -> Option<(Kind, impl Iterator<Item = &'a [u8]>)> {
        let (at, kind) = self.fields[field as usize]?;
        let data = self.corners.data.chunks_exact(self.corners.stride);
        Some((kind, data.map(move |c| &c[at..at + kind.size()])))
    }

    /// Numbers that are missing are 0.
    pub fn floats<const N: usize>(&self, field: Field) -> Option<impl Iterator<Item = [f32; N]> + 'a> {
        let (kind, each) = self.each(field)?;
        Some(each.map(move |bytes| {
            let number = |i: usize| match kind {
                Kind::Floats(n) if i < n => f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()),
                Kind::Halves(n) if i < n => half(u16::from_le_bytes([bytes[i * 2], bytes[i * 2 + 1]])),
                Kind::SignedBytes => (bytes[i] as i8 as f32 / 127.0).max(-1.0),
                Kind::Bytes => bytes[i] as f32 / 255.0,
                _ => 0.0,
            };
            std::array::from_fn(number)
        }))
    }

    /// `None` when the field is stored in another way.
    pub fn bytes(&self, field: Field) -> Option<impl Iterator<Item = [u8; 4]> + 'a> {
        let (kind, each) = self.each(field)?;
        (kind == Kind::Bytes).then(|| each.map(|b| [b[0], b[1], b[2], b[3]]))
    }
}

/// A number of two bytes: a sign, five bits for the power and ten for the rest.
fn half(bits: u16) -> f32 {
    let sign = if bits >> 15 == 1 { -1.0 } else { 1.0 };
    let (power, rest) = ((bits >> 10 & 31) as i32, (bits & 1023) as f32);
    sign * match power {
        0 => rest * 2f32.powi(-24),
        31 => 0.0, // Endless or not a number. Nothing can be drawn there.
        _ => (1.0 + rest / 1024.0) * 2f32.powi(power - 15),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_are_right() {
        for (bits, number) in
            [(0x3C00, 1.0), (0xC000, -2.0), (0x3800, 0.5), (0x0001, 5.960_464_5e-8), (0x7BFF, 65504.0)]
        {
            assert_eq!(half(bits), number);
        }
    }

    #[test]
    fn fields_follow_each_other() {
        // A position, a color and a UV of two halves.
        let mut data = Vec::new();
        [1.0f32, 2.0, 3.0].iter().for_each(|v| data.extend(v.to_le_bytes()));
        data.extend([1, 2, 3, 4, 0x00, 0x3C, 0x00, 0xC0]);
        let corners = Corners { data: &data, count: 1, stride: 20, kinds: 0b101_0001, types: 0x109_0006 };
        let reader = Reader::new(corners).unwrap();
        assert_eq!(reader.floats::<3>(Field::Position).unwrap().next(), Some([1.0, 2.0, 3.0]));
        assert_eq!(reader.bytes(Field::Color0).unwrap().next(), Some([1, 2, 3, 4]));
        assert_eq!(reader.floats::<2>(Field::Uv).unwrap().next(), Some([1.0, -2.0]));
        assert!(reader.floats::<3>(Field::Normal).is_none() && reader.bytes(Field::Position).is_none());
        assert!(Reader::new(Corners { stride: 16, ..corners }).is_err());
    }
}
