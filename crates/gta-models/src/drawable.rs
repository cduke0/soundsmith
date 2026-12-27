//! Models as the game keeps them: shapes for each distance, what they are
//! painted with, and the bones they hang on.
//!
//! `rage-formats` reads these too, but leaves out the bones of a shape, the
//! skeleton and the lights, so the structures are followed here.

use crate::resource::{Fields, View};
use crate::texture::{self, Texture};
use anyhow::{ensure, Context, Result};
use rage_formats::blocks::light::Light;
use rage_formats::blocks::Pod;
use rage_formats::rage_joaat;

/// Where the first structure of a file is.
pub const START: u64 = 0x5000_0000;
/// Far more than any model of the game has. Lists in a damaged file can name
/// the same shape again and again.
const MOST_SHAPES: usize = 4096;
/// Sizes of the structures.
const DRAWABLE: usize = 0xB8;
const FRAGMENT: usize = 0x120;
const LIGHT: usize = 168;

/// The levels of detail, best first.
pub const LEVELS: [&str; 4] = ["high", "medium", "low", "verylow"];

#[derive(Default)]
pub struct Drawable<'a> {
    /// Textures that travel with the model.
    pub textures: Vec<Texture<'a>>,
    pub shaders: Vec<Shader>,
    pub bones: Vec<Bone>,
    /// For each of [`LEVELS`].
    pub levels: [Vec<Part<'a>>; 4],
    pub lights: Vec<Light>,
}

/// Shapes that hang on one bone, or bend with many.
pub struct Part<'a> {
    pub bone: usize,
    pub skinned: bool,
    pub shapes: Vec<Shape<'a>>,
}

pub struct Shape<'a> {
    pub shader: usize,
    pub corners: Corners<'a>,
    /// Three numbers of two bytes for each triangle.
    pub triangles: &'a [u8],
    /// What the bone numbers of the corners stand for. Empty when they are
    /// bones already.
    pub bones: Vec<u16>,
}

/// Corners, each with the same fields in the same order.
#[derive(Clone, Copy)]
pub struct Corners<'a> {
    pub data: &'a [u8],
    pub count: usize,
    pub stride: usize,
    /// A bit for each kind of field that is there, and four bits for its type.
    pub kinds: u32,
    pub types: u64,
}

pub struct Shader {
    pub name: u32,
    pub bucket: u8,
    pub settings: Vec<(u32, Setting)>,
}

pub enum Setting {
    /// The name of a texture, or nothing when none is set.
    Texture(String),
    Numbers(Vec<[f32; 4]>),
}

#[derive(Clone, Debug)]
pub struct Bone {
    pub name: String,
    pub tag: u16,
    pub parent: Option<usize>,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

/// The model of a `.ydr`.
pub fn read<'a>(view: &View<'a>) -> Result<Drawable<'a>> {
    let mut model = drawable(view, START)?;
    let head = view.bytes(START, DRAWABLE + 16)?;
    model.lights = lights(view, head.address(0xB0), head.u16(0xB8))?;
    Ok(model)
}

/// The hashes of the names of all models in a `.ydd`.
pub fn names(view: &View) -> Result<Vec<u32>> {
    let head = view.bytes(START, 0x40)?;
    Ok(view.items(head.address(0x20), head.u16(0x28) as usize, 4)?.map(|f| f.u32(0)).collect())
}

/// The models of a `.ydd`, with the hashes of their names.
pub fn read_many<'a>(view: &View<'a>, wanted: &dyn Fn(u32) -> bool) -> Result<Vec<(u32, Drawable<'a>)>> {
    let head = view.bytes(START, 0x40)?;
    let names = names(view)?.into_iter();
    let places = view.items(head.address(0x30), head.u16(0x38) as usize, 8)?.map(|f| f.address(0));
    let wanted = names.zip(places).filter(|(name, _)| wanted(*name));
    wanted.map(|(name, at)| Ok((name, drawable(view, at)?))).collect()
}

/// The main model of a `.yft`, whole and not broken into its pieces.
pub fn read_fragment<'a>(view: &View<'a>) -> Result<Drawable<'a>> {
    let head = view.bytes(START, FRAGMENT)?;
    let mut model = drawable(view, head.address(0x30))?;
    model.lights = lights(view, head.address(0x110), head.u16(0x118))?;
    Ok(model)
}

fn drawable<'a>(view: &View<'a>, at: u64) -> Result<Drawable<'a>> {
    let head = view.bytes(at, DRAWABLE)?;
    let mut out = Drawable { bones: skeleton(view, head.address(0x18))?, ..Default::default() };
    if let Some(group) = view.maybe(head.address(0x10), 0x20)? {
        out.textures = texture::read(view, group.address(0x08))?;
        // Shapes name their shader by its place, so none may be skipped.
        for at in view.items(group.address(0x10), group.u16(0x18) as usize, 8)? {
            out.shaders.push(shader(view, at.address(0))?);
        }
    }
    let mut left = MOST_SHAPES;
    for (level, at) in out.levels.iter_mut().zip([0x50, 0x58, 0x60, 0x68]) {
        for model in view.list(head.address(at))? {
            level.push(part(view, model, &mut left)?);
        }
    }
    // Some have no list for the best level and only name all their parts.
    if out.levels.iter().all(Vec::is_empty) {
        for model in view.list(head.address(0xA0))? {
            out.levels[0].push(part(view, model, &mut left)?);
        }
    }
    Ok(out)
}

