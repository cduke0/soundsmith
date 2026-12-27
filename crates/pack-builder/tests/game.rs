//! Tests with a real game. They are skipped unless `SOUNDSMITH_TEST_GAME` is a
//! folder with a copy of GTA V. `SOUNDSMITH_TEST_PAIN` is an original
//! `PAIN.rpf`, for the tests that change screams.

mod common;

use common::{noise, spec, tone};
use gta_archive::Archive;
use gta_audio::Awc;
use gun_map::{Editable, SoundRef};
use pack_builder::{build_with, measure, Note, NoteKind, Report};
use std::time::Instant;

/// The sound in a finished pack, or nothing when its file is unchanged.
fn sound_in(report: &Report, file: &str, id: u32) -> Option<Vec<i16>> {
    let g = common::game()?;
    let (folder, name) = file.split_once('/')?;
    let archive = format!("{}.rpf", folder.to_uppercase());
    let (_, bytes) = report.archives.iter().find(|a| a.0 == archive)?;
    let archive = Archive::parse(bytes, &archive, &g.keys).unwrap();
    let awc = Awc::parse(&archive.file(&format!("{name}.awc"))?.data, &g.keys.awc).unwrap();
    Some(awc.stream(id)?.sound().unwrap().samples)
}

#[test]
fn measure_agrees_with_build_and_everything_fits() {
    let Some(g) = common::game() else { return };
    let sources = g.sources();
    sources.serve("test:", Box::new(|id| Ok(if id == "tone" { tone(0.6) } else { noise(id.parse()?) })));
    let spec = spec(
        r#"[
            {"class": "pistols", "sounds": ["test:0.5"], "clean_shot": true},
            {"gun": "Combat Pistol", "sounds": [{"file": "test:tone", "edit": {"volume_db": -3}}]},
            {"slot": "headshot", "sounds": ["test:1.0"]},
            {"slot": "ragdoll", "sounds": ["test:1.2", "test:1.1"]},
            {"slot": "footsteps", "sounds": ["test:0.3", "test:0.31", "test:0.32"]},
            {"slot": "reload/rifles/mag_in", "sounds": ["test:0.7"]},
            {"slot": "others/rifles", "gain_db": 6},
            {"slot": "RESIDENT/explosions", "gain_db": -6},
            {"slot": "RESIDENT/weather", "mute": true}
        ]"#,
    );
    let start = Instant::now();
    let measured = measure(&spec, &g.backup, &g.map, &g.keys, &sources).unwrap();
    let first = start.elapsed();
    let start = Instant::now();
    assert_eq!(measure(&spec, &g.backup, &g.map, &g.keys, &sources).unwrap(), measured);
    let again = start.elapsed();
    let start = Instant::now();
    let steps = std::cell::RefCell::new(vec![]);
    let report = build_with(&spec, &g.backup, &g.map, &g.keys, &sources, &|text, at| {
        steps.borrow_mut().push((text.to_string(), at))
    })
    .unwrap();
    println!("measure {first:?}, again {again:?}, build {:?}", start.elapsed());
    for f in &report.files {
        println!("{f:?}");
    }
    for n in &report.notes {
        println!("{:?} {n}", n.kind);
    }
    println!("{:#?}", report.changed);
    assert_eq!(report.files, measured.files);
    assert_eq!(report.notes, measured.notes);
    assert!(report.files.iter().all(|f| f.used <= f.limit));
    let steps = steps.into_inner();
    assert!(steps.windows(2).all(|w| w[0].1 <= w[1].1) && steps.last().unwrap().1 == 1.0, "{steps:?}");

    // The sizes that were promised are the real ones.
    for (name, bytes) in &report.archives {
        for f in Archive::parse(bytes, name, &g.keys).unwrap().files {
            let file = format!(
                "{}/{}",
                name.trim_end_matches(".rpf").to_lowercase(),
                f.name.to_lowercase().replace(".awc", "")
            );
            if let Some(u) = report.files.iter().find(|u| u.file == file) {
                assert_eq!(u.used, f.data.len(), "{file}");
            }
        }
    }
    // The Combat Pistol came after the class, so it has its own sound.
    let gun = g.map.gun("Combat Pistol").unwrap();
    let own = gun.shot_slots.iter().find(|s| s.file.starts_with("weapons_player/")).unwrap();
    assert_eq!(gun.editable(), Editable::Yes);
    assert_eq!(sound_in(&report, &own.file, own.id).unwrap().len(), tone(0.6).samples.len());
}

