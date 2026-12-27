//! Backups, installing and restoring, each in a small copy of a real game.
//! They need the same settings as the tests in `game.rs`.

mod common;

use common::{noise, spec, Folder, Game};
use gta_archive::Archive;
use gta_audio::Awc;
use pack_builder::backup::{ensure_backup, ensure_backup_of, import_backup, originals_of, NoOriginal, Unsure};
use pack_builder::install::{install, installed, restore, running, status, Installed, PainLeft};
use pack_builder::vanilla::{self, origin, sha1_hex, Origin};
use pack_builder::{build_with, ARCHIVES, MANAGED, PAIN};
use std::path::{Path, PathBuf};

/// Nothing can be installed while the player has the game open.
fn ready() -> Option<&'static Game> {
    if !running().is_empty() {
        println!("skipped, because the game is running");
        return None;
    }
    common::game()
}

fn sfx(game: &Folder) -> PathBuf {
    vanilla::sfx_folder(&game.0)
}

fn hash(path: &Path) -> String {
    sha1_hex(&std::fs::read(path).unwrap())
}

/// An archive as a game update could have it: one sound is a bit different,
/// and everything is encrypted the way Rockstar does.
fn updated(g: &Game, name: &str, step: i16) -> Vec<u8> {
    let mut archive = Archive::parse(&std::fs::read(g.backup.join(name)).unwrap(), name, &g.keys).unwrap();
    let mut awc = Awc::parse(&archive.files[0].data, &g.keys.awc).unwrap();
    let stream = awc.streams.iter().find(|s| s.is_plain().unwrap_or(false)).unwrap();
    let (id, mut sound) = (stream.id, stream.sound().unwrap());
    sound.samples.iter_mut().step_by(100).for_each(|s| *s = s.saturating_add(step));
    awc.replace(id, &sound).unwrap();
    archive.files[0].data = awc.write(Some(&g.keys.awc)).unwrap();
    archive.write(&g.keys).unwrap()
}

/// A game update always comes with a new program.
fn new_program(game: &Folder) {
    let path = game.0.join("GTA5.exe");
    let mut exe = std::fs::read(&path).unwrap();
    exe.push(0);
    std::fs::write(path, exe).unwrap();
}

#[test]
fn unknown_originals_are_recognised_by_how_they_are_made() {
    let Some(g) = common::game() else { return };
    let game = g.copy("likely");
    for name in MANAGED {
        if !sfx(&game).join(name).exists() {
            continue;
        }
        let known = std::fs::read(sfx(&game).join(name)).unwrap();
        assert_eq!(origin(&sfx(&game), name, None).unwrap().0, Origin::Known, "{name}");
        let start = std::time::Instant::now();
        vanilla::looks_original(name, &known, &g.keys).unwrap();
        println!("{name} tested in {:?}", start.elapsed());

        let new = updated(g, name, 3);
        assert!(!vanilla::is_vanilla(name, &new), "not tested yet");
        std::fs::write(sfx(&game).join(name), &new).unwrap();
        assert_eq!(origin(&sfx(&game), name, None).unwrap().0, Origin::Likely, "{name}");
        assert!(vanilla::is_vanilla(name, &new));

        // The same change the way packs do it: the sound file is left plain.
        let mut archive = Archive::parse(&new, name, &g.keys).unwrap();
        let awc = Awc::parse(&archive.files[0].data, &g.keys.awc).unwrap();
        archive.files[0].data = awc.write(None).unwrap();
        let plain = archive.write(&g.keys).unwrap();
        assert!(vanilla::looks_original(name, &plain, &g.keys).is_err());
        std::fs::write(sfx(&game).join(name), &plain).unwrap();
        assert_eq!(origin(&sfx(&game), name, None).unwrap().0, Origin::Changed, "{name}");
        // One sound file fewer, and the wrong archive.
        let mut fewer = Archive::parse(&new, name, &g.keys).unwrap();
        fewer.files.pop();
        assert!(fewer.write(&g.keys).map_or(true, |d| vanilla::looks_original(name, &d, &g.keys).is_err()));
        let other = if name == PAIN { ARCHIVES[0] } else { PAIN };
        assert!(vanilla::looks_original(other, &known, &g.keys).is_err());
    }
}

