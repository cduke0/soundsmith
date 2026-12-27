//! Puts models together for the screen: lists of corners instead of the game's
//! packed ones, and every texture and material once.

use crate::corners::{Field, Reader};
use crate::drawable::{Bone, Drawable, Part, Shape};
use crate::material::Found;
use crate::texture::Texture;
use crate::wire::{self, Body, Failed, Light, LightKind, Looks, Mesh, Model, Packed, Scene, Triangles};
use anyhow::{ensure, Context, Result};
use rage_formats::blocks::light;
use std::collections::HashMap;

/// More than a scene may take on a graphics card.
const MOST_BLOCK: usize = 768 << 20;

/// Stands where a shader needs no texture. None of the game's files has it.
const NOTHING: &str = "givemechecker";

/// Models that go to the screen in one answer.
pub struct Pack<'a> {
    packed: Packed,
    looks: Looks,
    largest: usize,
    /// Textures that are in already, by their name.
    known: HashMap<String, Vec<(&'a [u8], Found)>>,
}

/// Textures from other files than the model, in the order they count.
#[derive(Default)]
pub struct Outside<'s, 'a> {
    /// Sharper versions of what is in the model.
    pub sharp: Vec<&'s [Texture<'a>]>,
    pub others: Vec<&'s [Texture<'a>]>,
}

