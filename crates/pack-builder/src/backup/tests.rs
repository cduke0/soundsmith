//! With made-up files, so they need no game. A file counts as an original once
//! it was learned as one, like after a test with the game's keys.

use super::*;
use crate::install::{install, restore, running};
use crate::vanilla::sha1_hex;
use std::sync::atomic::{AtomicUsize, Ordering};

const GUNS: &str = ARCHIVES[0];
const REST: &str = ARCHIVES[1];

/// A folder with copies of the game and one backup, gone after the test.
struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Place {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        Place(std::env::temp_dir().join(format!("soundsmith-backup-{}-{number}", std::process::id())))
    }
    fn root(&self) -> PathBuf {
        self.0.join("backup")
    }
    /// A copy of the game with the originals of a version.
    fn game(&self, name: &str, version: &str) -> Game {
        let game = Game(self.0.join(name));
        std::fs::create_dir_all(sfx_folder(&game.0)).unwrap();
        game.update(version);
        for name in ARCHIVES {
            game.set(name, &original(name, version));
        }
        game
    }
    fn pack(&self, name: &str) -> PathBuf {
        let pack = self.0.join(name);
        std::fs::create_dir_all(&pack).unwrap();
        for file in ARCHIVES {
            std::fs::write(pack.join(file), format!("{name} {file}")).unwrap();
        }
        pack
    }
    fn list(&self) -> List {
        serde_json::from_slice(&std::fs::read(self.root().join(LIST)).unwrap()).unwrap()
    }
}

struct Game(PathBuf);

