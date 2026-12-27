//! Opens packs that this app built, and checks that the same changes come
//! back. Needs a real game, like the tests in `game.rs`.

mod common;

use common::{noise, spec, tone, Folder};
use gta_archive::Archive;
use gta_audio::{Awc, Sound};
use gun_map::SoundRef;
use pack_builder::open::{open, Changed, Opened};
use pack_builder::spec::{Change, Source};
use pack_builder::{build_with, vanilla, PackSpec, Report, Sources};
use sound_engine::Clip;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

fn write(folder: &Path, report: &Report) {
    for (name, data) in &report.archives {
        std::fs::write(folder.join(name), data).unwrap();
    }
}

type Saved = Arc<Mutex<Vec<Sound>>>;

/// `test:0.5` is noise of that length, `tone:0.5` a tone, and `saved:3` a
/// sound out of an opened pack.
fn sources() -> (Sources, Saved) {
    let sources = common::game().unwrap().sources();
    sources.serve("test:", Box::new(|id| Ok(noise(id.parse()?))));
    sources.serve("tone:", Box::new(|id| Ok(tone(id.parse()?))));
    let saved: Saved = Arc::default();
    let shelf = saved.clone();
    sources.serve("saved:", Box::new(move |id| Ok(Clip::from_sound(&shelf.lock().unwrap()[id.parse::<usize>()?]))));
    (sources, saved)
}

fn build(changes: &str, sources: &Sources) -> Report {
    build_spec(&spec(changes), sources)
}

fn build_spec(spec: &PackSpec, sources: &Sources) -> Report {
    let g = common::game().unwrap();
    build_with(spec, &g.backup, &g.map, &g.keys, sources, &|_, _| {}).unwrap()
}

fn open_report(report: &Report) -> Opened {
    let g = common::game().unwrap();
    let folder = Folder::new("open");
    write(&folder.0, report);
    let start = Instant::now();
    let opened = open(&folder.0, &g.backup, &g.map, &g.keys).unwrap();
    println!("opened in {:?}", start.elapsed());
    for g in &opened.groups {
        let what = match &g.change {
            Changed::Sounds(n) => {
                n.iter().take(6).map(|n| opened.sounds[*n].0.as_str()).collect::<Vec<_>>().join(" | ")
            }
            other => format!("{other:?}"),
        };
        println!("  {:28} {:40} {what}", g.target, g.label.chars().take(40).collect::<String>());
    }
    println!("  {:?}", opened.problems);
    opened
}

fn changes(opened: &Opened, targets: Option<&[String]>, saved: &Saved) -> Vec<Change> {
    let mut save = |_, _: &str, sound: &Sound| {
        let mut saved = saved.lock().unwrap();
        saved.push(sound.clone());
        Ok(format!("saved:{}", saved.len() - 1))
    };
    opened.changes(targets, &mut save).unwrap()
}

fn used(file: &str, id: u32) -> bool {
    let used = &common::game().unwrap().map.used;
    let covered = used.iter().any(|s| s.file == file);
    !covered || used.contains(&SoundRef { file: file.into(), id })
}

/// Every sound of a finished pack that the game can play. The builder may
/// silence the others to make room.
fn sounds(report: &Report) -> BTreeMap<(String, u32), Sound> {
    let g = common::game().unwrap();
    let mut all = BTreeMap::new();
    for (name, data) in &report.archives {
        for f in Archive::parse(data, name, &g.keys).unwrap().files {
            let file = format!("{}/{}", name, f.name).to_lowercase().replace(".rpf", "").replace(".awc", "");
            for s in Awc::parse(&f.data, &g.keys.awc).unwrap().streams {
                if let Some(sound) = s.sound().ok().filter(|_| used(&file, s.id)) {
                    all.insert((f.name.clone(), s.id), sound);
                }
            }
        }
    }
    all
}

