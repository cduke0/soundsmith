//! What goes to the screen: a short JSON text and one block of numbers.
//!
//! ```text
//! "SPM1"  length of the text (u32)  the text, padded with spaces to a multiple of 16 in total  the block
//! ```
//!
//! Places in the block are counted from its start, and everything in it starts
//! at a multiple of 4. Numbers are little-endian.
//!
//! The text is a [`Model`] or a [`Scene`]. Fields that do not apply are `null`,
//! they are never left out. Everything stays as the game has it: metres, z is
//! up, a gun points along +x, triangles are counter-clockwise from the front,
//! and v = 0 is the first row of a texture. Turn nothing over when uploading.
//!
//! # Colours
//!
//! - `diffuse` is sRGB, the other textures are not.
//! - `normal` has x in red and y in green, z follows from those. `bumpiness`
//!   scales x and y.
//! - `specular`: how strongly it shines is the sum of the red, green and blue
//!   of the texture times `specular_mask`, times `specular_intensity`. The alpha
//!   times `specular_falloff` is the exponent, larger is sharper.
//! - `color0` red and green are baked light (indoors and outdoors), not paint.
//! - A material with a `tint` has its colour multiplied by one pixel of a small
//!   texture. It must be read without smoothing and without smaller sizes. The
//!   row is the tint the player picked, 0 to `rows` - 1. The column depends on
//!   `by`:
//!   - `diffuse_alpha`: `round(alpha of diffuse * 255) - 32`, counted round when
//!     it is outside `columns`. The alpha is then not see-through.
//!   - `color0_blue` or `color1_blue`: that byte of the corner.
//!
//!   The pixel is sRGB.

use serde::Serialize;

const MAGIC: &[u8; 4] = b"SPM1";

/// One model with everything it needs.
#[derive(Serialize)]
pub struct Model {
    #[serde(flatten)]
    pub body: Body,
    #[serde(flatten)]
    pub looks: Looks,
}

/// Many models that share their textures and materials.
#[derive(Serialize)]
pub struct Scene {
    pub models: Vec<Body>,
    /// Models that could not be read, with the reason.
    pub failed: Vec<Failed>,
    #[serde(flatten)]
    pub looks: Looks,
}

#[derive(Serialize)]
pub struct Failed {
    pub name: String,
    pub error: String,
}

#[derive(Serialize)]
pub struct Body {
    pub name: String,
    /// A parent always comes before its children. Empty for most props.
    pub bones: Vec<Bone>,
    pub meshes: Vec<Mesh>,
    pub lights: Vec<Light>,
}

#[derive(Default, Serialize)]
pub struct Looks {
    pub textures: Vec<Texture>,
    pub materials: Vec<Material>,
    /// Names of textures that the model asks for and that were not found.
    pub missing: Vec<String>,
}