impl Game {
    /// A new program, and no new sounds yet.
    fn update(&self, version: &str) {
        std::fs::write(self.0.join("GTA5.exe"), format!("the program of {version}")).unwrap();
    }
    fn set(&self, name: &str, text: &str) {
        std::fs::write(sfx_folder(&self.0).join(name), text).unwrap();
    }
    fn get(&self, name: &str) -> String {
        read(&sfx_folder(&self.0).join(name))
    }
    fn both(&self) -> [String; 2] {
        ARCHIVES.map(|n| self.get(n))
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn original(name: &str, version: &str) -> String {
    // Every test has versions of its own, because what is learned stays.
    let text = format!("original {name} of {version}");
    vanilla::learn_original(name, &sha1_hex(text.as_bytes()));
    text
}

fn originals(version: &str) -> [String; 2] {
    ARCHIVES.map(|n| original(n, version))
}

/// An archive that is encrypted, so only the game's keys could tell what it is.
/// The made-up programs have none.
fn sealed(text: &str) -> Vec<u8> {
    let mut data = b"7FPR".to_vec();
    data.extend([0; 8]);
    data.extend(0x0FEF_FFFFu32.to_le_bytes());
    data.extend(text.as_bytes());
    data
}

/// Nothing can be installed while the player has the game open.
fn busy() -> bool {
    !running().is_empty()
}

#[test]
fn two_copies_of_the_game_keep_their_own_originals() {
    if busy() {
        return;
    }
    let p = Place::new();
    let (a, b) = (p.game("a", "two-a"), p.game("b", "two-b"));
    let root = p.root();
    let (kept_a, kept_b) = (ensure_backup(&a.0, &root).unwrap(), ensure_backup(&b.0, &root).unwrap());
    assert_ne!(kept_a, kept_b);
    // Back and forth, with other packs, in both.
    for pack in ["one", "two", "three"] {
        for game in [&a, &b] {
            install(&p.pack(pack), &game.0, &root).unwrap();
            assert_eq!(game.get(REST), format!("{pack} {REST}"));
        }
    }
    for (game, version, kept) in [(&a, "two-a", &kept_a), (&b, "two-b", &kept_b)] {
        assert_eq!(&originals_of(&game.0, &root).unwrap(), kept);
        restore(&game.0, &root).unwrap();
        assert_eq!(game.both(), originals(version));
    }
}

#[test]
fn a_pack_that_is_still_in_after_an_update_can_be_taken_out() {
    if busy() {
        return;
    }
    let p = Place::new();
    let (game, root) = (p.game("a", "still-1"), p.root());
    install(&p.pack("mine"), &game.0, &root).unwrap();
    // Another version is in the backup too, so it matters which one is found.
    ensure_backup(&p.game("b", "still-other").0, &root).unwrap();
    game.update("still-2");
    game.set(GUNS, &original(GUNS, "still-2"));
    let folder = originals_of(&game.0, &root).unwrap();
    assert!(folder.starts_with(&root));
    ensure_backup(&game.0, &root).unwrap();
    restore(&game.0, &root).unwrap();
    assert_eq!(game.both(), [original(GUNS, "still-2"), original(REST, "still-1")]);
    // The same file is there once, with two names. Changing one shows it.
    let old = root.join(version_of(&p.game("c", "still-1").0).unwrap()).join(REST);
    std::fs::write(&old, "x").unwrap();
    assert_eq!(read(&folder.join(REST)), "x");
}

#[test]
fn originals_of_another_version_never_go_in() {
    if busy() {
        return;
    }
    let p = Place::new();
    let (game, root) = (p.game("a", "foreign-1"), p.root());
    install(&p.pack("mine"), &game.0, &root).unwrap();
    // The update brought new sounds, and then something else changed them.
    game.update("foreign-2");
    game.set(REST, "changed by another tool");
    let before = game.both();
    for done in
        [ensure_backup(&game.0, &root).map(drop), install(&p.pack("next"), &game.0, &root), restore(&game.0, &root)]
    {
        let e = done.unwrap_err();
        assert!(e.downcast_ref::<NoOriginal>().is_some_and(|n| n.of_another_version && n.name == REST), "{e:#}");
        assert!(e.to_string().starts_with("The game was updated, but RESIDENT.rpf in it was changed"), "{e:#}");
        assert_eq!(game.both(), before);
    }
    assert!(originals_of(&game.0, &root).unwrap_err().is::<NoOriginal>());
    // With the same program it is someone's pack, which goes out as always.
    game.update("foreign-1");
    restore(&game.0, &root).unwrap();
    assert_eq!(game.both(), originals("foreign-1"));
}

#[test]
fn a_game_that_was_changed_from_the_start_has_no_originals() {
    let p = Place::new();
    let game = p.game("a", "start");
    game.set(REST, "a pack");
    let e = ensure_backup(&game.0, &p.root()).unwrap_err();
    assert!(e.to_string().contains("RESIDENT.rpf in the game is already changed"), "{e:#}");
    // The other one only looks like an original, so it could be part of that pack.
    assert!(!p.root().join(version_of(&game.0).unwrap()).join(GUNS).exists());
}

#[test]
fn a_file_that_cannot_be_tested_is_left_alone() {
    if busy() {
        return;
    }
    let p = Place::new();
    let (game, root) = (p.game("a", "sealed"), p.root());
    install(&p.pack("mine"), &game.0, &root).unwrap();
    let file = sfx_folder(&game.0).join(REST);
    std::fs::write(&file, sealed("something new")).unwrap();
    assert_eq!(origin(&sfx_folder(&game.0), REST, None).unwrap().0, Origin::Untested);
    let e = install(&p.pack("next"), &game.0, &root).unwrap_err();
    assert!(e.is::<NotTested>(), "{e:#}");
    assert_eq!(game.get(GUNS), format!("mine {GUNS}"));
    let e = restore(&game.0, &root).unwrap_err();
    assert!(e.downcast_ref::<NotTested>().is_some_and(|n| n.name == REST && n.rest_is_back), "{e:#}");
    assert_eq!(std::fs::read(&file).unwrap(), sealed("something new"));
    assert_eq!(game.get(GUNS), original(GUNS, "sealed"));
    // Nor does it become an original of a new version.
    game.update("sealed-2");
    let e = ensure_backup(&game.0, &root).unwrap_err();
    assert!(e.downcast_ref::<NotTested>().is_some_and(|n| !n.rest_is_back), "{e:#}");
}

#[test]
fn originals_chosen_by_hand_stay() {
    if busy() {
        return;
    }
    let p = Place::new();
    let (game, root) = (p.game("a", "posing"), p.root());
    let clean = p.game("clean", "chosen");
    // What is in the game looks like an original, but the player knows better.
    let folder = ensure_backup(&game.0, &root).unwrap();
    import_backup(&game.0, &sfx_folder(&clean.0), &root, None).unwrap();
    for _ in 0..2 {
        assert_eq!(ensure_backup(&game.0, &root).unwrap(), folder);
        assert_eq!(read(&folder.join(REST)), original(REST, "chosen"));
    }
    // Nothing is lost, and what was in the game is a pack now.
    assert_eq!(read(&folder.join(OLDER).join(REST)), original(REST, "posing"));
    assert_eq!(origin(&sfx_folder(&game.0), REST, None).unwrap().0, Origin::Changed);
    restore(&game.0, &root).unwrap();
    assert_eq!(game.both(), originals("chosen"));
    // Even another file that looks good does not replace them.
    game.set(REST, &original(REST, "posing-2"));
    ensure_backup(&game.0, &root).unwrap();
    assert_eq!(read(&folder.join(REST)), original(REST, "chosen"));
    // Until the player says so.
    game.set(GUNS, &original(GUNS, "posing"));
    game.set(REST, &original(REST, "posing"));
    import_backup(&game.0, &sfx_folder(&game.0), &root, None).unwrap_err();
}

#[test]
fn a_known_original_is_only_replaced_by_the_player() {
    let p = Place::new();
    let (game, root) = (p.game("a", "known-1"), p.root());
    let folder = ensure_backup(&game.0, &root).unwrap();
    // Looks good, but the program is the same, so it is not clear what it is.
    game.set(REST, &original(REST, "known-2"));
    for _ in 0..2 {
        let e = ensure_backup(&game.0, &root).unwrap_err();
        assert!(e.downcast_ref::<Unsure>().is_some_and(|n| n.0 == REST), "{e:#}");
    }
    assert_eq!(read(&folder.join(REST)), original(REST, "known-1"));
    // The player says the game was updated.
    for (version, older) in [("known-2", "RESIDENT.rpf"), ("known-3", "2/RESIDENT.rpf"), ("known-4", "3/RESIDENT.rpf")]
    {
        let before = read(&folder.join(REST));
        game.set(REST, &original(REST, version));
        import_backup(&game.0, &sfx_folder(&game.0), &root, None).unwrap();
        ensure_backup(&game.0, &root).unwrap();
        assert_eq!(read(&folder.join(REST)), original(REST, version));
        assert_eq!(read(&folder.join(OLDER).join(older)), before);
    }
    // The first ones are all still there.
    assert_eq!(read(&folder.join(OLDER).join(REST)), original(REST, "known-1"));
}

#[test]
fn a_list_in_a_chosen_folder_counts_for_nothing() {
    let p = Place::new();
    let game = p.game("a", "trust");
    let folder = p.pack("download");
    let mut list = List::default();
    for name in ARCHIVES {
        list.add_original(name, &file_hash(&folder.join(name)).unwrap());
    }
    list.save(&folder).unwrap();
    let e = import_backup(&game.0, &folder, &p.root(), None).unwrap_err();
    assert!(e.to_string().contains("is not an original game file"), "{e:#}");
    // The same for one that somebody put next to the game's files.
    game.set(REST, &format!("download {REST}"));
    list.save(&sfx_folder(&game.0)).unwrap();
    assert!(originals_of(&game.0, &p.root()).unwrap_err().is::<NoOriginal>());
}

/// A backup as the app made it before every version had its own folder.
fn old_backup(root: &Path, version: &str, exe: Option<&Path>) {
    std::fs::create_dir_all(root.join(OLDER)).unwrap();
    let mut list = List { exe: exe.map(|e| file_hash(e).unwrap()), ..Default::default() };
    for name in ARCHIVES {
        std::fs::write(root.join(name), original(name, version)).unwrap();
        list.add_original(name, &file_hash(&root.join(name)).unwrap());
        std::fs::write(root.join(OLDER).join(name), "even older").unwrap();
    }
    list.save(root).unwrap();
}

#[test]
fn an_older_backup_is_taken_over() {
    if busy() {
        return;
    }
    let p = Place::new();
    let (a, b, root) = (p.game("a", "old-a"), p.game("b", "old-b"), p.root());
    old_backup(&root, "old-a", Some(&a.0.join("GTA5.exe")));
    // The game has a pack in it, from the same time.
    for name in ARCHIVES {
        a.set(name, "an old pack");
    }
    let mut list = p.list();
    list.built.push(sha1_hex(b"an old pack"));
    list.save(&root).unwrap();
    // The other copy comes first, and gets its own files.
    let kept_b = ensure_backup(&b.0, &root).unwrap();
    assert_eq!(read(&kept_b.join(REST)), original(REST, "old-b"));
    restore(&a.0, &root).unwrap();
    assert_eq!(a.both(), originals("old-a"));
    assert!(!root.join(REST).exists() && p.list().exe.is_none());
    assert_eq!(read(&root.join(OLDER).join(REST)), "even older");
}

#[test]
fn an_older_backup_without_a_version_is_for_the_game_it_fits() {
    let p = Place::new();
    let (a, b, root) = (p.game("a", "none-a"), p.game("b", "none-b"), p.root());
    old_backup(&root, "none-a", None);
    // This game has other files that look good. Only the player knows more.
    let e = ensure_backup(&b.0, &root).unwrap_err();
    assert!(e.downcast_ref::<Unsure>().is_some(), "{e:#}");
    import_backup(&b.0, &sfx_folder(&b.0), &root, None).unwrap();
    ensure_backup(&b.0, &root).unwrap();
    assert_eq!(read(&root.join(REST)), original(REST, "none-a"));
    // And this one has only a pack, so they must be from here.
    a.set(REST, "a pack");
    let kept = ensure_backup(&a.0, &root).unwrap();
    assert_eq!(read(&kept.join(REST)), original(REST, "none-a"));
    assert!(!root.join(REST).exists());
}

#[test]
fn the_backup_cannot_be_the_game() {
    let p = Place::new();
    let game = p.game("a", "place");
    let sfx = sfx_folder(&game.0);
    let mut inside = vec![sfx.clone(), sfx.join("backup"), game.0.join("X64/Audio/../audio/SFX")];
    #[cfg(windows)]
    {
        let link = p.0.join("link");
        let made =
            std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(&sfx).output().unwrap();
        assert!(made.status.success());
        inside.push(link.join("backup"));
    }
    for folder in &inside {
        let e = ensure_backup(&game.0, folder).unwrap_err().to_string();
        assert!(e.contains("cannot be kept in the game's own sound folder"), "{}: {e}", folder.display());
        assert!(ensure_own_folder(folder).is_err(), "{}", folder.display());
    }
    assert_eq!(std::fs::read_dir(&sfx).unwrap().count(), 2, "something was made in the game");
    assert!(ensure_own_folder(&game.0.join("my backup")).is_err());
    ensure_own_folder(&p.root()).unwrap();
}

#[test]
fn a_file_that_stays_in_the_game_is_not_forgotten() {
    let p = Place::new();
    let (game, root) = (p.game("a", "stays"), p.root());
    // Screams stay as they are while other packs come and go.
    let screams = "screams of an earlier pack";
    game.set(PAIN, screams);
    let packs = (1..REMEMBER).map(|i| format!("pack {i}"));
    let full: Vec<_> = std::iter::once(sha1_hex(screams.as_bytes())).chain(packs).collect();
    let instead_of = [("pack 2".to_string(), "x".to_string())].into();
    List { built: full, instead_of, ..Default::default() }.save(&root).unwrap();
    for pack in ["pack 1", "new 1", "new 2"] {
        remember_built(&game.0, &root, &[(REST, pack.to_string())]).unwrap();
    }
    let list = p.list();
    let left: Vec<_> = std::fs::read_dir(&root).unwrap().map(|f| f.unwrap().file_name()).collect();
    assert_eq!(left, [LOCK, LIST], "a half-written file was left");
    assert_eq!(list.built.len(), REMEMBER);
    assert!(list.built.contains(&sha1_hex(screams.as_bytes())));
    // One that is installed again is new again, so two others made room.
    let has = |pack: &str| list.built.iter().filter(|h| *h == pack).count();
    assert_eq!(["pack 1", "pack 2", "pack 3", "pack 4", "new 1", "new 2"].map(has), [1, 0, 0, 1, 1, 1]);
    assert!(list.instead_of.is_empty(), "it is only for files that are remembered");
}

/// Copying keeps the date of a file, so two files can share size and date.
#[test]
fn a_replaced_file_is_noticed_even_with_the_same_size_and_date() {
    let p = Place::new();
    let (game, date) =
        (p.game("a", "first!"), std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1 << 30));
    let (file, other) = (sfx_folder(&game.0).join(REST), p.0.join("other"));
    let dated = |path: &Path, text: &str| {
        std::fs::write(path, text).unwrap();
        File::options().write(true).open(path).unwrap().set_modified(date).unwrap();
    };
    dated(&file, "one");
    assert_eq!(file_hash(&file).unwrap(), sha1_hex(b"one"));
    dated(&other, "two");
    std::fs::rename(&other, &file).unwrap();
    assert_eq!(file_hash(&file).unwrap(), sha1_hex(b"two"));
}