/// How much of a sound is something else in the other one, from 0 to 1.
fn difference(a: &Sound, b: &Sound) -> f64 {
    // Each build may store sounds it does not change at another rate.
    let rate = a.rate.min(b.rate);
    let at_rate = |s: &Sound| Clip::from_sound(s).at_rate(rate).into_owned();
    let (a, b) = (at_rate(a), at_rate(b));
    let at = |s: &[f32], i: usize| s.get(i).copied().unwrap_or(0.0) as f64;
    let len = a.len().max(b.len());
    let sum = |f: &dyn Fn(usize) -> f64| (0..len).map(|i| f(i).powi(2)).sum::<f64>();
    let all = sum(&|i| at(&a, i)).max(sum(&|i| at(&b, i)));
    // Peaks under 300 of 32768 count as silence.
    if (0..len).all(|i| at(&a, i).abs().max(at(&b, i).abs()) < 0.01) {
        0.0
    } else {
        (sum(&|i| at(&a, i) - at(&b, i)) / all).sqrt()
    }
}

/// Builds the pack, opens it, builds it again from what came back, and
/// compares every sound. Gives back the changes that were found.
fn round_trip(text: &str) -> Vec<Change> {
    let (sources, saved) = sources();
    let first = build(text, &sources);
    let opened = open_report(&first);
    assert!(opened.problems.is_empty(), "{:?}", opened.problems);
    assert_eq!(opened.archives.len(), first.archives.len());
    assert!(opened.archives.iter().all(|a| first.archives.contains(a)));
    let changes = changes(&opened, None, &saved);
    let again = PackSpec { name: "Again".into(), changes: changes.clone(), folder: Default::default() };
    // It must also be a valid pack file.
    let again = PackSpec::parse(&serde_json::to_string(&again).unwrap(), Path::new("")).unwrap();
    let second = build_spec(&again, &sources);
    let (a, b) = (sounds(&first), sounds(&second));
    assert_eq!(a.len(), b.len(), "other archives changed");
    let mut wrong = 0;
    for (id, x) in &a {
        let off = difference(x, &b[id]);
        if off > 0.2 {
            println!("{id:X?} is off by {off:.2}, {} Hz and {} Hz", x.rate, b[id].rate);
            wrong += 1;
        }
    }
    assert_eq!(wrong, 0, "sounds came out different");
    changes
}

fn slots(changes: &[Change]) -> Vec<&str> {
    changes.iter().filter_map(|c| c.slot.as_deref()).collect()
}

#[test]
fn slots_come_back() {
    if common::game().is_none() {
        return;
    }
    let found = round_trip(
        r#"[
            {"slot": "headshot", "sounds": ["test:1.0"]},
            {"slot": "ragdoll", "sounds": ["test:0.8", "test:0.7", "tone:0.4"]},
            {"slot": "footsteps", "sounds": ["test:0.1", "test:0.11", "test:0.12"]},
            {"slot": "reload/rifles/mag_in", "sounds": ["test:0.3"]},
            {"slot": "reload/pistols/action", "mute": true},
            {"slot": "RESIDENT/explosions", "gain_db": -6},
            {"slot": "RESIDENT/weather", "mute": true},
            {"slot": "RESIDENT/vehicles", "gain_db": 8},
            {"slot": "RESIDENT/doors", "only": ["0x00000000"], "mute": true}
        ]"#
        .replace(r#""0x00000000""#, &format!("\"0x{:08X}\"", a_sound("resident/doors")))
        .as_str(),
    );
    let names = slots(&found);
    println!("{names:?}");
    for slot in [
        "headshot",
        "ragdoll",
        "footsteps",
        "reload/pistols/action",
        "RESIDENT/explosions",
        "RESIDENT/weather",
        "RESIDENT/vehicles",
        "RESIDENT/doors",
    ] {
        assert_eq!(names.iter().filter(|n| **n == slot).count(), 1, "{slot}");
    }
    let get = |slot: &str| found.iter().find(|c| c.slot.as_deref() == Some(slot)).unwrap();
    assert_eq!(get("ragdoll").sounds.len(), 3);
    assert_eq!(get("footsteps").sounds.len(), 3);
    assert!(get("headshot").only.is_empty() && get("footsteps").only.is_empty());
    assert_eq!(get("RESIDENT/explosions").gain_db, Some(-6.0));
    assert_eq!(get("RESIDENT/vehicles").gain_db, Some(8.0));
    assert_eq!(get("RESIDENT/doors").only.len(), 1);
}

