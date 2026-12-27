//! Makes gunshots, hits, steps and reload clicks from nothing but maths, so the
//! app can ship sounds that nobody else owns.

mod dsp;
mod guns;
mod hits;
mod kits;
mod library;
mod models;
mod parts;
mod reloads;
mod steps;

use anyhow::{ensure, Context, Result};
use dsp::{Dice, Rng};
use models::MAKERS;
use serde::{Deserialize, Serialize};
use sound_engine::{Clip, Kind};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// One slider of a model. Every value runs from 0 to 1.
#[derive(Clone, Debug, Serialize)]
pub struct Param {
    pub key: &'static str,
    pub label: &'static str,
    /// What turning it up does, in a few words.
    pub hint: &'static str,
    pub default: f32,
}

/// A way of making one family of sounds.
#[derive(Clone, Debug, Serialize)]
pub struct Model {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub params: Vec<Param>,
}

/// Everything needed to make a sound again, exactly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub model: String,
    /// Seeds come in groups of eight: 0 to 7 are takes of one sound, 8 to 15 of
    /// the next, and so on.
    pub seed: u32,
    /// Missing values use the model's default.
    #[serde(default)]
    pub values: BTreeMap<String, f32>,
}

/// A named sound that comes with the app. Sets, such as footsteps, have several takes.
#[derive(Clone, Debug, Serialize)]
pub struct Builtin {
    pub kind: Kind,
    /// What sort of gun or part it is, such as `shotguns` or `pumps`.
    pub group: Option<&'static str>,
    pub name: &'static str,
    /// One short line about how it sounds.
    pub about: &'static str,
    pub takes: Vec<Recipe>,
}

/// A whole pack made of built-in sounds.
#[derive(Clone, Debug, Serialize)]
pub struct Kit {
    pub name: &'static str,
    pub about: &'static str,
    /// What each sound goes on (`class:pistols`, a gun id, or a slot such as `headshot`), and the built-in's name.
    pub sounds: Vec<(&'static str, &'static str)>,
}

pub fn models() -> Vec<Model> {
    MAKERS.iter().map(|m| Model { key: m.key, label: m.label, kind: m.kind, params: m.params.to_vec() }).collect()
}

fn maker(key: &str) -> Result<&'static models::Maker> {
    models::find(key).with_context(|| format!("there is no sound model called {key}"))
}

/// The same recipe gives the same samples on every PC.
pub fn render(recipe: &Recipe) -> Result<Clip> {
    let maker = maker(&recipe.model)?;
    for (key, value) in &recipe.values {
        ensure!(maker.params.iter().any(|p| p.key == key), "{} has no slider called {key}", maker.label);
        ensure!(value.is_finite(), "{key} is not a number");
    }
    let values: Vec<f32> =
        maker.params.iter().map(|p| recipe.values.get(p.key).copied().unwrap_or(p.default).clamp(0.0, 1.0)).collect();
    Ok(Clip { rate: dsp::RATE, samples: (maker.make)(&values, Dice(recipe.seed)) })
}

/// A new variation of a model. The same seed always gives the same recipe.
///
/// Loose random numbers rarely make a good gun, so this starts from one of the
/// designed sounds, leans towards a similar one, and nudges every slider.
pub fn random(model: &str, seed: u32) -> Result<Recipe> {
    let maker = maker(model)?;
    let mut rng = Rng::new(seed, 1);
    let rows: Vec<&[u8; 10]> =
        library::SHELVES.iter().flat_map(|s| s.rows).filter(|r| r.2 == model).map(|r| &r.4).collect();
    let mut pick = || rows[rng.next() as usize % rows.len()];
    let start = pick();
    let apart = |row: &[u8; 10]| -> u32 { row.iter().zip(start).map(|(a, b)| a.abs_diff(*b) as u32).sum() };
    let others = [pick(), pick(), pick(), pick()];
    let near = others.into_iter().filter(|r| *r != start).min_by_key(|r| apart(r)).unwrap_or(start);
    let lean = rng.between(0.0, 0.6);
    let mut values = BTreeMap::new();
    for ((p, a), b) in maker.params.iter().zip(start).zip(near) {
        let v = dsp::lerp(*a as f32, *b as f32, lean) + 9.0 * rng.noise();
        values.insert(p.key.to_string(), v.round().clamp(0.0, 100.0) / 100.0);
    }
    Ok(Recipe { model: model.to_string(), seed: rng.next(), values })
}