impl<'a> Outside<'_, 'a> {
    fn find(&self, name: &str, inside: &[Texture<'a>]) -> Option<Texture<'a>> {
        let all = self.sharp.iter().copied().chain([inside]).chain(self.others.iter().copied());
        all.flatten().find(|t| t.name.eq_ignore_ascii_case(name)).cloned()
    }
}

impl<'a> Pack<'a> {
    /// Textures lose their largest sizes until they are no wider or higher than
    /// `largest`.
    pub fn new(largest: usize) -> Self {
        Pack { packed: Packed::default(), looks: Looks::default(), largest, known: HashMap::new() }
    }

    pub fn finish(self, body: Body) -> Result<Vec<u8>> {
        Ok(self.packed.finish(&Model { body, looks: self.looks })?)
    }

    pub fn finish_all(self, models: Vec<Body>, failed: Vec<Failed>) -> Result<Vec<u8>> {
        Ok(self.packed.finish(&Scene { models, failed, looks: self.looks })?)
    }

    /// Adds the shapes and lights of a model to a body, which has its bones
    /// already. `part` is what they are called there.
    pub fn add(
        &mut self,
        body: &mut Body,
        model: &Drawable<'a>,
        level: usize,
        part: Option<&str>,
        outside: &Outside<'_, 'a>,
    ) -> Result<()> {
        let mut materials: HashMap<usize, usize> = HashMap::new();
        // One without this level shows the next better one, or else its worst.
        let wanted = (0..=level).rev().chain(level + 1..4).map(|l| &model.levels[l]).find(|l| !l.is_empty());
        for group in wanted.into_iter().flatten() {
            for shape in &group.shapes {
                let material = match materials.get(&shape.shader) {
                    Some(known) => *known,
                    None => *materials.entry(shape.shader).or_insert(self.material(model, shape.shader, outside)?),
                };
                let mesh = self.mesh(group, shape, body.bones.len(), material)?;
                body.meshes.push(Mesh { part: part.map(str::to_string), ..mesh });
            }
        }
        body.lights.extend(model.lights.iter().filter_map(|l| light(l, &body.bones)));
        Ok(())
    }

    fn material(&mut self, model: &Drawable<'a>, shader: usize, outside: &Outside<'_, 'a>) -> Result<usize> {
        let shader = model.shaders.get(shader).context("the model names a material that is not there")?;
        let material = shader.material(&mut |name| {
            if name.eq_ignore_ascii_case(NOTHING) {
                return None;
            }
            let Some(texture) = outside.find(name, &model.textures) else {
                if !self.looks.missing.iter().any(|m| m.eq_ignore_ascii_case(name)) {
                    self.looks.missing.push(name.to_string());
                }
                return None;
            };
            Some(self.texture(&texture))
        });
        let all = &mut self.looks.materials;
        Ok(all.iter().position(|m| *m == material).unwrap_or_else(|| {
            all.push(material);
            all.len() - 1
        }))
    }

    /// The same texture can be in several files.
    fn texture(&mut self, texture: &Texture<'a>) -> Found {
        let same = self.known.entry(texture.name.to_lowercase()).or_default();
        if let Some((_, found)) = same.iter().find(|(pixels, _)| *pixels == texture.pixels) {
            return *found;
        }
        let levels: Vec<_> = texture.levels(self.largest).collect();
        let (width, height) = levels.first().map_or((0, 0), |l| (l.width, l.height));
        let found = (self.looks.textures.len(), width, height);
        self.looks.textures.push(wire::Texture {
            name: texture.name.to_lowercase(),
            width,
            height,
            format: texture.format(),
            levels: levels.iter().map(|l| [self.packed.add(&l.pixels), l.pixels.len()]).collect(),
        });
        same.push((texture.pixels, found));
        found
    }

    fn mesh(&mut self, group: &Part, shape: &Shape, bones: usize, material: usize) -> Result<Mesh> {
        let (corners, reader) = (shape.corners.count, Reader::new(shape.corners)?);
        ensure!(self.packed.block.len() + corners * 96 < MOST_BLOCK, "the model is far too large");
        let last = shape.triangles.as_chunks().0.iter().map(|i| u16::from_le_bytes(*i)).max();
        ensure!(last.is_some_and(|i| (i as usize) < corners), "the model names corners that are not there");
        let positions: Vec<[f32; 3]> = reader.floats(Field::Position).context("the model has no corners")?.collect();
        let mut bounds = [[f32::MAX; 3], [f32::MIN; 3]];
        for (axis, v) in positions.iter().flat_map(|p| p.iter().enumerate()) {
            bounds[0][axis] = bounds[0][axis].min(*v);
            bounds[1][axis] = bounds[1][axis].max(*v);
        }
        let packed = &mut self.packed;
        let joints = reader.bytes(Field::Joints).filter(|_| group.skinned && bones > 0);
        let joints = joints.map(|joints| packed.numbers(joints.flatten().map(|j| shape.bone(j, bones))));
        Ok(Mesh {
            material,
            bone: Some(group.bone).filter(|b| joints.is_none() && *b < bones),
            skinned: joints.is_some(),
            part: None,
            corners,
            bounds,
            position: packed.floats(positions.into_iter().flatten()),
            normal: reader.floats::<3>(Field::Normal).map(|all| packed.floats(all.flat_map(usable))),
            tangent: reader.floats::<4>(Field::Tangent).map(|all| packed.floats(all.flatten())),
            uv: reader.floats::<2>(Field::Uv).map(|all| packed.floats(all.flatten())),
            uv2: reader.floats::<2>(Field::Uv2).map(|all| packed.floats(all.flatten())),
            color0: reader.bytes(Field::Color0).map(|all| packed.bytes(all.flatten())),
            color1: reader.bytes(Field::Color1).map(|all| packed.bytes(all.flatten())),
            joints,
            weights: reader.bytes(Field::Weights).filter(|_| joints.is_some()).map(|all| packed.bytes(all.flatten())),
            triangles: Triangles { at: packed.add(shape.triangles), count: shape.triangles.len() / 2 },
        })
    }
}

/// Some corners have no direction. A shader would make them black.
fn usable(normal: [f32; 3]) -> [f32; 3] {
    let length: f32 = normal.iter().map(|v| v * v).sum();
    if length > 0.1 {
        normal
    } else {
        [0.0, 0.0, 1.0]
    }
}

impl Shape<'_> {
    /// The bone that a corner means, out of `count`. Unused places can have
    /// any number, so those that make no sense are the first bone.
    fn bone(&self, joint: u8, count: usize) -> u16 {
        let bone = if self.bones.is_empty() { Some(joint as u16) } else { self.bones.get(joint as usize).copied() };
        bone.filter(|b| (*b as usize) < count).unwrap_or(0)
    }
}