fn part<'a>(view: &View<'a>, at: u64, left: &mut usize) -> Result<Part<'a>> {
    let head = view.bytes(at, 0x30)?;
    let count = head.u16(0x10) as usize;
    *left = left.checked_sub(count.max(1)).context("the model has too many parts")?;
    let shaders = view.items(head.address(0x20), count, 2)?.map(|f| f.u16(0) as usize);
    let places = view.items(head.address(0x08), count, 8)?.map(|f| f.address(0));
    let shapes = shaders.zip(places).filter_map(|(shader, at)| shape(view, at, shader).transpose());
    Ok(Part { bone: head.u8(0x2B) as usize, skinned: head.u8(0x29) != 0, shapes: shapes.collect::<Result<_>>()? })
}

/// `None` when there is nothing to draw.
fn shape<'a>(view: &View<'a>, at: u64, shader: usize) -> Result<Option<Shape<'a>>> {
    let head = view.bytes(at, 0x78)?;
    let (Some(corners), Some(triangles)) =
        (view.maybe(head.address(0x18), 0x38)?, view.maybe(head.address(0x38), 0x18)?)
    else {
        return Ok(None);
    };
    let (stride, count) = (corners.u16(0x08) as usize, corners.u32(0x18) as usize);
    let numbers = triangles.u32(0x08) as usize;
    if count == 0 || numbers == 0 {
        return Ok(None);
    }
    ensure!(stride > 0 && count <= 1 << 16 && numbers.is_multiple_of(3), "the model has an impossible shape");
    let data = match corners.address(0x10) {
        0 => corners.address(0x20),
        at => at,
    };
    let kinds = view.bytes(corners.address(0x30), 16)?;
    let bones = view.items(head.address(0x68), head.u16(0x72) as usize, 2)?.map(|f| f.u16(0)).collect();
    Ok(Some(Shape {
        shader,
        corners: Corners {
            data: view.bytes(data, count * stride)?.0,
            count,
            stride,
            kinds: kinds.u32(0),
            types: kinds.address(8),
        },
        triangles: view.bytes(triangles.address(0x10), numbers.checked_mul(2).context("the model is damaged")?)?.0,
        bones,
    }))
}

/// Settings are a list of places, then the numbers, then a name for each.
fn shader(view: &View, at: u64) -> Result<Shader> {
    let head = view.bytes(at, 0x30)?;
    let (settings, count) = (head.address(0), head.u8(0x10) as usize);
    let mut out = Vec::with_capacity(count);
    let mut names = settings.wrapping_add(count as u64 * 16);
    for field in view.items(settings, count, 16)? {
        let (rows, at) = (field.u8(0) as usize, field.address(8));
        names = names.wrapping_add(rows as u64 * 16);
        out.push(match rows {
            0 => Setting::Texture(match view.maybe(at, 0x30)? {
                Some(texture) => view.text(texture.address(0x28)),
                None => String::new(),
            }),
            _ => Setting::Numbers(view.items(at, rows, 16)?.map(|f| f.floats(0)).collect()),
        });
    }
    let names = view.items(names, count, 4)?.map(|f| f.u32(0));
    Ok(Shader { name: head.u32(0x08), bucket: head.u8(0x11), settings: names.zip(out).collect() })
}

fn skeleton(view: &View, at: u64) -> Result<Vec<Bone>> {
    let Some(head) = view.maybe(at, 0x64)? else { return Ok(vec![]) };
    let count = head.u16(0x5E) as usize;
    let bone = |(i, f): (usize, Fields)| Bone {
        name: view.text(f.address(0x38)),
        tag: f.u16(0x44),
        // A parent always comes first. That also rules out circles.
        parent: Some(f.u16(0x32) as usize).filter(|p| *p < i),
        position: f.floats(0x10),
        rotation: f.floats(0),
        scale: f.floats(0x20),
    };
    Ok(view.items(head.address(0x20), count, 80)?.enumerate().map(bone).collect())
}

fn lights(view: &View, at: u64, count: u16) -> Result<Vec<Light>> {
    Ok(view.items(at, count as usize, LIGHT)?.map(|f| Light::read(f.0)).collect())
}

impl Shader {
    /// A setting by its name in lower case.
    pub fn setting(&self, name: &str) -> Option<&Setting> {
        let hash = rage_joaat(name);
        self.settings.iter().find(|(n, _)| *n == hash).map(|(_, s)| s)
    }
}
