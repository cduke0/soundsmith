//! What the game's ways to paint a surface mean for a renderer.

use crate::drawable::{Setting, Shader};
use crate::wire::{Alpha, Layers, Material, Tint, TintBy};
use rage_formats::rage_joaat;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Drawn after the solid things, each with its own rules.
const BUCKET_BLEND: u8 = 1;
const BUCKET_DECAL: u8 = 2;
const BUCKET_CUTOUT: u8 = 3;

/// The color and bumps of each layer of layered ground.
const LAYERS: [(&str, &str); 4] = [
    ("texturesampler_layer0", "bumpsampler_layer0"),
    ("texturesampler_layer1", "bumpsampler_layer1"),
    ("texturesampler_layer2", "bumpsampler_layer2"),
    ("texturesampler_layer3", "bumpsampler_layer3"),
];

fn shader_name(hash: u32) -> Option<&'static str> {
    static NAMES: OnceLock<HashMap<u32, &str>> = OnceLock::new();
    let lines = || include_str!("shaders.txt").lines().filter(|l| !l.starts_with('#'));
    let names = NAMES.get_or_init(|| lines().flat_map(|l| l.split(' ')).map(|n| (rage_joaat(n), n)).collect());
    names.get(&hash).copied()
}

/// A texture's place in the answer, with its width and height.
pub type Found = (usize, usize, usize);

impl Shader {
    /// `find` looks a texture up by its name.
    pub fn material(&self, find: &mut dyn FnMut(&str) -> Option<Found>) -> Material {
        let name = shader_name(self.name);
        let known = name.unwrap_or_default();
        let mut texture = |names: &[&str]| {
            let name = names.iter().find_map(|n| match self.setting(n) {
                Some(Setting::Texture(name)) if !name.is_empty() => Some(name),
                _ => None,
            });
            name.and_then(|n| find(n))
        };
        let place = |found: Option<Found>| found.map(|f| f.0);
        let diffuse = place(texture(&["diffusesampler", "texturesampler", LAYERS[0].0]));
        let layers = self.setting(LAYERS[1].0).is_some().then(|| Layers {
            diffuse: LAYERS.map(|(diffuse, _)| place(texture(&[diffuse]))),
            normal: LAYERS.map(|(_, normal)| place(texture(&[normal]))),
            lookup: place(texture(&["lookupsampler"])),
        });
        let detail = self.numbers("detailsettings");
        Material {
            shader: name.map_or_else(|| format!("{:08x}", self.name), str::to_string),
            alpha: self.alpha(known),
            diffuse,
            normal: place(texture(&["bumpsampler", LAYERS[0].1])),
            specular: place(texture(&["specsampler"])),
            detail: place(texture(&["detailsampler"])),
            environment: place(texture(&["environmentsampler"])),
            layers,
            tint: self.tint(known, &mut texture),
            bumpiness: self.number("bumpiness"),
            specular_intensity: self.number("specularintensitymult"),
            specular_falloff: self.number("specularfalloffmult"),
            specular_mask: self.numbers("specmapintmask").map(|[r, g, b, _]| [r, g, b]),
            fresnel: self.number("specularfresnel"),
            emissive: self.number("emissivemultiplier").filter(|_| known.contains("emissive") || name.is_none()),
            reflective: self.number("reflectivepower"),
            detail_strength: detail.map(|[x, y, ..]| [x, y]),
            detail_scale: detail.map(|[.., u, v]| [u, v]),
            dirt_mask: self.numbers("dirtdecalmask"),
        }
    }

    fn alpha(&self, name: &str) -> Alpha {
        let has = |parts: &[&str]| parts.iter().any(|p| name.contains(p));
        match self.bucket {
            _ if has(&["decal"]) => Alpha::Decal,
            _ if has(&["glass"]) => Alpha::Glass,
            BUCKET_DECAL => Alpha::Decal,
            BUCKET_CUTOUT => Alpha::Cutout,
            BUCKET_BLEND => Alpha::Blend,
            _ if has(&["cutout", "screendooralpha"]) => Alpha::Cutout,
            _ => Alpha::Opaque,
        }
    }

