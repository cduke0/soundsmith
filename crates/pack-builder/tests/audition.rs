//! Previews of events in the game, with and without a pack. They need the
//! same settings as the tests in `game.rs`.

mod common;

use common::{noise, spec, Game};
use gun_map::Role;
use pack_builder::{Audition, Originals, Place, Sources};
use sound_engine::Stereo;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn sources(g: &Game) -> Sources {
    let sources = g.sources();
    sources.serve("test:", Box::new(|id| Ok(noise(id.parse()?))));
    sources
}

fn audition(g: &Game, sources: &Sources, changes: Option<&str>) -> Audition {
    let spec = changes.map(spec);
    Audition::new(spec.as_ref(), &g.backup, g.map.clone(), g.keys.clone(), sources).unwrap()
}

/// How loud a preview is as a whole, in dB.
fn level(s: &Stereo) -> f32 {
    let sum: f64 = s.left.iter().chain(&s.right).map(|v| (*v as f64).powi(2)).sum();
    10.0 * sum.log10() as f32
}

/// How many times the sound gets louder around each start it should have.
fn loud_starts(s: &Stereo, every: f32, until: f32) -> usize {
    let power = |at: f32| {
        let from = ((at.max(0.0)) * s.rate as f32) as usize;
        let part = s.left.iter().zip(&s.right).skip(from).take(s.rate as usize / 200);
        part.map(|(l, r)| l * l + r * r).sum::<f32>()
    };
    let starts = (0..).map(|n| n as f32 * every).take_while(|at| *at < until);
    // The attack is within 20 ms of a start, and louder than what is left of the last one.
    let loudest = |from: f32| (0..4).map(|i| power(from + i as f32 * 0.005)).fold(0.0, f32::max);
    starts.filter(|at| *at == 0.0 || loudest(*at) > 1.2 * power(at - 0.006)).count()
}

fn silent(s: &Stereo) -> bool {
    s.left.iter().chain(&s.right).all(|v| v.abs() < 0.001)
}