/// Where it is, seen from its parent.
#[derive(Clone, Serialize)]
pub struct Bone {
    pub name: String,
    /// What animations call it.
    pub tag: u16,
    pub parent: Option<usize>,
    pub position: [f32; 3],
    /// x y z w
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

#[derive(Serialize)]
pub struct Texture {
    pub name: String,
    /// Of the first level that is here.
    pub width: usize,
    pub height: usize,
    /// `bc1` to `bc5`, `bc7` or `rgba8`.
    pub format: crate::texture::Format,
    /// Place and length of each level. Each is half as wide and high as the one
    /// before. They can stop before 1 x 1.
    pub levels: Vec<[usize; 2]>,
}

#[derive(Clone, PartialEq, Serialize)]
pub struct Material {
    /// Its name in the game, or its hash in hexadecimal when that is not known.
    pub shader: String,
    pub alpha: Alpha,
    /// Places in `textures`.
    pub diffuse: Option<usize>,
    pub normal: Option<usize>,
    pub specular: Option<usize>,
    /// Fine bumps on top of `normal`, x in red and y in green, repeated
    /// `detail_scale` times.
    pub detail: Option<usize>,
    /// What a mirror-like surface shows.
    pub environment: Option<usize>,
    /// Ground of four materials. `diffuse` and `normal` are then the first.
    pub layers: Option<Layers>,
    pub tint: Option<Tint>,
    pub bumpiness: Option<f32>,
    pub specular_intensity: Option<f32>,
    pub specular_falloff: Option<f32>,
    pub specular_mask: Option<[f32; 3]>,
    /// 1 shines the same from every side, less shines more at the edges.
    pub fresnel: Option<f32>,
    /// How much it glows with the colour of `diffuse`. `null` when it does not.
    pub emissive: Option<f32>,
    pub reflective: Option<f32>,
    pub detail_strength: Option<[f32; 2]>,
    pub detail_scale: Option<[f32; 2]>,
    /// Dirt uses one part of `diffuse` as its strength: red, green, blue, alpha.
    pub dirt_mask: Option<[f32; 4]>,
}

/// The textures of layered ground, places in `textures`.
#[derive(Clone, PartialEq, Serialize)]
pub struct Layers {
    pub diffuse: [Option<usize>; 4],
    pub normal: [Option<usize>; 4],
    /// Says with its green and blue which layer is where, read at `uv2`. Most
    /// interiors have none and only use green and blue of `color1`.
    pub lookup: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Alpha {
    Opaque,
    /// Holes where the alpha of `diffuse` is low.
    Cutout,
    Blend,
    /// Lies on top of another surface. Draw it after that one, without writing
    /// depth and a little closer.
    Decal,
    Glass,
}

#[derive(Clone, PartialEq, Serialize)]
pub struct Tint {
    /// Place in `textures`.
    pub texture: usize,
    pub by: TintBy,
    pub columns: usize,
    pub rows: usize,
    /// What the model itself asks for, 0 in nearly all of them.
    pub row: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TintBy {
    DiffuseAlpha,
    #[serde(rename = "color0_blue")]
    Color0Blue,
    #[serde(rename = "color1_blue")]
    Color1Blue,
}

/// Triangles with one material. The places are of lists with an entry for each
/// of the `corners`.
#[derive(Serialize)]
pub struct Mesh {
    /// Place in `materials`.
    pub material: usize,
    /// The bone it hangs on. Its corners are then seen from that bone. `null`
    /// when it is skinned or the model has no bones.
    pub bone: Option<usize>,
    pub skinned: bool,
    /// Which part of a ped, like `uppr_000_u`.
    pub part: Option<String>,
    pub corners: usize,
    /// Lowest and highest corner.
    pub bounds: [[f32; 3]; 2],
    /// f32 x 3
    pub position: usize,
    /// f32 x 3
    pub normal: Option<usize>,
    /// f32 x 4
    pub tangent: Option<usize>,
    /// f32 x 2
    pub uv: Option<usize>,
    pub uv2: Option<usize>,
    /// u8 x 4, where 255 is 1.0
    pub color0: Option<usize>,
    pub color1: Option<usize>,
    /// u16 x 4, places in `bones`
    pub joints: Option<usize>,
    /// u8 x 4, where 255 is 1.0
    pub weights: Option<usize>,
    pub triangles: Triangles,
}

#[derive(Serialize)]
pub struct Triangles {
    pub at: usize,
    /// How many numbers, three for each triangle. They are u16.
    pub count: usize,
}

#[derive(Serialize)]
pub struct Light {
    pub kind: LightKind,
    /// Seen from `bone`, or from the model when that is `null`.
    pub bone: Option<usize>,
    pub position: [f32; 3],
    /// Where a spot shines.
    pub direction: [f32; 3],
    /// sRGB, 0 to 1
    pub color: [f32; 3],
    pub intensity: f32,
    /// Metres until it is gone.
    pub range: f32,
    pub range_exponent: f32,
    /// Degrees from the middle to the edge of the cone.
    pub inner_angle: f32,
    pub outer_angle: f32,
    /// Length of a capsule.
    pub length: f32,
    /// As the game numbers them, such as whether it casts shadows.
    pub flags: u32,
    /// A bit for each hour of the day that it is on.
    pub hours: u32,
    pub corona_size: f32,
    pub corona_intensity: f32,
    pub flashiness: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LightKind {
    Point,
    Spot,
    Capsule,
}

#[derive(Default)]
pub struct Packed {
    pub block: Vec<u8>,
}

impl Packed {
    /// Adds bytes and gives their place.
    pub fn add(&mut self, bytes: &[u8]) -> usize {
        self.block.resize(self.block.len().next_multiple_of(4), 0);
        let at = self.block.len();
        self.block.extend_from_slice(bytes);
        at
    }

    pub fn floats(&mut self, values: impl IntoIterator<Item = f32>) -> usize {
        let at = self.add(&[]);
        values.into_iter().for_each(|v| self.block.extend(v.to_le_bytes()));
        at
    }

    pub fn numbers(&mut self, values: impl IntoIterator<Item = u16>) -> usize {
        let at = self.add(&[]);
        values.into_iter().for_each(|v| self.block.extend(v.to_le_bytes()));
        at
    }

    pub fn bytes(&mut self, values: impl IntoIterator<Item = u8>) -> usize {
        let at = self.add(&[]);
        self.block.extend(values);
        at
    }

    pub fn finish(self, text: &impl Serialize) -> serde_json::Result<Vec<u8>> {
        let mut text = serde_json::to_vec(text)?;
        text.resize((text.len() + 8).next_multiple_of(16) - 8, b' ');
        let mut out = Vec::with_capacity(8 + text.len() + self.block.len());
        out.extend(MAGIC);
        out.extend((text.len() as u32).to_le_bytes());
        out.extend(text);
        out.extend(self.block);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_starts_at_a_multiple_of_4() {
        for text in ["", "a", "ab", "abc", "abcdefghijklm"] {
            let mut packed = Packed::default();
            assert_eq!((packed.bytes([1, 2, 3]), packed.floats([1.0]), packed.numbers([7])), (0, 4, 8));
            let out = packed.finish(&text).unwrap();
            let length = u32::from_le_bytes(out[4..8].try_into().unwrap()) as usize;
            assert_eq!((&out[..4], (8 + length) % 16), (&MAGIC[..], 0));
            assert_eq!(serde_json::from_slice::<String>(&out[8..8 + length]).unwrap(), text);
            assert_eq!(out[8 + length..], [1, 2, 3, 0, 0, 0, 0x80, 0x3F, 7, 0]);
        }
    }
}