impl From<&Bone> for wire::Bone {
    fn from(b: &Bone) -> Self {
        let Bone { name, tag, parent, position, rotation, scale } = b.clone();
        wire::Bone { name, tag, parent, position, rotation, scale }
    }
}

fn light(l: &light::Light, bones: &[wire::Bone]) -> Option<Light> {
    let kind = match l.light_type {
        1 => LightKind::Point,
        2 => LightKind::Spot,
        4 => LightKind::Capsule,
        _ => return None,
    };
    let array = |v: rage_formats::Vec3| [v.x, v.y, v.z];
    Some(Light {
        kind,
        bone: bones.iter().position(|b| b.tag == l.bone_id),
        position: array(l.position),
        direction: array(l.direction),
        color: [l.r, l.g, l.b].map(|c| c as f32 / 255.0),
        intensity: l.intensity,
        range: l.falloff,
        range_exponent: l.falloff_exponent,
        inner_angle: l.cone_inner_angle,
        outer_angle: l.cone_outer_angle,
        length: l.extent.x,
        flags: l.flags,
        hours: l.time_flags,
        corona_size: l.corona_size,
        corona_intensity: l.corona_intensity,
        flashiness: l.flashiness,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawable::{Corners, Setting, Shader};
    use rage_formats::rage_joaat;

    /// Three corners with a position and a direction, the last without one.
    fn corners() -> Vec<u8> {
        let numbers = [[0., 0., 0., 0., 0., 1.], [1., 0., 0., 0., 1., 0.], [0., 2., 0., 0., 0., 0.]];
        numbers.iter().flatten().flat_map(|v: &f32| v.to_le_bytes()).collect()
    }

    fn model<'a>(corners: &'a [u8], triangles: &'a [u8]) -> Drawable<'a> {
        let corners = Corners { data: corners, count: 3, stride: 24, kinds: 0b1001, types: 0x6006 };
        let shapes = vec![Shape { shader: 0, corners, triangles, bones: vec![] }];
        let diffuse = (rage_joaat("diffusesampler"), Setting::Texture("paint".into()));
        let bump = (rage_joaat("bumpsampler"), Setting::Texture("GiveMeChecker".into()));
        Drawable {
            shaders: vec![Shader { name: rage_joaat("normal"), bucket: 0, settings: vec![diffuse, bump] }],
            levels: [vec![Part { bone: 0, skinned: false, shapes }], vec![], vec![], vec![]],
            ..Default::default()
        }
    }

    fn body() -> Body {
        Body { name: "test".into(), bones: vec![], meshes: vec![], lights: vec![] }
    }

    #[test]
    fn puts_corners_in_lists() {
        let (corners, triangles) = (corners(), [0, 0, 1, 0, 2, 0]);
        let (mut pack, mut body) = (Pack::new(64), body());
        // The lowest detail that there is stands in for one that is missing.
        pack.add(&mut body, &model(&corners, &triangles), 3, Some("head_000_r"), &Outside::default()).unwrap();
        let mesh = &body.meshes[0];
        assert_eq!((mesh.corners, mesh.bone, mesh.skinned, mesh.uv), (3, None, false, None));
        assert_eq!((mesh.bounds, mesh.part.as_deref()), ([[0.0; 3], [1.0, 2.0, 0.0]], Some("head_000_r")));
        let floats = |at: usize| -> Vec<f32> {
            pack.packed.block[at..at + 36].chunks(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect()
        };
        assert_eq!(floats(mesh.position), [0., 0., 0., 1., 0., 0., 0., 2., 0.]);
        assert_eq!(floats(mesh.normal.unwrap()), [0., 0., 1., 0., 1., 0., 0., 0., 1.]);
        assert_eq!(pack.packed.block[mesh.triangles.at..], triangles);
        assert_eq!(pack.looks.missing, ["paint"]);
    }

    #[test]
    fn corners_that_are_not_there_are_an_error() {
        let corners = corners();
        let e = Pack::new(64).add(&mut body(), &model(&corners, &[0, 0, 1, 0, 3, 0]), 0, None, &Outside::default());
        assert!(e.unwrap_err().to_string().contains("not there"));
    }
}
