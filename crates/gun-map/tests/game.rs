//! Tests with a real game. They are skipped unless `SOUNDSMITH_TEST_GAME` is a
//! game folder. Nothing in it is changed.

use gun_map::{Gun, GunMap, Role, SoundRef, Take, Who};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

fn game() -> Option<&'static (PathBuf, GunMap)> {
    static GAME: OnceLock<Option<(PathBuf, GunMap)>> = OnceLock::new();
    let game = GAME.get_or_init(|| {
        let folder = PathBuf::from(std::env::var_os("SOUNDSMITH_TEST_GAME")?);
        let keys = gta_archive::Keys::from_exe(&folder.join("GTA5.exe")).unwrap();
        let map = gun_map::scan(&folder, &keys).unwrap();
        Some((folder, map))
    });
    if game.is_none() {
        println!("skipped: SOUNDSMITH_TEST_GAME is not set");
    }
    game.as_ref()
}

#[test]
fn the_map_survives_being_saved() {
    let Some((folder, map)) = game() else { return };
    let text = serde_json::to_string(map).unwrap();
    let back: GunMap = serde_json::from_str(&text).unwrap();
    assert_eq!(serde_json::to_string(&back).unwrap(), text);
    assert_eq!((back.names.len(), back.events.len()), (map.names.len(), map.events.len()));

    let stamp = gun_map::fingerprint(folder).unwrap();
    assert!(stamp.starts_with(&format!("{}-", gun_map::FORMAT)));
    assert_eq!(gun_map::fingerprint(folder).unwrap(), stamp);
}

/// The slots for new shots were checked in the game, so they must not change by
/// accident. If they change on purpose, delete `picks.txt` and run this again.
#[test]
fn picks_the_same_slots() {
    let Some((folder, map)) = game() else { return };
    // Another version of the game may have other sounds.
    let size = folder.join("update/update.rpf").metadata().unwrap().len();
    let mut now = format!("update.rpf {size}\n");
    for gun in &map.guns {
        writeln!(now, "{}", picks(gun)).unwrap();
    }
    let saved = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/picks.txt");
    if !saved.exists() {
        std::fs::write(&saved, &now).unwrap();
    }
    let saved = std::fs::read_to_string(saved).unwrap();
    if saved.lines().next() != now.lines().next() {
        return println!("skipped: the picks were saved for another version of the game");
    }
    for (now, saved) in now.lines().zip(saved.lines()) {
        assert_eq!(now, saved);
    }
    assert_eq!(now.lines().count(), saved.lines().count());
}

fn picks(gun: &Gun) -> String {
    let name = |s: &SoundRef| format!("{}:{:08x}", s.file.rsplit('/').next().unwrap(), s.id);
    let slots: Vec<String> = gun.shot_slots.iter().map(name).collect();
    let trims: Vec<String> = gun.shot_trims.iter().map(|(s, db)| format!("{} {db:.2} dB", name(s))).collect();
    let fit = &gun.shot_fit;
    let flags = [("gaps", fit.gaps), ("one ear", fit.one_ear), ("plays at end", fit.plays_at_end)];
    let flags: Vec<&str> = flags.iter().filter(|f| f.1).map(|f| f.0).collect();
    format!("{} | {} | {} | {} at once {}", gun.id, slots.join(" "), trims.join(", "), fit.copies, flags.join(", "))
        .trim_end()
        .to_string()
}

fn sane(what: &str, takes: &[Take]) {
    for v in takes.iter().flatten() {
        assert!(v.sound.file.contains('/') && !v.sound.file.starts_with("unknown/"), "{what}: {v:?}");
        assert!((-60.0..=40.0).contains(&v.db) && v.cents.abs() <= 4000.0, "{what}: {v:?}");
        assert!((0.0..10.0).contains(&v.delay) && v.start >= 0.0 && v.fade_in >= 0.0, "{what}: {v:?}");
        assert!((-1.0..=1.0).contains(&v.pan), "{what}: {v:?}");
    }
}