#[test]
fn too_much_sound_is_squeezed_and_said_so() {
    let Some(g) = common::game() else { return };
    let sources = g.sources();
    sources.serve("test:", Box::new(|id| Ok(noise(id.parse()?))));
    let spec = spec(
        r#"[{"slot": "footsteps", "sounds": ["test:0.5", "test:0.4"]}, {"slot": "headshot", "sounds": ["test:2"]}]"#,
    );
    let start = Instant::now();
    let report = build_with(&spec, &g.backup, &g.map, &g.keys, &sources, &|_, _| {}).unwrap();
    println!("build {:?} {:#?} {:?}", start.elapsed(), report.files, report.notes);
    let steps = report.files.iter().find(|f| f.file == "resident/feet_materials").unwrap();
    assert!(steps.squeezed.as_ref().unwrap().contains("24 kHz and cut to"));
    assert!(steps.used <= steps.limit && steps.used > steps.limit * 9 / 10, "the space is not used well");
    let sizes = |notes: &[Note]| -> Vec<String> {
        notes.iter().filter(|n| n.kind == NoteKind::Size).map(Note::to_string).collect()
    };
    let notes = sizes(&report.notes);
    assert!(
        notes.len() == 1 && notes[0].starts_with("The new footsteps are stored at 24 kHz and cut to "),
        "{notes:?}"
    );

    let notes =
        |changes: &str| sizes(&measure(&common::spec(changes), &g.backup, &g.map, &g.keys, &sources).unwrap().notes);
    let gun = notes(r#"[{"gun": "Micro SMG", "sounds": ["test:0.8"]}]"#);
    assert!(
        gun.len() == 1 && gun[0].starts_with("The new shot of Micro SMG is stored at 24 kHz and cut to "),
        "{gun:?}"
    );
    assert!(gun[0].ends_with(" seconds, because the game has little room for it."), "{gun:?}");
    // A whole kit gets one line for each kind of loss.
    let kit = notes(
        r#"[{"class": "smgs", "sounds": ["test:0.8"]}, {"class": "rifles", "sounds": ["test:1.0"]}, {"slot": "footsteps", "sounds": ["test:0.4"]},
            {"slot": "headshot", "sounds": ["test:1"]}, {"slot": "ragdoll", "sounds": ["test:2"]}]"#,
    );
    println!("{kit:#?}");
    assert!(kit.len() <= 2 && kit.iter().any(|n| n.contains(", shot of Micro SMG (0.")), "{kit:?}");
    // 32 kHz alone is not worth a word.
    let small = r#"[{"gun": "SMG", "sounds": ["test:0.8"]}]"#;
    let files = measure(&common::spec(small), &g.backup, &g.map, &g.keys, &sources).unwrap().files;
    assert!(files.iter().any(|f| f.squeezed.as_deref() == Some("stored at 32 kHz")), "{files:?}");
    assert!(notes(small).is_empty());
}

#[test]
fn an_empty_pack_changes_nothing() {
    let Some(g) = common::game() else { return };
    let report = build_with(&spec("[]"), &g.backup, &g.map, &g.keys, &g.sources(), &|_, _| {}).unwrap();
    assert!(report.archives.is_empty() && report.files.is_empty() && report.notes.is_empty());
}