fn a_sound(file: &str) -> u32 {
    let g = common::game().unwrap();
    let originals = g.sources().originals(&g.backup, &g.keys).unwrap();
    let name = file;
    let file = originals.file(file, &g.keys).unwrap();
    let loud =
        |s: &&gta_audio::Stream| used(name, s.id) && s.sound().is_ok_and(|s| s.samples.iter().any(|v| v.abs() > 9000));
    let found = file.awc.streams.iter().find(loud).unwrap().id;
    found
}

#[test]
fn guns_come_back() {
    let Some(g) = common::game() else { return };
    let found = round_trip(
        r#"[
            {"gun": "Combat Pistol", "sounds": ["test:0.5"], "clean_shot": true},
            {"gun": "Assault Rifle", "sounds": ["tone:0.4"]},
            {"gun": "Carbine Rifle", "sounds": ["test:0.6"]},
            {"gun": "Heavy Sniper", "sounds": ["test:0.7"]}
        ]"#,
    );
    let of = |name: &str| {
        let id = &g.map.gun(name).unwrap().id;
        found.iter().find(|c| c.gun.as_ref() == Some(id)).unwrap_or_else(|| panic!("{name} is not in {found:#?}"))
    };
    for name in ["Combat Pistol", "Assault Rifle", "Carbine Rifle", "Heavy Sniper"] {
        assert_eq!(of(name).sounds.len(), 1, "{name}");
    }
    assert!(of("Combat Pistol").clean_shot);
}