#[test]
fn takes_play_what_the_gun_plays() {
    let Some((_, map)) = game() else { return };
    for gun in &map.guns {
        for (role, takes) in &gun.takes {
            sane(&gun.id, takes);
            let known: BTreeSet<_> = gun.get(Who::You, *role).collect();
            let heard = || takes.iter().flatten().map(|v| &v.sound);
            assert!(heard().all(|s| known.contains(s)), "{} {role:?}", gun.id);
            if *role == Role::Shot {
                assert!(heard().all(|s| gun.fired.contains(s)), "{} plays a shot it does not fire", gun.id);
            }
        }
        // The alien guns make their shots without recordings.
        let shot = gun.takes.get(&Role::Shot).is_some_and(|t| !t.is_empty());
        assert_eq!(shot, !gun.fired.is_empty(), "{}", gun.id);
        for (role, held) in &gun.held {
            assert!((0.02..=0.3).contains(&held.every), "{} {role:?}: {}", gun.id, held.every);
            assert_eq!(held.most.is_some(), *role == Role::Echo, "{} {role:?}", gun.id);
            for takes in [&held.first, &held.later, &held.end] {
                sane(&gun.id, takes);
            }
            assert!(!held.first.is_empty() || !held.later.is_empty(), "{} {role:?}", gun.id);
        }
    }
    // Read by hand from the game's settings.
    let every = |name: &str, role| map.gun(name).unwrap().held.get(&role).map(|h| (h.every * 1000.0).round());
    for (name, shot, suppressed) in [
        ("Assault Rifle", Some(77.0), Some(86.0)),
        ("Advanced Rifle", Some(86.0), Some(77.0)),
        ("Carbine Rifle", Some(86.0), Some(86.0)),
        ("Micro SMG", Some(55.0), Some(65.0)),
        ("Combat MG", Some(107.0), None),
        ("Minigun", Some(60.0), None),
        ("Combat Pistol", None, None),
        ("Pump Shotgun", None, None),
    ] {
        assert_eq!((every(name, Role::Shot), every(name, Role::Suppressed)), (shot, suppressed), "{name}");
    }
    assert_eq!(map.gun("Assault Rifle").unwrap().held[&Role::Echo].most, Some(5));
    for r in &map.reloads {
        sane(&r.slot(), &r.takes);
        assert!(!r.takes.is_empty(), "{}", r.slot());
        let usual = |t: &Take| t.iter().any(|v| r.sounds.contains(&v.sound));
        assert!(r.takes.iter().any(usual), "{}", r.slot());
    }
    for o in &map.others {
        sane(&o.slot(), &o.takes);
        assert!(!o.takes.is_empty(), "{}", o.slot());
    }
    for event in ["headshot", "ragdoll", "footsteps", "footsteps/concrete", "footsteps/grass"] {
        assert!(!map.events[event].is_empty(), "{event}");
    }
    map.events.iter().for_each(|(name, takes)| sane(name, takes));
}

#[test]
fn effects_do_not_get_in_the_way() {
    let Some((_, map)) = game() else { return };
    let slots: Vec<&str> = map.effects.iter().map(|e| e.slot.trim_start_matches("effect/")).collect();
    let expected = [
        "body_hits",
        "melee_hits",
        "bullet_impacts",
        "bullet_whizz",
        "shell_casings",
        "echo",
        "distance",
        "indoor",
        "suppressed",
        "clothing",
        "vehicle_impacts",
    ];
    assert_eq!(slots, expected);

    let shots: BTreeSet<&SoundRef> = map.guns.iter().flat_map(|g| &g.shot_slots).collect();
    let reloads: BTreeSet<&SoundRef> = map.reloads.iter().flat_map(|r| &r.sounds).collect();
    let mut owner: BTreeMap<&SoundRef, &str> = BTreeMap::new();
    for e in &map.effects {
        assert!(!e.play.is_empty() && !e.takes.is_empty() && e.play.is_disjoint(&e.quiet), "{}", e.slot);
        sane(&e.slot, &e.takes);
        for s in e.play.iter().chain(&e.quiet) {
            assert!(s.in_pack() && map.used.contains(s), "{} {s:?}", e.slot);
            assert!(!shots.contains(s) && !reloads.contains(s), "{} takes {s:?} from a gun", e.slot);
        }
        for s in &e.play {
            assert_eq!(owner.insert(s, &e.slot), None, "{s:?}");
        }
        // A new sound is heard in the examples.
        assert!(e.takes.iter().flatten().any(|v| e.play.contains(&v.sound)), "{}", e.slot);
    }
}

#[test]
fn most_sounds_have_a_name() {
    let Some((_, map)) = game() else { return };
    let named = map.used.iter().filter(|s| map.describe(s).is_some()).count();
    assert!(named * 100 >= map.used.len() * 85, "{named} of {}", map.used.len());
    let name = |file: &str, sound: &str| {
        map.describe(&SoundRef { file: file.into(), id: gta_audio::sound_id(sound) }).unwrap_or_default()
    };
    assert_eq!(name("resident/collision", "BULLET_IMPACT_GORE_1"), "Body hit");
    assert_eq!(name("resident/feet_materials", "JW_GRASS_TOE_WALK_01"), "Footstep: grass");
    let pistol = map.gun("Combat Pistol").unwrap();
    let own = pistol.shot_slots.iter().find(|s| s.file.starts_with("weapons_player/")).unwrap();
    assert_eq!(map.describe(own).unwrap(), "Combat Pistol shot");
}