    fn tint(&self, name: &str, texture: &mut dyn FnMut(&[&str]) -> Option<Found>) -> Option<Tint> {
        let (by, palette, row) = if name.starts_with("weapon_") && name.ends_with("_palette") {
            (TintBy::DiffuseAlpha, "texturesamplerdiffpal", "paletteselector")
        } else if name.starts_with("trees_") {
            (TintBy::Color1Blue, "tintpalettesampler", "tintpaletteselector")
        } else {
            (TintBy::Color0Blue, "tintpalettesampler", "tintpaletteselector")
        };
        let (texture, columns, rows) = texture(&[palette])?;
        let row = self.number(row).map_or(0, |r| r as usize).min(rows.saturating_sub(1));
        Some(Tint { texture, by, columns, rows, row })
    }

    fn numbers(&self, name: &str) -> Option<[f32; 4]> {
        match self.setting(name)? {
            Setting::Numbers(rows) => rows.first().copied(),
            Setting::Texture(_) => None,
        }
    }

    fn number(&self, name: &str) -> Option<f32> {
        self.numbers(name).map(|n| n[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shader(name: &str, bucket: u8, settings: &[(&str, Setting)]) -> Shader {
        let copy = |s: &Setting| match s {
            Setting::Texture(name) => Setting::Texture(name.clone()),
            Setting::Numbers(rows) => Setting::Numbers(rows.clone()),
        };
        let settings = settings.iter().map(|(n, s)| (rage_joaat(n), copy(s))).collect();
        Shader { name: rage_joaat(name), bucket, settings }
    }

    fn texture(name: &str) -> Setting {
        Setting::Texture(name.into())
    }

    /// Textures are found by a number in their name.
    fn material(shader: &Shader) -> Material {
        shader.material(&mut |name| Some((name.trim_matches(char::is_alphabetic).parse().ok()?, 128, 32)))
    }

    #[test]
    fn knows_what_can_be_seen_through() {
        for (name, bucket, want) in [
            ("normal_spec", 0, Alpha::Opaque),
            ("normal_spec_decal", 2, Alpha::Decal),
            ("glass_emissive", 1, Alpha::Glass),
            ("normal_spec_cutout", 3, Alpha::Cutout),
            ("normal_spec_alpha", 1, Alpha::Blend),
            ("no such shader", 3, Alpha::Cutout),
        ] {
            assert_eq!(material(&shader(name, bucket, &[])).alpha, want, "{name}");
        }
        assert_eq!(material(&shader("no such shader", 0, &[])).shader, format!("{:08x}", rage_joaat("no such shader")));
    }

    #[test]
    fn colors_come_from_the_right_place() {
        let settings =
            [("texturesamplerdiffpal", texture("p5")), ("paletteselector", Setting::Numbers(vec![[3.0; 4]]))];
        let tint = material(&shader("weapon_normal_spec_detail_palette", 0, &settings)).tint.unwrap();
        assert_eq!((tint.texture, tint.by, tint.columns, tint.rows, tint.row), (5, TintBy::DiffuseAlpha, 128, 32, 3));
        let settings =
            [("tintpalettesampler", texture("p6")), ("tintpaletteselector", Setting::Numbers(vec![[99.0; 4]]))];
        let tint = material(&shader("normal_spec_tnt", 0, &settings)).tint.unwrap();
        // A row that is not there becomes the last.
        assert_eq!((tint.texture, tint.by, tint.row), (6, TintBy::Color0Blue, 31));
        assert!(material(&shader("normal_spec", 0, &[])).tint.is_none());
    }

    #[test]
    fn layered_ground_has_four_materials() {
        let settings = [
            ("texturesampler_layer0", texture("d1")),
            ("bumpsampler_layer0", texture("n2")),
            ("texturesampler_layer1", texture("d3")),
            ("texturesampler_layer3", texture("d4")),
            ("lookupsampler", texture("l7")),
        ];
        let ground = material(&shader("terrain_cb_w_4lyr_2tex_blend", 0, &settings));
        let layers = ground.layers.unwrap();
        assert_eq!((ground.diffuse, ground.normal, layers.lookup), (Some(1), Some(2), Some(7)));
        assert_eq!(layers.diffuse, [Some(1), Some(3), None, Some(4)]);
        assert_eq!(layers.normal, [Some(2), None, None, None]);
        assert!(material(&shader("normal_spec", 0, &[("diffusesampler", texture("d1"))])).layers.is_none());
    }
}