#[test]
fn a_whole_class_comes_back() {
    if common::game().is_none() {
        return;
    }
    let found =
        round_trip(r#"[{"class": "pistols", "sounds": ["test:0.5"]}, {"slot": "others/rifles", "gain_db": 4}]"#);
    println!("{:?} {:?}", found.iter().filter_map(|c| c.gun.as_deref()).collect::<Vec<_>>(), slots(&found));
    let sounds: std::collections::BTreeSet<_> = found.iter().flat_map(|c| &c.sounds).flat_map(Source::ids).collect();
    assert_eq!(sounds.len(), 1, "one sound came back as several");
}

/// Muted and turned up guns, one part of an opened pack, and screams.
#[test]
fn volumes_come_back() {
    let Some(g) = common::game() else { return };
    let mut text = String::from(
        r#"[
            {"gun": "Combat Pistol", "mute": true},
            {"slot": "WEAPONS_PLAYER/snp_heavy", "gain_db": -5},
            {"slot": "others/pistols", "mute": true},
            {"slot": "ragdoll", "gain_db": 6},
            {"slot": "footsteps", "only": ["0x00000000"], "sounds": ["test:0.1"]}"#,
    )
    .replace("0x00000000", &format!("0x{:08X}", a_sound("resident/feet_materials")));
    if g.backup.join("PAIN.rpf").exists() {
        text += r#", {"slot": "PAIN", "gain_db": -9}"#;
    }
    let found = round_trip(&(text + "]"));
    let names = slots(&found);
    for slot in ["others/pistols", "ragdoll", "footsteps"] {
        assert_eq!(names.iter().filter(|n| **n == slot).count(), 1, "{slot}");
    }
    assert!(found.iter().any(|c| c.mute && c.gun.as_deref() == Some("WEAPON_COMBATPISTOL")));
    if g.backup.join("PAIN.rpf").exists() {
        assert!(found.iter().any(|c| c.slot.as_deref() == Some("PAIN") && c.gain_db == Some(-9.0)));
    }
}

#[test]
fn effects_come_back() {
    let Some(g) = common::game() else { return };
    let effects: Vec<_> = g.map.effects.iter().filter(|e| e.slot != "effect/distance").collect();
    if effects.is_empty() {
        return;
    }
    for (part, change) in
        [r#""mute": true"#, r#""gain_db": -8"#, r#""sounds": ["test:0.3", "test:0.2"]"#].iter().enumerate()
    {
        // All of them at once, except that some can only change in volume.
        let some: Vec<_> = effects.iter().filter(|e| part < 2 || !e.play.is_empty()).collect();
        let text = some.iter().map(|e| format!(r#"{{"slot": "{}", {change}}}"#, e.slot)).collect::<Vec<_>>().join(",");
        let found = round_trip(&format!("[{text}]"));
        let names = slots(&found);
        println!(
            "{} of {} came back by name",
            some.iter().filter(|e| names.contains(&e.slot.as_str())).count(),
            some.len()
        );
        assert!(names.contains(&"effect/body_hits") && names.contains(&"effect/bullet_impacts"), "{names:?}");
    }
}

/// Another way to make packs: only the gun's own file is changed, everything
/// is copied everywhere, and some sounds are in places the game never plays.
#[test]
fn packs_from_other_tools_can_be_opened() {
    let Some(g) = common::game() else { return };
    let (sources, saved) = sources();
    let archive = |name: &str, work: &dyn Fn(&str, &mut Awc)| {
        let mut archive = Archive::parse(&std::fs::read(g.backup.join(name)).unwrap(), name, &g.keys).unwrap();
        for f in &mut archive.files {
            let mut awc = Awc::parse(&f.data, &g.keys.awc).unwrap();
            let before = awc.clone();
            work(&f.name.to_lowercase().replace(".awc", ""), &mut awc);
            if awc.streams != before.streams {
                f.data = awc.write(None).unwrap();
            }
        }
        (name.to_string(), archive.write(&g.keys).unwrap())
    };
    let (shot, step, head) = (noise(0.4).to_sound(), noise(0.1).to_sound(), tone(0.5).to_sound());
    let gun = g.map.gun("Combat Pistol").unwrap();
    let own: Vec<_> = gun.main_shot().into_iter().collect();
    let guns = archive("WEAPONS_PLAYER.rpf", &|file, awc| {
        for s in own.iter().filter(|s| s.file.ends_with(&format!("/{file}"))) {
            awc.replace(s.id, &shot).unwrap();
        }
    });
    let rest = archive("RESIDENT.rpf", &|file, awc| match file {
        "feet_materials" => {
            let ids: Vec<u32> = awc.streams.iter().map(|s| s.id).collect();
            // It forgot a few.
            ids.iter().skip(9).for_each(|id| awc.replace(*id, &step).unwrap());
        }
        "collision" => (1..=11).for_each(|n| awc.replace(gta_audio::sound_id(&format!("BREAK_{n}")), &head).unwrap()),
        _ => {}
    });
    let report = Report { changed: vec![], files: vec![], notes: vec![], archives: vec![guns, rest] };
    let opened = open_report(&report);
    // The tool did not look at the sizes, and that is all there is to say.
    let [large] = &opened.problems[..] else { panic!("{:?}", opened.problems) };
    assert!(large.contains("larger than the game has room for"), "{large}");
    assert_eq!(opened.archives.len(), 2, "it can still go in as it is");
    let targets: Vec<_> = opened.groups.iter().map(|g| g.target.as_str()).collect();
    assert_eq!(targets, ["WEAPON_COMBATPISTOL", "headshot", "footsteps"]);
    assert!(opened
        .groups
        .iter()
        .all(|g| g.change == Changed::Sounds(vec![0]) || matches!(&g.change, Changed::Sounds(n) if n.len() == 1)));
    assert_eq!(
        opened.sounds.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(),
        ["Combat Pistol", "Headshot", "Footsteps"]
    );
    assert_eq!([&*opened.sounds[0].1, &*opened.sounds[1].1, &*opened.sounds[2].1], [&shot, &head, &step]);

    // Only one part of it.
    let some = changes(&opened, Some(&["headshot".to_string()]), &saved);
    assert!(some.iter().all(|c| c.slot.is_some()) && saved.lock().unwrap().len() == 1, "{some:?}");
    let all = changes(&opened, None, &saved);
    let spec = PackSpec { name: "Again".into(), changes: all, folder: Default::default() };
    let again = sounds(&build_spec(&spec, &sources));
    let first = own.iter().find(|s| gun.shot_slots.contains(s)).unwrap();
    let file = first.file.trim_start_matches("weapons_player/");
    let shot_again = again.iter().find(|((f, id), _)| *id == first.id && f.to_lowercase().starts_with(file)).unwrap().1;
    assert!(difference(shot_again, &shot) < 0.05 || gun.shot_trims.iter().any(|t| t.0 == *first));
}

#[test]
fn incomplete_packs_say_so() {
    let Some(g) = common::game() else { return };
    let folder = Folder::new("incomplete");
    let (sources, _) = sources();
    let report = build(r#"[{"slot": "RESIDENT/weather", "mute": true}]"#, &sources);
    let (name, data) = &report.archives[0];
    let open = || open(&folder.0, &g.backup, &g.map, &g.keys).unwrap();

    std::fs::write(folder.0.join(name), &data[..data.len() / 2]).unwrap();
    let opened = open();
    println!("{:?}", opened.problems);
    assert!(opened.archives.is_empty() && !opened.problems.is_empty());

    std::fs::write(folder.0.join(name), std::fs::read(g.backup.join(name)).unwrap()).unwrap();
    let opened = open();
    assert!(opened.groups.is_empty() && opened.problems[0].contains("the game's own"), "{:?}", opened.problems);

    // The other archive under this name.
    std::fs::write(folder.0.join(name), std::fs::read(g.backup.join("WEAPONS_PLAYER.rpf")).unwrap()).unwrap();
    let opened = open();
    println!("{:?}", opened.problems);
    assert!(opened.archives.is_empty() && !opened.problems.is_empty());
}

/// A pack made so well that it passes as an original, next to a file of another
/// version of the game.
#[test]
fn what_is_left_out_is_told() {
    let Some(g) = common::game() else { return };
    let folder = Folder::new("left-out");
    // Encrypted again like the game does it.
    let sealed = |name: &str, step: i16| {
        let mut archive = Archive::parse(&std::fs::read(g.backup.join(name)).unwrap(), name, &g.keys).unwrap();
        let used = |file: &str, id: u32| {
            let file =
                format!("{}/{}", name.to_lowercase().replace(".rpf", ""), file.to_lowercase().replace(".awc", ""));
            g.map.used.contains(&SoundRef { file, id })
        };
        let (at, mut awc, id) = (0..archive.files.len())
            .find_map(|at| {
                let awc = Awc::parse(&archive.files[at].data, &g.keys.awc).ok()?;
                let id = awc
                    .streams
                    .iter()
                    .find(|s| {
                        s.is_plain().unwrap_or(false) && used(&archive.files[at].name, s.id) && awc.was_encrypted
                    })?
                    .id;
                Some((at, awc, id))
            })
            .unwrap();
        let mut sound = awc.stream(id).unwrap().sound().unwrap();
        sound.samples.iter_mut().enumerate().for_each(|(i, s)| *s = if i % 50 < 25 { step } else { -step });
        awc.replace(id, &sound).unwrap();
        archive.files[at].data = awc.write(Some(&g.keys.awc)).unwrap();
        archive.write(&g.keys).unwrap()
    };
    let install = |opened: &Opened| opened.to_install().map(|a| a.0.clone()).collect::<Vec<_>>();
    let guns = sealed("WEAPONS_PLAYER.rpf", 9000);
    vanilla::looks_original("WEAPONS_PLAYER.rpf", &guns, &g.keys).expect("it has to pass for this test");
    std::fs::write(folder.0.join("WEAPONS_PLAYER.rpf"), &guns).unwrap();
    std::fs::copy(g.backup.join("RESIDENT.rpf"), folder.0.join("RESIDENT.rpf")).unwrap();
    let open = || open(&folder.0, &g.backup, &g.map, &g.keys).unwrap();
    let opened = open();
    // It has changes, so it goes in, however good it looks. The other has none.
    assert_eq!(
        (opened.groups.len(), opened.archives.len(), install(&opened)),
        (1, 2, vec!["WEAPONS_PLAYER.rpf".into()])
    );
    assert!(opened.problems.is_empty(), "{:?}", opened.problems);

    // This one was an original of the player's game before, so it stays out.
    let rest = sealed("RESIDENT.rpf", 8000);
    std::fs::write(folder.0.join("RESIDENT.rpf"), &rest).unwrap();
    vanilla::origin(&folder.0, "RESIDENT.rpf", Some(&g.keys)).unwrap();
    let opened = open();
    assert_eq!(install(&opened), ["WEAPONS_PLAYER.rpf"]);
    let [problem] = &opened.problems[..] else { panic!("{:?}", opened.problems) };
    assert!(problem.starts_with("RESIDENT.rpf in it looks like the game's own"), "{problem}");
}

#[test]
fn files_the_game_has_no_room_for_are_named() {
    let Some(g) = common::game() else { return };
    let gun = g.map.gun("Micro SMG").unwrap();
    let slot = gun.shot_slots.iter().find(|s| s.file.starts_with("weapons_player/")).unwrap();
    let name = "WEAPONS_PLAYER.rpf";
    let with = |seconds: f32| {
        let mut archive = Archive::parse(&std::fs::read(g.backup.join(name)).unwrap(), name, &g.keys).unwrap();
        let own = format!("{}.awc", slot.file.rsplit('/').next().unwrap());
        let file = archive.file_mut(&own).unwrap();
        let mut awc = Awc::parse(&file.data, &g.keys.awc).unwrap();
        awc.replace(slot.id, &noise(seconds).to_sound()).unwrap();
        file.data = awc.write(None).unwrap();
        let archives = vec![(name.to_string(), archive.write(&g.keys).unwrap())];
        open_report(&Report { changed: vec![], files: vec![], notes: vec![], archives })
    };
    let large = with(8.0);
    assert!(
        large.problems.len() == 1 && large.problems[0].contains("silent in the game: shot"),
        "{:?}",
        large.problems
    );
    assert!(large.problems[0].contains("Micro SMG"), "{:?}", large.problems);
    // It can still go in as it is, and its sounds can be used.
    assert!(large.archives.len() == 1 && !large.groups.is_empty());
    assert!(with(0.1).problems.is_empty());
}

/// An archive the way OpenIV saves it: nothing in it is encrypted.
fn plain_archive(archive: &Archive) -> Vec<u8> {
    const BLOCK: usize = 512;
    let mut names = vec![0u8];
    let mut list = Vec::new();
    let count = archive.files.len() as u32 + 1;
    let folder = [0u32, 0x7FFF_FF00, 1, archive.files.len() as u32];
    list.extend(folder.iter().flat_map(|n| n.to_le_bytes()));
    let start: usize = 16 + archive.files.iter().map(|f| 16 + f.name.len() + 1).sum::<usize>() + 17;
    let mut body = Vec::new();
    for f in &archive.files {
        let block = (start.div_ceil(BLOCK) * BLOCK + body.len()) / BLOCK;
        list.extend((names.len() as u16).to_le_bytes());
        list.extend([0; 3]);
        list.extend(&(block as u32).to_le_bytes()[..3]);
        list.extend((f.data.len() as u32).to_le_bytes());
        list.extend([0; 4]);
        names.extend(f.name.bytes().chain([0]));
        body.extend(&f.data);
        body.resize(body.len().div_ceil(BLOCK) * BLOCK, 0);
    }
    let mut out = Vec::new();
    for n in [0x5250_4637, count, names.len() as u32, 0x4E45_504F] {
        out.extend(n.to_le_bytes());
    }
    out.extend(list);
    out.extend(names);
    out.resize(start.div_ceil(BLOCK) * BLOCK, 0);
    out.extend(body);
    out
}

#[test]
fn archives_without_encryption_are_made_right() {
    let Some(g) = common::game() else { return };
    let (sources, _) = sources();
    let report = build(r#"[{"gun": "Combat Pistol", "sounds": ["test:0.3"]}]"#, &sources);
    let plain = report.archives.iter().map(|(name, data)| {
        let data = plain_archive(&Archive::parse(data, name, &g.keys).unwrap());
        assert!(!Archive::is_encrypted(&data));
        (name.clone(), data)
    });
    let opened = open_report(&Report { archives: plain.collect(), changed: vec![], files: vec![], notes: vec![] });
    assert!(opened.problems.is_empty() && opened.archives.len() == report.archives.len());
    for (name, data) in &opened.archives {
        assert!(Archive::is_encrypted(data), "{name}");
        let files = |data: &[u8]| -> Vec<_> {
            let archive = Archive::parse(data, name, &g.keys).unwrap();
            archive.files.into_iter().map(|f| (f.name, f.data)).collect()
        };
        assert!(files(data) == files(&report.archives.iter().find(|a| a.0 == *name).unwrap().1), "{name}");
    }
    assert_eq!(opened.groups[0].target, "WEAPON_COMBATPISTOL");
}