#[test]
fn loops_keep_looping_when_their_volume_changes() {
    let Some(g) = common::game() else { return };
    let sources = g.sources();
    sources.serve("test:", Box::new(|id| Ok(noise(id.parse()?))));
    let build = |changes: &str| build_with(&spec(changes), &g.backup, &g.map, &g.keys, &sources, &|_, _| {}).unwrap();
    let start = Instant::now();
    // Every whole file at once is the most work a pack can be.
    let files = [
        "ambience",
        "doors",
        "vehicles",
        "weather",
        "movement",
        "melee",
        "collisions",
        "frontend",
        "weapons",
        "collision",
    ];
    let all: Vec<_> = files.iter().map(|f| format!(r#"{{"slot": "RESIDENT/{f}", "gain_db": 5}}"#)).collect();
    let report = build(&format!("[{}]", all.join(",")));
    println!("ten whole files louder: {:?}", start.elapsed());
    assert_eq!(report.files.len(), files.len());
    let originals = sources.originals(&g.backup, &g.keys).unwrap();
    for file in ["resident/weather", "resident/vehicles"] {
        let original = originals.file(file, &g.keys).unwrap();
        for s in original.awc.streams.iter().filter(|s| s.format().is_ok_and(|f| f.loop_point >= 0)).step_by(9) {
            let (before, after) = (s.sound().unwrap().samples, sound_in(&report, file, s.id).unwrap());
            assert_eq!(before.len(), after.len());
            let level = |s: &[i16]| s.iter().map(|v| (*v as f64).powi(2)).sum::<f64>().sqrt();
            assert!(level(&before) == 0.0 || level(&after) > level(&before), "{file} {:08X}", s.id);
        }
    }
    // A new sound cannot go where the game expects loop points.
    let report = build(r#"[{"slot": "RESIDENT/doors", "sounds": ["test:0.1"]}]"#);
    assert!(report.notes.iter().any(|n| n.text.contains("in a loop")), "{:?}", report.notes);
}

#[test]
fn effects_have_their_place_among_other_changes() {
    let Some(g) = common::game() else { return };
    let Some(effect) = g.map.effects.iter().find(|e| e.slot == "effect/body_hits" && !e.play.is_empty()) else {
        return;
    };
    let sources = g.sources();
    sources.serve("test:", Box::new(|id| Ok(noise(id.parse()?))));
    let first = effect.play.iter().next().unwrap();
    let files: std::collections::BTreeSet<_> =
        effect.play.iter().chain(&effect.quiet).map(|s| s.file.clone()).collect();
    let whole: Vec<_> = files.iter().map(|f| format!(r#"{{"slot": "{f}", "mute": true}}"#)).collect();
    let text = format!(
        r#"[{{"slot": "effect/body_hits", "sounds": ["test:0.2"]}}, {},
            {{"slot": "{}", "only": ["0x{:08X}"], "sounds": ["test:0.1"]}}]"#,
        whole.join(","),
        first.file,
        first.id
    );
    let report = build_with(&spec(&text), &g.backup, &g.map, &g.keys, &sources, &|_, _| {}).unwrap();
    // The effect wins over whole files and single sounds, also when it comes first.
    let new = noise(0.2).to_sound().samples;
    for s in &effect.play {
        assert_eq!(sound_in(&report, &s.file, s.id).unwrap(), new, "{s:?}");
    }
    for s in effect.quiet.difference(&effect.play) {
        assert!(sound_in(&report, &s.file, s.id).unwrap().iter().all(|v| *v == 0), "{s:?}");
    }
    // Effects share layers. A new sound wins over silence there, in any order.
    let other = g.map.effects.iter().find(|e| e.slot == "effect/melee_hits").unwrap();
    let shared: Vec<_> = effect.quiet.intersection(&other.play).collect();
    assert!(!shared.is_empty());
    let punch = r#"{"slot": "effect/melee_hits", "sounds": ["test:0.15"]}"#;
    for body in
        [r#"{"slot": "effect/body_hits", "sounds": ["test:0.2"]}"#, r#"{"slot": "effect/body_hits", "mute": true}"#]
    {
        for text in [format!("[{punch}, {body}]"), format!("[{body}, {punch}]")] {
            let report = build_with(&spec(&text), &g.backup, &g.map, &g.keys, &sources, &|_, _| {}).unwrap();
            for s in &shared {
                assert_eq!(sound_in(&report, &s.file, s.id).unwrap(), noise(0.15).to_sound().samples, "{text} {s:?}");
            }
        }
    }
    // The game plays a body hit under every headshot, which the player is told.
    let told = |text: &str| {
        let notes = measure(&spec(text), &g.backup, &g.map, &g.keys, &sources).unwrap().notes;
        notes.iter().any(|n| n.text.contains("heard under your headshots"))
    };
    assert!(told(
        r#"[{"slot": "effect/body_hits", "sounds": ["test:0.2"]}, {"slot": "headshot", "sounds": ["test:0.3"]}]"#
    ));
    assert!(!told(r#"[{"slot": "effect/body_hits", "sounds": ["test:0.2"]}]"#));
    assert!(!told(r#"[{"slot": "effect/body_hits", "mute": true}, {"slot": "headshot", "sounds": ["test:0.3"]}]"#));

    // A headshot is more specific than an effect.
    let bone = gta_audio::sound_id("BREAK_4");
    let text = r#"[{"slot": "headshot", "sounds": ["test:0.3"]}, {"slot": "effect/melee_hits", "mute": true}, {"slot": "effect/body_hits", "mute": true}]"#;
    let report = build_with(&spec(text), &g.backup, &g.map, &g.keys, &sources, &|_, _| {}).unwrap();
    assert_eq!(sound_in(&report, "resident/collision", bone).unwrap(), noise(0.3).to_sound().samples);
}

#[test]
fn single_sounds_of_a_class_can_be_picked() {
    let Some(g) = common::game() else { return };
    let sources = g.sources();
    let originals = sources.originals(&g.backup, &g.keys).unwrap();
    let level = |s: &[i16]| s.iter().map(|v| (*v as f64).powi(2)).sum::<f64>().sqrt();
    let before = |s: &SoundRef| {
        level(&originals.file(&s.file, &g.keys).unwrap().awc.stream(s.id).unwrap().sound().unwrap().samples)
    };
    let class = g.map.others.iter().find(|o| o.slot() == "others/pistols").unwrap();
    let all: Vec<_> = class.sounds.keys().filter(|s| before(s) > 1000.0).collect();
    let (one, two) = (all[0], *all.iter().find(|s| s.id != all[0].id).unwrap());
    let some = format!(r#"{{"slot": "others/pistols", "only": ["0x{:08X}"], "gain_db": -6}}"#, one.id);
    let whole = r#"{"slot": "others/pistols", "mute": true}"#;
    // Together with the whole class, those that were picked win, whichever
    // comes first.
    for (text, rest) in
        [(format!("[{some}]"), 1.0), (format!("[{whole}, {some}]"), 0.0), (format!("[{some}, {whole}]"), 0.0)]
    {
        let report = build_with(&spec(&text), &g.backup, &g.map, &g.keys, &sources, &|_, _| {}).unwrap();
        let part = |s: &SoundRef| sound_in(&report, &s.file, s.id).map_or(1.0, |new| level(&new) / before(s));
        assert!(
            (part(one) - 0.5).abs() < 0.02 && (part(two) - rest).abs() < 0.01,
            "{text}: {} {}",
            part(one),
            part(two)
        );
    }
}

#[test]
fn screams_can_be_turned_down_or_off() {
    let Some(g) = common::game() else { return };
    let sources = g.sources();
    let make = |text: &str| build_with(&spec(text), &g.backup, &g.map, &g.keys, &sources, &|_, _| {});
    if !g.backup.join("PAIN.rpf").exists() {
        let error = make(r#"[{"slot": "PAIN", "mute": true}]"#).err().unwrap().to_string();
        assert!(error.contains("no copy of the original PAIN.rpf"), "{error}");
        return;
    }
    let originals = sources.originals(&g.backup, &g.keys).unwrap();
    for (text, check) in [(r#"[{"slot": "PAIN", "mute": true}]"#, 0.0), (r#"[{"slot": "PAIN", "gain_db": -6}]"#, 0.5)] {
        let report = make(text).unwrap();
        assert_eq!(report.archives.iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["PAIN.rpf"]);
        let files = originals.files("PAIN.rpf");
        assert_eq!(report.files.len(), files.len());
        for file in files.iter().step_by(7) {
            for s in originals.file(file, &g.keys).unwrap().awc.streams.iter().step_by(9) {
                let level = |s: &[i16]| s.iter().map(|v| (*v as f64).powi(2)).sum::<f64>().sqrt();
                let (before, after) =
                    (level(&s.sound().unwrap().samples), level(&sound_in(&report, file, s.id).unwrap()));
                assert!(
                    (after - before * check).abs() <= before * 0.01 + 30.0,
                    "{file} {:08X}: {before} {after}",
                    s.id
                );
            }
        }
    }
    // Bad packs are refused before anything is made.
    assert!(pack_builder::PackSpec::parse(
        r#"{"name": "x", "changes": [{"slot": "PAIN", "sounds": ["a.wav"]}]}"#,
        "".as_ref()
    )
    .is_err());
}

#[test]
fn finished_files_can_be_shared_as_a_zip() {
    let Some(g) = common::game() else { return };
    let folder = common::Folder::new("zip");
    let report = build_with(
        &spec(r#"[{"slot": "RESIDENT/weather", "mute": true}, {"gun": "Combat Pistol", "mute": true}]"#),
        &g.backup,
        &g.map,
        &g.keys,
        &g.sources(),
        &|_, _| {},
    )
    .unwrap();
    let out = folder.0.join("Quiet.zip");
    let start = Instant::now();
    pack_builder::share::export_files("Quiet", &report, &out).unwrap();
    println!("zipped in {:?}, {} MB", start.elapsed(), out.metadata().unwrap().len() >> 20);
    // What comes out is what the app made, and the app can open it again.
    let start = Instant::now();
    let opened = pack_builder::open::open(&out, &g.backup, &g.map, &g.keys).unwrap();
    println!("opened in {:?}", start.elapsed());
    assert_eq!(opened.name, "Quiet");
    assert!(opened.archives.len() == 2 && opened.archives.iter().all(|a| report.archives.contains(a)));
}