#[test]
fn guns_sound_like_the_pack() {
    let Some(g) = common::game() else { return };
    let sources = sources(g);
    let start = Instant::now();
    let game = audition(g, &sources, None);
    let pack = audition(
        g,
        &sources,
        Some(
            r#"[{"gun": "Combat Pistol", "sounds": ["test:0.5"], "clean_shot": true}, {"gun": "AP Pistol", "mute": true}]"#,
        ),
    );
    println!("ready in {:?}", start.elapsed());
    let shot = |a: &Audition, gun: &str, place| a.shot(gun, place, 0).unwrap();
    for place in [Place::Close, Place::Far, Place::Indoor, Place::Suppressed] {
        assert!(!silent(&shot(&game, "Combat Pistol", place)), "{place:?}");
    }
    let (old, new) = (shot(&game, "Combat Pistol", Place::Close), shot(&pack, "Combat Pistol", Place::Close));
    assert_ne!(old.left, new.left);
    // One half-second sound and nothing under it, equally loud in both ears.
    assert!((new.left.len() as f32 / new.rate as f32 - 0.5).abs() < 0.06, "{}", new.left.len());
    let ear = |s: &[f32]| s.iter().map(|v| v * v).sum::<f32>();
    assert!((ear(&new.left) / ear(&new.right) - 1.0).abs() < 0.3);
    // Farther away is quieter, and a gun that was not changed is as it was.
    assert!(level(&shot(&game, "Combat Pistol", Place::Far)) < level(&old) - 3.0);

    // Muting a gun leaves the layers under its shot, which are louder than it is.
    let (off, on) = (shot(&pack, "AP Pistol", Place::Close), shot(&game, "AP Pistol", Place::Close));
    assert!(!silent(&off) && level(&off) < level(&on) - 1.0);
    assert!(game.shot("No such gun", Place::Close, 0).is_err());
    let dlc = game.shot("Compact Grenade Launcher", Place::Close, 0).unwrap_err();
    assert!(format!("{dlc:#}").contains("DLC"), "{dlc:#}");
    let burst = game.burst("Combat MG", Place::Close, 10).unwrap();
    let gap = g.map.gun("Combat MG").unwrap().seconds_between_shots;
    assert!(burst.left.len() as f32 / burst.rate as f32 > gap * 9.0 + 0.1);

    // Later shots and the end of a burst have sounds of their own on some guns.
    let mg = |later| game.start("Combat MG", Place::Close, 0, later).unwrap().unwrap();
    assert_ne!(mg(false).left, mg(true).left);
    let end = game.let_go("Combat MG", Place::Close, 0, 4).unwrap().unwrap();
    assert!(!silent(&end));
    assert!(level(&game.let_go("Combat MG", Place::Far, 0, 4).unwrap().unwrap()) < level(&end) - 6.0);
    assert!(game.let_go("Combat MG", Place::Suppressed, 0, 4).unwrap().is_none());
    assert!(game.let_go("Combat Pistol", Place::Close, 0, 1).unwrap().is_none());
    assert!(game.let_go("No such gun", Place::Close, 0, 1).is_err());
    assert!(game.start("Combat Pistol", Place::Close, 0, true).unwrap().is_none());
    // The sound of held-down fire has a speed of its own, and more starts than there are bullets.
    let ak = g.map.gun("Assault Rifle").unwrap();
    let seconds = |s: &Stereo| s.left.len() as f32 / s.rate as f32;
    let (held, last) = (game.burst("Assault Rifle", Place::Close, 10).unwrap(), 10.0 * ak.seconds_between_shots);
    assert!((last..last + 3.0).contains(&seconds(&held)), "{}", seconds(&held));
    let hits = loud_starts(&held, ak.held[&Role::Shot].every, last);
    assert!(hits >= 18, "{hits} starts are heard");
    // A long burst has more of an echo than a single shot.
    let echo = |starts| game.let_go("Assault Rifle", Place::Close, 0, starts).unwrap().unwrap();
    assert!(seconds(&echo(5)) > seconds(&echo(1)) + 0.2);
    assert_eq!(echo(5).left, echo(30).left);
    // Echoes do not pile up: only the last shot of a burst has one.
    let burst = |change: &str| {
        let text = format!(r#"[{{"slot": "effect/echo", {change}}}]"#);
        audition(g, &sources, Some(&text)).burst("Combat Pistol", Place::Close, 3).unwrap()
    };
    let (with, without) = (burst(r#""sounds": ["test:0.3"]"#), burst(r#""mute": true"#));
    let first = with.left.iter().zip(&without.left).position(|(a, b)| a != b).unwrap() as f32 / with.rate as f32;
    let gap = g.map.gun("Combat Pistol").unwrap().seconds_between_shots;
    assert!((gap * 2.0 - 0.01..gap * 2.0 + 0.5).contains(&first), "{first}");

    let start = Instant::now();
    for take in 0..100 {
        pack.shot("Combat Pistol", Place::Close, take).unwrap();
        game.shot("Combat Pistol", Place::Close, take).unwrap();
    }
    let each = start.elapsed() / 200;
    println!("{each:?} for one shot");
    assert!(each < Duration::from_millis(20));
}

#[test]
fn slots_sound_like_the_pack() {
    let Some(g) = common::game() else { return };
    let sources = sources(g);
    let game = audition(g, &sources, None);
    let quieter = audition(
        g,
        &sources,
        Some(
            r#"[{"slot": "RESIDENT/explosions", "gain_db": -6}, {"slot": "headshot", "sounds": ["test:0.7"]}, {"slot": "RESIDENT/weather", "mute": true}]"#,
        ),
    );
    let event = |a: &Audition, slot: &str| a.event(slot, 0).unwrap();
    let change = level(&event(&quieter, "RESIDENT/explosions")) - level(&event(&game, "RESIDENT/explosions"));
    assert!((change + 6.0).abs() < 0.2, "{change}");
    assert!(silent(&event(&quieter, "resident/weather")) && !silent(&event(&game, "resident/weather")));
    let head = event(&quieter, "headshot").left.len() as f32 / 48_000.0;
    assert!(head >= 0.6, "{head}");

    let mut slots: Vec<String> = ["headshot", "ragdoll", "footsteps"].map(String::from).to_vec();
    slots.extend(g.map.reloads.iter().map(|r| r.slot()));
    slots.extend(g.map.others.iter().map(|o| o.slot()));
    slots.extend(g.map.effects.iter().map(|e| e.slot.clone()));
    for slot in slots {
        assert!((0..4).any(|take| !silent(&game.event(&slot, take).unwrap())), "{slot}");
    }
    assert!(game.event("nonsense", 0).is_err());
    if g.backup.join("PAIN.rpf").exists() {
        assert!((0..4).any(|take| !silent(&game.event("PAIN", take).unwrap())));
        let off = audition(g, &sources, Some(r#"[{"slot": "PAIN", "mute": true}]"#));
        assert!((0..4).all(|take| silent(&off.event("PAIN", take).unwrap())));
    }
}

/// The first screen asks for dozens of sounds at once, most of them in one large file.
#[test]
fn a_file_is_unpacked_once_for_everyone() {
    let Some(g) = common::game() else { return };
    let originals = Originals::open(&g.backup, &g.keys).unwrap();
    let all = std::thread::scope(|scope| {
        let open = || originals.file("resident/weapons", &g.keys).unwrap();
        let threads: Vec<_> = (0..12).map(|_| scope.spawn(open)).collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect::<Vec<_>>()
    });
    assert!(all.iter().all(|f| Arc::ptr_eq(f, &all[0])));
    assert!(originals.file("resident/nothing", &g.keys).is_err());
}