pub fn builtins() -> &'static [Builtin] {
    static ALL: OnceLock<Vec<Builtin>> = OnceLock::new();
    ALL.get_or_init(library::build)
}

pub fn kits() -> Vec<Kit> {
    kits::build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsp::{loudest, Filter};
    use std::collections::BTreeSet;

    fn recipe(model: &str, seed: u32, values: &[(&str, f32)]) -> Recipe {
        Recipe { model: model.into(), seed, values: values.iter().map(|(k, v)| (k.to_string(), *v)).collect() }
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    fn decibels(x: f32) -> f32 {
        20.0 * x.max(1e-6).log10()
    }

    /// Fails with a clear message if a sound could click, hum, clip or be silent.
    fn check(name: &str, samples: &[f32], kind: Kind) {
        assert!(samples.iter().all(|s| s.is_finite()), "{name} has a broken sample");
        let seconds = samples.len() as f32 / RATE;
        assert!((0.02..longest(kind)).contains(&seconds), "{name} is {seconds} s long");
        // Steps and clicks are set by how loud they are, so soft ones have low peaks.
        let quietest = if matches!(kind, Kind::Footsteps | Kind::Reloads) { -16.0 } else { -3.0 };
        let top = decibels(peak(samples));
        assert!((quietest..=-0.9).contains(&top), "{name} peaks at {top} dB");
        let between = decibels(peak(&dsp::halfway(samples)));
        assert!(between <= -0.9, "{name} would clip between its samples, at {between} dB");
        assert_eq!((samples[0], samples[samples.len() - 1]), (0.0, 0.0), "{name} starts or ends with a step");
        // The last 30 ms are faded out, so what matters is that little was left to fade.
        let end = samples.len() - samples.len().min(dsp::samples(0.03));
        let left = decibels(loudest(&samples[end - end.min(dsp::samples(0.015))..end], 0.015)) - top;
        assert!(left < -26.0 || seconds < 0.1, "{name} is cut off at {left} dB");
        let offset = samples.iter().sum::<f32>() / samples.len() as f32;
        assert!(offset.abs() < 0.002, "{name} sits {offset} off centre");
    }

    const RATE: f32 = dsp::RATE as f32;

    fn longest(kind: Kind) -> f32 {
        match kind {
            Kind::Guns => 2.5,
            Kind::Headshots => 1.2,
            Kind::Footsteps => 0.5,
            Kind::Reloads => 0.8,
            _ => 1.5,
        }
    }

    #[test]
    fn every_builtin_is_clean() {
        for b in builtins() {
            for (i, r) in b.takes.iter().enumerate() {
                let clip = render(r).unwrap();
                assert_eq!(clip.rate, 48_000);
                check(&format!("{} take {i}", b.name), &clip.samples, b.kind);
            }
        }
    }

    #[test]
    fn every_slider_works_over_its_whole_range() {
        let mut weak = vec![];
        for m in models() {
            let base = render(&recipe(m.key, 24, &[])).unwrap().samples;
            for p in &m.params {
                assert!((0.0..=1.0).contains(&p.default));
                for value in [0.0, 1.0] {
                    let name = format!("{} with {} at {value}", m.key, p.key);
                    let out = render(&recipe(m.key, 24, &[(p.key, value)])).unwrap().samples;
                    check(&name, &out, m.kind);
                    if (p.default - value).abs() > 0.2 {
                        let change = apart(&features(&base), &features(&out));
                        if change < 0.35 {
                            weak.push(format!("{name}: {change:.2} dB"));
                        }
                    }
                }
            }
            for value in [0.0, 1.0] {
                let all: Vec<_> = m.params.iter().map(|p| (p.key, value)).collect();
                check(&format!("{} all at {value}", m.key), &render(&recipe(m.key, 24, &all)).unwrap().samples, m.kind);
            }
        }
        assert!(weak.is_empty(), "hard to hear: {weak:#?}");
    }

    fn hash(samples: &[f32]) -> u32 {
        samples.iter().fold(0x811C_9DC5, |h, s| (h ^ s.to_bits()).wrapping_mul(0x0100_0193))
    }

    /// Packs store recipes, not audio. If a number here changes, sounds people
    /// have already saved change too, so only do it on purpose.
    #[test]
    fn recipes_always_give_the_same_samples() {
        let mut now = vec![];
        for m in models() {
            let r = recipe(m.key, 12, &[]);
            let once = hash(&render(&r).unwrap().samples);
            assert_eq!(once, hash(&render(&r).unwrap().samples), "{} differs between two renders", m.key);
            now.push((m.key, once));
        }
        assert_eq!(now, PINNED, "{now:#010x?}");
    }

    const PINNED: &[(&str, u32)] = &[
        ("gunshot", 0x420f_4589),
        ("suppressed", 0xf9a2_378e),
        ("energy", 0x3677_0c1f),
        ("launcher", 0x5b5b_1062),
        ("headshot", 0x21aa_b657),
        ("impact", 0xd846_9f78),
        ("ragdoll", 0x4e80_3ae3),
        ("footstep", 0x6015_e1f1),
        ("mag", 0xbe88_46bc),
        ("slide", 0xa389_9775),
        ("pump", 0xb67d_14c3),
    ];

    #[test]
    fn takes_differ_but_stay_the_same_sound() {
        let step = |seed| features(&render(&recipe("footstep", seed, &[])).unwrap().samples);
        let (one, two, other) = (step(80), step(81), step(8000));
        assert!(apart(&one, &two) > 0.2);
        assert!(apart(&one, &two) < 6.0);
        assert!(apart(&one, &other) > 0.2);
    }

    #[test]
    fn recipes_survive_being_saved() {
        let r = random("gunshot", 7).unwrap();
        assert_eq!(serde_json::from_str::<Recipe>(&serde_json::to_string(&r).unwrap()).unwrap(), r);
        let short: Recipe = serde_json::from_str(r#"{"model":"mag","seed":3}"#).unwrap();
        assert!(render(&short).is_ok());
    }

    #[test]
    fn mistakes_are_explained() {
        let message = |r: &Recipe| render(r).unwrap_err().to_string();
        assert_eq!(message(&recipe("trumpet", 1, &[])), "there is no sound model called trumpet");
        assert_eq!(message(&recipe("gunshot", 1, &[("volume", 0.5)])), "Gunshot has no slider called volume");
        assert_eq!(message(&recipe("gunshot", 1, &[("crack", f32::NAN)])), "crack is not a number");
        assert!(random("trumpet", 1).is_err());
        let wild = render(&recipe("gunshot", 1, &[("crack", 9.0)])).unwrap().samples;
        assert_eq!(wild, render(&recipe("gunshot", 1, &[("crack", 1.0)])).unwrap().samples);
    }

    #[test]
    fn random_sounds_are_usable_and_repeatable() {
        for m in models() {
            let mut seen = BTreeSet::new();
            for seed in 0..25 {
                let r = random(m.key, seed).unwrap();
                assert_eq!(r, random(m.key, seed).unwrap());
                assert_eq!(r.values.len(), m.params.len());
                let out = render(&r).unwrap().samples;
                check(&format!("random {} {seed}", m.key), &out, m.kind);
                seen.insert(hash(&out));
            }
            assert_eq!(seen.len(), 25);
        }
    }

    /// How loud each band is overall, and lows, mids and highs over time, in dB.
    fn features(samples: &[f32]) -> Vec<f32> {
        let through = |filters: &[Filter]| {
            let mut out = samples.to_vec();
            filters.iter().for_each(|f| f.apply(&mut out));
            out
        };
        let energy = |s: &[f32]| decibels(s.iter().map(|s| s * s).sum::<f32>().sqrt());
        let total = energy(samples);
        let mut out: Vec<f32> = (0..8)
            .map(|i| (energy(&through(&[Filter::band(70.0 * dsp::exp2(i as f32 * 1.05), 1.2)])) - total).max(-40.0))
            .collect();
        for band in [
            through(&[Filter::low(300.0)]),
            through(&[Filter::high(300.0), Filter::low(2500.0)]),
            through(&[Filter::high(2500.0)]),
        ] {
            for (from, to) in [(0.0, 0.008), (0.008, 0.03), (0.03, 0.08), (0.08, 0.16), (0.16, 0.35), (0.35, 0.8)] {
                let part = band.get(dsp::samples(from)..dsp::samples(to).min(samples.len())).unwrap_or(&[]);
                out.push(decibels(loudest(part, 0.004)).max(-50.0) * 0.5);
            }
        }
        out
    }

    /// Average difference between two sounds, in dB.
    fn apart(a: &[f32], b: &[f32]) -> f32 {
        (a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f32>() / a.len() as f32).sqrt()
    }

    /// Every sound has to be clearly different from the next, and another take of
    /// it has to stay closer to it than any other sound of its kind.
    #[test]
    fn sounds_differ_more_than_takes() {
        let mut bad = vec![];
        for kind in Kind::ALL {
            let hear = |r: &Recipe, take| {
                let r = Recipe { seed: r.seed + take, ..r.clone() };
                features(&render(&r).unwrap().samples)
            };
            let sounds: Vec<_> =
                builtins().iter().filter(|b| b.kind == kind).map(|b| (b, hear(&b.takes[0], 0))).collect();
            for (i, (b, first)) in sounds.iter().enumerate() {
                let others = sounds.iter().enumerate().filter(|(n, _)| *n != i);
                let (near, name) =
                    others.map(|(_, (o, f))| (apart(first, f), o.name)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
                let stray = (1..4).map(|take| apart(first, &hear(&b.takes[0], take))).fold(0.0, f32::max);
                if near < 1.3 || stray > near {
                    bad.push(format!("{}: takes stray {stray:.2} dB, {name} is {near:.2} dB away", b.name));
                }
            }
        }
        assert!(bad.is_empty(), "too alike: {bad:#?}");
    }

    /// Real clicks and steps are mostly silence with a few sharp peaks. A little
    /// too much noise or clipping, and they turn into soft bursts.
    #[test]
    fn clicks_and_steps_have_sharp_peaks() {
        for (kind, least) in [(Kind::Reloads, 13.0), (Kind::Footsteps, 14.0)] {
            let mut sharp: Vec<f32> = builtins()
                .iter()
                .filter(|b| b.kind == kind)
                .map(|b| render(&b.takes[0]).unwrap().samples)
                .map(|s| decibels(peak(&s)) - decibels(loudest(&s, 0.05)))
                .collect();
            sharp.sort_by(f32::total_cmp);
            let middle = sharp[sharp.len() / 2];
            assert!(middle > least, "{kind:?} only peak {middle} dB above their loudest moment");
        }
    }

    #[test]
    fn the_library_is_complete_and_tidy() {
        let count = |k| builtins().iter().filter(|b| b.kind == k).count();
        assert!(count(Kind::Guns) >= 150);
        assert_eq!(
            [Kind::Headshots, Kind::Hits, Kind::Ragdoll, Kind::Footsteps, Kind::Reloads].map(count),
            [50, 28, 26, 28, 44]
        );
        let mut names = BTreeSet::new();
        let mut seeds = BTreeSet::new();
        for b in builtins() {
            assert!(names.insert((b.kind, b.name.to_lowercase())), "{} is there twice", b.name);
            // Names become part of an id such as `builtin:guns/Clean Nine/2`.
            assert!(b.name.len() <= 20 && !b.name.contains(['/', '\\', ':']), "{}", b.name);
            assert!(!b.about.is_empty() && b.about.len() <= 60 && !b.about.ends_with('.'), "{}", b.about);
            assert!(b.kind != Kind::Footsteps || (4..=8).contains(&b.takes.len()));
            assert_eq!(b.group.is_some(), matches!(b.kind, Kind::Guns | Kind::Reloads), "{}", b.name);
            for r in &b.takes {
                assert!(seeds.insert(r.seed), "{} shares a seed with another sound", b.name);
            }
        }
    }

    #[test]
    fn kits_only_use_sounds_that_exist() {
        let classes = ["pistols", "smgs", "rifles", "shotguns", "snipers", "machine_guns", "heavy"];
        let mut wanted: Vec<(String, Kind)> = vec![
            ("headshot".into(), Kind::Headshots),
            ("ragdoll".into(), Kind::Ragdoll),
            ("footsteps".into(), Kind::Footsteps),
        ];
        for c in classes {
            wanted.push((format!("class:{c}"), Kind::Guns));
            wanted.extend(["mag_out", "mag_in", "action"].map(|p| (format!("reload/{c}/{p}"), Kind::Reloads)));
        }
        assert!((6..=8).contains(&kits().len()));
        for kit in kits() {
            assert_eq!(kit.sounds.len(), wanted.len(), "{}", kit.name);
            for (slot, kind) in &wanted {
                let (_, name) =
                    kit.sounds.iter().find(|s| s.0 == slot).unwrap_or_else(|| panic!("{} has no {slot}", kit.name));
                assert!(
                    builtins().iter().any(|b| b.kind == *kind && b.name == *name),
                    "{}: {slot} wants {name}",
                    kit.name
                );
            }
            // A kit where most guns share a sound would be a poor start.
            let guns: BTreeSet<_> = kit.sounds.iter().filter(|s| s.0.starts_with("class:")).map(|s| s.1).collect();
            assert_eq!(guns.len(), 7, "{}", kit.name);
        }
    }
}