#[test]
fn a_game_update_gets_a_backup_of_its_own() {
    let Some(g) = common::game() else { return };
    let game = g.copy("update");
    let root = game.0.join("backup");
    let first = ensure_backup(&game.0, &root).unwrap();
    assert_eq!(originals_of(&game.0, &root).unwrap(), first.clone());
    let old = hash(&first.join("RESIDENT.rpf"));

    // It looks original, but the program is the same. That could be a pack, or
    // the rest of an update, so nothing is decided without the player.
    let rest = updated(g, "RESIDENT.rpf", 5);
    std::fs::write(sfx(&game).join("RESIDENT.rpf"), &rest).unwrap();
    let error = ensure_backup(&game.0, &root).unwrap_err();
    assert!(error.downcast_ref::<Unsure>().is_some(), "{error:#}");
    assert_eq!(hash(&first.join("RESIDENT.rpf")), old);
    if running().is_empty() {
        restore(&game.0, &root).unwrap();
    }
    assert_eq!(hash(&sfx(&game).join("RESIDENT.rpf")), sha1_hex(&rest), "it may be the player's only copy");
    import_backup(&game.0, &sfx(&game), &root, None).unwrap();
    assert_eq!(hash(&first.join("RESIDENT.rpf")), sha1_hex(&rest));
    assert_eq!(hash(&first.join("before-update/RESIDENT.rpf")), old);

    // An update, while the other archive has someone's pack in it.
    let new = updated(g, "RESIDENT.rpf", 7);
    std::fs::write(sfx(&game).join("RESIDENT.rpf"), &new).unwrap();
    let guns = std::fs::read(sfx(&game).join("WEAPONS_PLAYER.rpf")).unwrap();
    let mut pack = guns.clone();
    pack.extend(b"ADAT");
    std::fs::write(sfx(&game).join("WEAPONS_PLAYER.rpf"), pack).unwrap();
    new_program(&game);
    let error = ensure_backup(&game.0, &root).unwrap_err();
    assert!(error.downcast_ref::<NoOriginal>().is_some(), "{error:#}");
    assert!(error.to_string().contains("The game was updated, but WEAPONS_PLAYER.rpf"), "{error}");
    assert_eq!(hash(&first.join("RESIDENT.rpf")), sha1_hex(&rest));

    // The launcher put it right.
    std::fs::write(sfx(&game).join("WEAPONS_PLAYER.rpf"), guns).unwrap();
    let second = ensure_backup(&game.0, &root).unwrap();
    assert_ne!(first, second);
    assert_eq!(hash(&second.join("RESIDENT.rpf")), sha1_hex(&new));
    assert_eq!(hash(&first.join("RESIDENT.rpf")), sha1_hex(&rest));
    assert_eq!(originals_of(&game.0, &root).unwrap(), second.clone());
    let list = std::fs::read_to_string(root.join("originals.json")).unwrap();
    assert!(list.contains(&sha1_hex(&new)), "it would be forgotten after a restart");
    // And it can be built from.
    let sounds = spec(r#"[{"slot": "RESIDENT/weather", "mute": true}]"#);
    build_with(&sounds, &second, &g.map, &g.keys, &g.sources(), &|_, _| {}).unwrap();
}

#[test]
fn an_update_of_the_screams_is_noticed_without_asking_for_them() {
    let Some(g) = common::game() else { return };
    if !g.backup.join(PAIN).exists() {
        return;
    }
    let game = g.copy("new-screams");
    let root = game.0.join("backup");
    ensure_backup_of(&game.0, &root, &MANAGED).unwrap();
    let new = updated(g, PAIN, 23);
    std::fs::write(sfx(&game).join(PAIN), &new).unwrap();
    new_program(&game);
    // Like the start of the app, which only asks for the other two.
    let backup = ensure_backup(&game.0, &root).unwrap();
    assert_eq!(hash(&backup.join(PAIN)), sha1_hex(&new));
}

#[test]
fn a_backup_without_its_list_is_still_good() {
    let Some(g) = common::game() else { return };
    let game = g.copy("no-list");
    let root = game.0.join("backup");
    // Of a version that is not on the list of known ones, so it has to be tested.
    let new = updated(g, "WEAPONS_PLAYER.rpf", 17);
    std::fs::write(sfx(&game).join("WEAPONS_PLAYER.rpf"), &new).unwrap();
    let backup = ensure_backup(&game.0, &root).unwrap();
    let list = root.join("originals.json");
    let text = std::fs::read_to_string(&list).unwrap();
    assert!(text.contains(&sha1_hex(&new)));
    std::fs::write(&list, "{ half").unwrap();
    assert_eq!(originals_of(&game.0, &root).unwrap(), backup);
    ensure_backup(&game.0, &root).unwrap();
    assert!(std::fs::read_to_string(&list).unwrap().contains(&sha1_hex(&new)), "it was not written down again");
}

#[test]
fn unchanged_files_of_a_pack_do_not_go_in() {
    let Some(g) = ready() else { return };
    let game = g.copy("old-original");
    let (backup, pack) = (game.0.join("backup"), game.0.join("pack"));
    // The player's game is newer than the one the pack was made with.
    let newer = updated(g, "WEAPONS_PLAYER.rpf", 19);
    std::fs::write(sfx(&game).join("WEAPONS_PLAYER.rpf"), &newer).unwrap();
    ensure_backup(&game.0, &backup).unwrap();
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::copy(g.backup.join("WEAPONS_PLAYER.rpf"), pack.join("WEAPONS_PLAYER.rpf")).unwrap();
    std::fs::write(pack.join("RESIDENT.rpf"), updated(g, "RESIDENT.rpf", 21)).unwrap();
    install(&pack, &game.0, &backup).unwrap();
    assert_eq!(hash(&sfx(&game).join("WEAPONS_PLAYER.rpf")), sha1_hex(&newer));
    let kept = ensure_backup(&game.0, &backup).unwrap();
    assert_eq!(hash(&kept.join("WEAPONS_PLAYER.rpf")), sha1_hex(&newer));
}

#[test]
fn installed_packs_never_count_as_originals() {
    let Some(g) = ready() else { return };
    let game = g.copy("built");
    let (backup, pack) = (game.0.join("backup"), game.0.join("pack"));
    let kept = ensure_backup(&game.0, &backup).unwrap();
    let old = hash(&kept.join("RESIDENT.rpf"));
    // Made so well that every test takes it for an original.
    let built = updated(g, "RESIDENT.rpf", 9);
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::write(pack.join("RESIDENT.rpf"), &built).unwrap();
    install(&pack, &game.0, &backup).unwrap();
    assert_eq!(hash(&sfx(&game).join("RESIDENT.rpf")), sha1_hex(&built));
    vanilla::looks_original("RESIDENT.rpf", &built, &g.keys).unwrap();
    assert_eq!(origin(&sfx(&game), "RESIDENT.rpf", None).unwrap().0, Origin::Changed);
    assert!(std::fs::read_to_string(backup.join("originals.json")).unwrap().contains(&sha1_hex(&built)));
    new_program(&game);
    let kept = ensure_backup(&game.0, &backup).unwrap();
    assert_eq!(hash(&kept.join("RESIDENT.rpf")), old, "the backup now has a pack in it");
    restore(&game.0, &backup).unwrap();
    assert_eq!(hash(&sfx(&game).join("RESIDENT.rpf")), old);
}

#[test]
fn installs_and_restores() {
    let Some(g) = ready() else { return };
    let game = g.copy("install");
    let (backup, pack) = (game.0.join("backup"), game.0.join("pack"));
    let before: Vec<_> = MANAGED.iter().map(|n| hash(&sfx(&game).join(n))).collect();
    let now = || MANAGED.iter().map(|n| hash(&sfx(&game).join(n))).collect::<Vec<_>>();
    let sources = g.sources();
    sources.serve("test:", Box::new(|id| Ok(noise(id.parse()?))));
    let make = |changes: &str| {
        let spec = spec(changes);
        let originals = ensure_backup_of(&game.0, &backup, &spec.archives()).unwrap();
        let report = build_with(&spec, &originals, &g.map, &g.keys, &sources, &|_, _| {}).unwrap();
        let _ = std::fs::remove_dir_all(&pack);
        std::fs::create_dir_all(&pack).unwrap();
        for (name, data) in &report.archives {
            std::fs::write(pack.join(name), data).unwrap();
        }
    };

    make(r#"[{"gun": "Combat Pistol", "sounds": ["test:0.5"]}, {"slot": "headshot", "sounds": ["test:0.4"]}]"#);
    assert!(!ensure_backup(&game.0, &backup).unwrap().join(PAIN).exists(), "nothing asked for it");
    assert_eq!(installed(&game.0, &pack).unwrap(), Installed::Nothing);
    let start = std::time::Instant::now();
    install(&pack, &game.0, &backup).unwrap();
    println!("installed in {:?}", start.elapsed());
    assert_eq!(installed(&game.0, &pack).unwrap(), Installed::ThisPack);
    assert_eq!(now()[2], before[2], "this pack has no screams");
    println!("{:?}", status(&game.0, &pack));

    // The next pack changes less, and has screams.
    make(r#"[{"slot": "RESIDENT/weather", "mute": true}, {"slot": "PAIN", "mute": true}]"#);
    assert_eq!(installed(&game.0, &pack).unwrap(), Installed::Other);
    install(&pack, &game.0, &backup).unwrap();
    assert_eq!(installed(&game.0, &pack).unwrap(), Installed::ThisPack);
    assert_eq!(now()[0], before[0], "guns of the last pack are still there");
    assert_ne!(now()[2], before[2]);

    // Without screams again, the ones from before go back too.
    make(r#"[{"slot": "RESIDENT/weather", "gain_db": -3}]"#);
    install(&pack, &game.0, &backup).unwrap();
    assert_eq!(now()[2], before[2]);
    restore(&game.0, &backup).unwrap();
    assert_eq!(now(), before);
    assert_eq!(installed(&game.0, &pack).unwrap(), Installed::Nothing);
    let left: Vec<_> = std::fs::read_dir(sfx(&game)).unwrap().map(|f| f.unwrap().file_name()).collect();
    assert_eq!(left.len(), 3, "{left:?}");

    // After an update, putting the originals back must not bring old ones.
    let new = updated(g, "RESIDENT.rpf", 11);
    new_program(&game);
    std::fs::write(sfx(&game).join("RESIDENT.rpf"), &new).unwrap();
    restore(&game.0, &backup).unwrap();
    assert_eq!(now()[0], before[0]);
    assert_eq!(now()[1], sha1_hex(&new));
}

#[test]
fn screams_from_someone_else_are_left_alone_and_told_about() {
    let Some(g) = ready() else { return };
    if !g.backup.join(PAIN).exists() {
        return;
    }
    let game = g.copy("screams");
    let (backup, pack) = (game.0.join("backup"), game.0.join("pack"));
    let before = hash(&sfx(&game).join("RESIDENT.rpf"));
    ensure_backup(&game.0, &backup).unwrap();
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::write(pack.join("RESIDENT.rpf"), updated(g, "RESIDENT.rpf", 15)).unwrap();
    install(&pack, &game.0, &backup).unwrap();
    let mut foreign = std::fs::read(sfx(&game).join(PAIN)).unwrap();
    foreign.extend(b"ADAT");
    std::fs::write(sfx(&game).join(PAIN), &foreign).unwrap();
    let error = restore(&game.0, &backup).unwrap_err();
    assert!(error.downcast_ref::<PainLeft>().is_some() && error.to_string().contains(PAIN), "{error:#}");
    assert_eq!(hash(&sfx(&game).join("RESIDENT.rpf")), before);
    assert_eq!(hash(&sfx(&game).join(PAIN)), sha1_hex(&foreign));
}

/// Another program can have an archive open.
#[cfg(windows)]
#[test]
fn a_file_in_use_changes_nothing() {
    use std::os::windows::fs::OpenOptionsExt;
    let Some(g) = ready() else { return };
    let game = g.copy("in-use");
    let (backup, pack) = (game.0.join("backup"), game.0.join("pack"));
    ensure_backup(&game.0, &backup).unwrap();
    std::fs::create_dir_all(&pack).unwrap();
    for name in ARCHIVES {
        std::fs::write(pack.join(name), updated(g, name, 13)).unwrap();
    }
    let before: Vec<_> = ARCHIVES.iter().map(|n| hash(&sfx(&game).join(n))).collect();
    // Others may read it, but not replace it.
    let open = std::fs::OpenOptions::new().read(true).share_mode(1).open(sfx(&game).join(ARCHIVES[1])).unwrap();
    let error = install(&pack, &game.0, &backup).unwrap_err();
    println!("{error:#}");
    assert!(format!("{error:#}").contains("another program"), "{error:#}");
    drop(open);
    let now: Vec<_> = ARCHIVES.iter().map(|n| hash(&sfx(&game).join(n))).collect();
    assert_eq!(now, before);
    // A file that is only marked as read-only is not in anyone's way.
    let path = sfx(&game).join(ARCHIVES[1]);
    let mut may = path.metadata().unwrap().permissions();
    may.set_readonly(true);
    std::fs::set_permissions(&path, may).unwrap();
    install(&pack, &game.0, &backup).unwrap();
    restore(&game.0, &backup).unwrap();
}

/// Installs into `SOUNDSMITH_TEST_GAME` itself and puts it back. Run it with
/// `--ignored`, when nothing else uses that folder.
#[test]
#[ignore]
fn the_test_game_itself_is_put_back() {
    let Some(g) = ready() else { return };
    let sfx = vanilla::sfx_folder(&g.folder);
    let now = || ARCHIVES.map(|n| hash(&sfx.join(n)));
    let names = || {
        let mut names: Vec<_> = std::fs::read_dir(&sfx).unwrap().map(|f| f.unwrap().file_name()).collect();
        names.sort();
        names
    };
    let (before, files) = (now(), names());
    assert_eq!(installed(&g.folder, Path::new("nothing")).unwrap(), Installed::Nothing, "it has a pack in it already");
    let folder = Folder::new("whole");
    let (backup, pack) = (folder.0.join("backup"), folder.0.join("pack"));
    let originals = ensure_backup(&g.folder, &backup).unwrap();
    let sources = g.sources();
    sources.serve("test:", Box::new(|id| Ok(noise(id.parse()?))));
    let sounds =
        spec(r#"[{"class": "pistols", "sounds": ["test:0.5"]}, {"slot": "headshot", "sounds": ["test:0.4"]}]"#);
    let report = build_with(&sounds, &originals, &g.map, &g.keys, &sources, &|_, _| {}).unwrap();
    std::fs::create_dir_all(&pack).unwrap();
    for (name, data) in &report.archives {
        std::fs::write(pack.join(name), data).unwrap();
    }
    let done = install(&pack, &g.folder, &backup);
    let there = installed(&g.folder, &pack);
    restore(&g.folder, &backup).unwrap();
    done.unwrap();
    assert_eq!(there.unwrap(), Installed::ThisPack);
    assert_eq!((now(), names()), (before.clone(), files));
    println!("{before:?}");
}
