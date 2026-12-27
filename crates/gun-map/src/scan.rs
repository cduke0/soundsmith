//! Reading the gun map out of an installed game.

use crate::effects::Finder;
use crate::labels::labels;
use crate::pick::{self, Picker, Use};
use crate::places::Places;
use crate::previews::Previews;
use crate::rel::{read_items, u32_at, Branch, GameItems, SoundTree, WEAPON, WEAPON_AUDIO_ITEM};
use crate::stamp::dlc_archives;
use crate::takes::Player;
use crate::{names, Class, Gun, GunMap, Others, Reload, ReloadPart, Role, SoundRef, Who};
use anyhow::{ensure, Context, Result};
use gta_archive::{Keys, Volume, VolumeFile};
use gta_audio::name_hash;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Where each event's link sits in a weapon item.
const FIELDS: [(Role, usize); 8] = [
    (Role::Shot, 8),
    (Role::Suppressed, 12),
    (Role::Shot, 16),
    (Role::Report, 20),
    (Role::Echo, 36),
    (Role::Indoor, 100),
    (Role::Reload, 104),
    (Role::SlowMotion, 136),
];

/// Names the game uses for each step in a gun's reload sound set. `grab1` to
/// `grab3`, the hands moving, are left out: every gun shares them.
pub(crate) const RELOAD_STEPS: [(ReloadPart, &[&str]); 3] = [
    (ReloadPart::MagOut, &["clipout"]),
    (ReloadPart::MagIn, &["clipin", "reload1", "reload2", "reload3"]),
    (ReloadPart::Action, &["chamber1", "chamber2", "chamber3"]),
];

/// Which sounds each gun, by name, uses for a reload step.
type Steps = BTreeMap<(Class, ReloadPart), BTreeMap<String, BTreeSet<SoundRef>>>;

/// Weapon items of one gun.
pub(crate) type Weapons<'a> = Vec<(Who, &'a [u8])>;

struct Meta {
    audio: String,
    group: String,
    seconds_between_shots: f32,
    clip_size: u32,
}

#[derive(Default)]
struct Found {
    items: GameItems,
    tree: SoundTree,
    metas: BTreeMap<String, Meta>,
    containers: HashMap<u32, String>,
}

/// What one file adds.
enum Piece {
    Items(Vec<(u32, Vec<u8>)>),
    Sounds(Branch),
    Guns(Vec<(String, Meta)>),
}

pub fn scan(game: &Path, keys: &Keys) -> Result<GunMap> {
    let main = [
        "x64/audio/sfx/WEAPONS_PLAYER.rpf",
        "x64/audio/sfx/RESIDENT.rpf",
        "x64/audio/audio_rel.rpf",
        "update/update.rpf",
        "x64w.rpf",
    ];
    let main = each(&main, |name| {
        // Older DLC packs are archives inside x64w.
        Volume::open(&game.join(name), keys, &|p| *name == "x64w.rpf" && p.ends_with("/dlc.rpf"))
    })?;
    let [weapons, resident, audio, update, old_dlc] = &main[..] else { unreachable!() };
    let mut found = Found::default();
    for (folder, v) in [("weapons_player", weapons), ("resident", resident)] {
        v.files.iter().for_each(|f| found.container(folder, f));
    }

    let order = dlc_order(update, keys)?;
    let mut archives = Vec::new();
    for pack in &order {
        archives
            .extend(dlc_archives(&game.join("update/x64/dlcpacks").join(pack))?.into_iter().map(|path| (pack, path)));
    }
    let dlc = each(&archives, |(_, path)| Volume::open(path, keys, &|_| false))?;

    // Later files replace items of the same name from earlier ones.
    let mut files = inside(audio, "");
    files.extend(update.files.iter().filter(|f| !f.path.starts_with("dlc_patch/")).map(|f| (update, f)));
    for pack in &order {
        files.extend(inside(old_dlc, &format!("dlcpacks/{pack}/")));
        for (_, v) in archives.iter().zip(&dlc).filter(|(a, _)| a.0 == pack) {
            files.extend(inside(v, ""));
        }
        files.extend(inside(update, &format!("dlc_patch/{pack}/")));
    }
    for (_, f) in &files {
        let folder = f.path.rsplit('/').nth(1).unwrap_or("").trim_end_matches(".rpf");
        found.container(folder, f);
    }
    let pieces = each(&files, |(v, f)| read(v, f, keys).with_context(|| f.path.clone()))?;
    for piece in pieces.into_iter().flatten() {
        match piece {
            Piece::Items(items) => found.items.extend(items),
            Piece::Sounds(branch) => found.tree.extend(branch),
            Piece::Guns(guns) => found.metas.extend(guns),
        }
    }
    found.finish()
}

/// The files in one folder of an archive.
fn inside<'a>(v: &'a Volume, folder: &str) -> Vec<(&'a Volume, &'a VolumeFile)> {
    v.files.iter().filter(|f| f.path.starts_with(folder)).map(|f| (v, f)).collect()
}

/// Reads a file if it is one that matters here.
fn read(v: &Volume, f: &VolumeFile, keys: &Keys) -> Result<Option<Piece>> {
    let name = f.name();
    Ok(Some(if name.ends_with("game.dat151.rel") {
        Piece::Items(read_items(&v.read(f, keys)?)?)
    } else if name.ends_with("sounds.dat54.rel") {
        Piece::Sounds(Branch::read(&v.read(f, keys)?)?)
    } else if name.starts_with("weapon") && name.ends_with(".meta") {
        Piece::Guns(guns_in(&String::from_utf8_lossy(&v.read(f, keys)?)))
    } else {
        return Ok(None);
    }))
}

/// Runs `work` on every item, spread over the processor's cores, and keeps the
/// order of the results.
fn each<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> Result<R> + Sync) -> Result<Vec<R>> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(items.len());
    let mut done: Vec<(usize, Result<R>)> = std::thread::scope(|scope| {
        let run = || {
            let mut mine = Vec::new();
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(item) = items.get(i) else { return mine };
                mine.push((i, work(item)));
            }
        };
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(run)).collect();
        threads.into_iter().flat_map(|t| t.join().expect("a scan thread stopped")).collect()
    });
    done.sort_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

fn dlc_order(update: &Volume, keys: &Keys) -> Result<Vec<String>> {
    let f = update.files.iter().find(|f| f.path == "common/data/dlclist.xml").context("update.rpf has no DLC list")?;
    let text = String::from_utf8_lossy(&update.read(f, keys)?).into_owned();
    let doc = roxmltree::Document::parse(text.trim_start_matches('\u{feff}'))?;
    Ok(doc
        .descendants()
        .filter(|n| n.has_tag_name("Item"))
        .filter_map(|n| n.text())
        .filter_map(|t| t.trim().trim_end_matches('/').rsplit('/').next())
        .map(str::to_lowercase)
        .collect())
}

/// Reads weapons from a `.meta`. Files of other kinds have none.
fn guns_in(text: &str) -> Vec<(String, Meta)> {
    let Ok(doc) = roxmltree::Document::parse(text.trim_start_matches('\u{feff}')) else {
        return vec![];
    };
    let mut out = Vec::new();
    for item in doc.descendants().filter(|n| n.attribute("type") == Some("CWeaponInfo")) {
        let child = |tag: &str| item.children().find(|c| c.has_tag_name(tag));
        let text = |tag: &str| child(tag).and_then(|c| c.text()).unwrap_or("").trim().to_string();
        let value = |tag: &str| {
            child(tag).and_then(|c| c.attribute("value")).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0)
        };
        let name = text("Name").to_uppercase();
        if name.starts_with("WEAPON_") && !text("Audio").is_empty() {
            out.push((
                name,
                Meta {
                    audio: text("Audio"),
                    group: text("Group").to_uppercase(),
                    seconds_between_shots: value("TimeBetweenShots"),
                    clip_size: value("ClipSize") as u32,
                },
            ));
        }
    }
    out
}

impl Found {
    fn container(&mut self, folder: &str, f: &VolumeFile) {
        if let Some(stem) = f.name().strip_suffix(".awc") {
            let name = format!("{folder}/{stem}");
            // The game writes these paths with either slash.
            self.containers.insert(name_hash(&format!("{folder}\\{stem}")), name.clone());
            self.containers.insert(name_hash(&name), name);
        }
    }

    fn file_name(&self, container: u32) -> String {
        self.containers.get(&container).cloned().unwrap_or_else(|| format!("unknown/{container:08x}"))
    }

    /// The weapon items a gun uses, for you and for others.
    fn weapons(&self, meta: &Meta) -> Weapons<'_> {
        let item = self.items.get(name_hash(&meta.audio), WEAPON_AUDIO_ITEM);
        let links = item.map(weapon_links).unwrap_or_default().into_iter();
        links.filter_map(|(who, weapon)| Some((who, self.items.get(weapon, WEAPON)?))).collect()
    }

    fn finish(&self) -> Result<GunMap> {
        let mut guns = Vec::new();
        let mut events = Vec::new();
        let mut steps: Steps = BTreeMap::new();
        let mut theirs: Vec<(Class, BTreeSet<SoundRef>)> = Vec::new();
        let mut users: HashMap<_, BTreeSet<usize>> = HashMap::new();
        for (id, meta) in &self.metas {
            let Some(class) = class_of(id, &meta.group) else { continue };
            if self.items.get(name_hash(&meta.audio), WEAPON_AUDIO_ITEM).is_none() {
                continue;
            }
            let mut shot_events = Vec::new();
            let mut their_events = Vec::new();
            let mut sounds: BTreeMap<Who, BTreeMap<Role, _>> = BTreeMap::new();
            for (who, weapon) in self.weapons(meta) {
                for (role, at) in FIELDS {
                    let Some(event) = u32_at(weapon, at) else { continue };
                    if who == Who::You && role == Role::Shot {
                        shot_events.push(event);
                    }
                    if who == Who::Others && matches!(role, Role::Shot | Role::Suppressed | Role::Report) {
                        their_events.push(event);
                    }
                    if role == Role::Reload {
                        for (part, step_names) in RELOAD_STEPS {
                            let played = step_names.iter().filter_map(|n| self.tree.named(event, n));
                            let found: Vec<_> = played.flat_map(|e| self.tree.sounds(e)).collect();
                            if !found.is_empty() {
                                let step =
                                    steps.entry((class, part)).or_default().entry(names::display(id)).or_default();
                                step.extend(found.into_iter().map(|(c, id)| SoundRef { file: self.file_name(c), id }));
                            }
                        }
                    }
                    for (container, id) in self.tree.sounds(event) {
                        if (who, role) != (Who::You, Role::Shot) {
                            users.entry((container, id)).or_default().insert(guns.len());
                        }
                        let file = self.file_name(container);
                        let set: &mut BTreeSet<_> = sounds.entry(who).or_default().entry(role).or_default();
                        set.insert(SoundRef { file, id });
                    }
                }
            }
            let mut fired = BTreeSet::new();
            for sound in pick::fired(&self.tree, &shot_events).into_iter().flat_map(|e| self.tree.sounds(e)) {
                users.entry(sound).or_default().insert(guns.len());
                fired.insert(SoundRef { file: self.file_name(sound.0), id: sound.1 });
            }
            let played = their_events.iter().flat_map(|e| self.tree.sounds(*e));
            let played = played.map(|(c, id)| SoundRef { file: self.file_name(c), id });
            theirs.push((class, played.filter(|s| s.file == "resident/weapons").collect()));
            events.push(shot_events);
            guns.push(Gun {
                id: id.clone(),
                name: names::display(id),
                class,
                seconds_between_shots: meta.seconds_between_shots,
                clip_size: meta.clip_size,
                sounds,
                fired,
                shot_slots: Default::default(),
                shot_trims: Default::default(),
                shot_fit: Default::default(),
                takes: Default::default(),
                held: Default::default(),
            });
        }
        ensure!(guns.len() > 40, "only found {} guns; the game's layout may have changed", guns.len());
        let usage = |container| match self.containers.get(&container).map(String::as_str) {
            Some("resident/weapons") => Use::Shared,
            Some(f) if f.starts_with("weapons_player/") => Use::Own,
            _ => Use::No,
        };
        let one_sided = self
            .tree
            .one_sided()
            .filter(|s| usage(s.0) == Use::Shared)
            .map(|(c, id)| SoundRef { file: self.file_name(c), id })
            .collect();
        for (gun, picked) in guns.iter_mut().zip(Picker { tree: &self.tree, usage: &usage, users }.pick_all(&events)) {
            gun.shot_slots =
                picked.sounds.into_iter().map(|(c, id)| SoundRef { file: self.file_name(c), id }).collect();
            gun.shot_trims =
                picked.trims.into_iter().map(|((c, id), db)| (SoundRef { file: self.file_name(c), id }, db)).collect();
            gun.shot_fit = picked.fit;
        }
        guns.sort_by(|a, b| (a.class, &a.name).cmp(&(b.class, &b.name)));
        // New shots go in these.
        let shots: BTreeSet<_> = guns.iter().flat_map(|g| g.shot_slots.iter().cloned()).collect();
        // A reload sound must not be part of any gun's shot. The rocket launcher
        // loads with a click that the Compact Rifle plays whenever it fires.
        let mut in_shots = shots.clone();
        for g in &guns {
            for who in [Who::You, Who::Others] {
                for role in [Role::Shot, Role::Suppressed, Role::Report, Role::Echo, Role::Indoor] {
                    in_shots.extend(g.get(who, role).cloned());
                }
            }
        }
        let reloads = reloads(&steps, &in_shots);
        // Some of your shots have one ear in their own file and the other in the
        // shared one. Turning down only the shared half would unbalance them.
        let halves: BTreeSet<_> = shots.intersection(&one_sided).cloned().collect();
        let others = others(theirs, &reloads, &halves);
        let used = self
            .tree
            .all_sounds()
            .map(|(c, id)| SoundRef { file: self.file_name(c), id })
            .filter(SoundRef::in_pack)
            .collect();
        let mut map = GunMap { guns, reloads, others, used, one_sided, ..Default::default() };
        self.explain(&mut map, shots);
        Ok(map)
    }

    /// Adds what is there for people: takes to listen to, effects and names.
    fn explain(&self, map: &mut GunMap, mut taken: BTreeSet<SoundRef>) {
        let tree = &self.tree;
        let name = |container| self.file_name(container);
        let player = Player { tree, name: &name };
        let previews = Previews { tree, player: &player };
        let places = Places::new(tree, &self.items);
        for gun in &mut map.guns {
            previews.gun(gun, &self.weapons(&self.metas[&gun.id]));
        }
        let guns: Vec<_> = map.guns.iter().map(|g| (g, self.weapons(&self.metas[&g.id]))).collect();
        map.reloads.iter_mut().for_each(|r| previews.reload(r, &guns));
        map.others.iter_mut().for_each(|o| previews.others(o, &guns));
        map.events = previews.events(&places);
        taken.extend(map.reloads.iter().flat_map(|r| r.sounds.iter().cloned()));
        map.effects = Finder { tree, places: &places, player: &player, guns: &guns, taken }.find();
        map.names = labels(map, tree, &self.items, name);
    }
}

/// Groups what other players' guns play by class, without reload sounds or `keep`.
fn others(guns: Vec<(Class, BTreeSet<SoundRef>)>, reloads: &[Reload], keep: &BTreeSet<SoundRef>) -> Vec<Others> {
    let skip = |s: &SoundRef| keep.contains(s) || reloads.iter().any(|r| r.sounds.contains(s));
    let guns: Vec<(Class, BTreeSet<SoundRef>)> =
        guns.into_iter().map(|(c, sounds)| (c, sounds.into_iter().filter(|s| !skip(s)).collect())).collect();
    let classes: BTreeSet<Class> = guns.iter().map(|g| g.0).collect();
    let of = |class| guns.iter().filter(move |g| g.0 == class).map(|g| &g.1);
    classes
        .iter()
        .map(|&class| {
            let mut sounds: BTreeMap<SoundRef, f32> = BTreeMap::new();
            for s in of(class).flatten() {
                *sounds.entry(s.clone()).or_default() += 1.0 / of(class).count() as f32;
            }
            let shared = |other| {
                let part = |g: &BTreeSet<_>| {
                    g.iter().filter(|s| sounds.contains_key(s)).count() as f32 / g.len().max(1) as f32
                };
                of(other).map(part).sum::<f32>() / of(other).count() as f32
            };
            let linked = classes.iter().copied().filter(|&c| c != class && shared(c) >= 0.5).collect();
            Others { class, sounds, linked, takes: vec![] }
        })
        .collect()
}

fn count(users: &BTreeMap<String, BTreeSet<SoundRef>>, sound: &SoundRef) -> usize {
    users.values().filter(|u| u.contains(sound)).count()
}

/// Keeps the sounds that at least half of a class uses for a step, so one odd
/// gun, such as a revolver, does not pull in sounds from elsewhere. A sound
/// belongs to the step where most guns use it.
fn reloads(steps: &Steps, avoid: &BTreeSet<SoundRef>) -> Vec<Reload> {
    let mut out: Vec<Reload> = Vec::new();
    for (&(class, part), users) in steps {
        let common = |s: &&SoundRef| count(users, s) * 2 >= users.len();
        let taken = |s: &&SoundRef| {
            let mine = count(users, s);
            steps.iter().filter(|(k, _)| k.0 == class && k.1 != part).any(|(k, other)| {
                let theirs = count(other, s);
                theirs > mine || (theirs == mine && k.1 < part)
            })
        };
        let sounds: BTreeSet<_> = users
            .values()
            .flatten()
            .filter(|s| s.in_pack() && !avoid.contains(*s))
            .filter(|s| common(s) && !taken(s))
            .cloned()
            .collect();
        let guns = users.iter().filter(|u| !u.1.is_disjoint(&sounds)).map(|u| u.0.clone()).collect();
        if !sounds.is_empty() {
            out.push(Reload { class, part, sounds, guns, takes: vec![] });
        }
    }
    out
}

/// The fallback weapon first, then one per listener category.
fn weapon_links(item: &[u8]) -> Vec<(Who, u32)> {
    let mut out: Vec<_> = u32_at(item, 4).map(|h| (Who::Others, h)).into_iter().collect();
    let count = u32_at(item, 8).unwrap_or(0) as usize;
    for i in 0..count.min(item.len() / 8) {
        if let (Some(category), Some(weapon)) = (u32_at(item, 12 + i * 8), u32_at(item, 16 + i * 8)) {
            let who = if category == name_hash("player") { Who::You } else { Who::Others };
            out.push((who, weapon));
        }
    }
    out
}

fn class_of(id: &str, group: &str) -> Option<Class> {
    if names::is_hidden(id) {
        return None;
    }
    Some(match group {
        "GROUP_PISTOL" | "GROUP_STUNGUN" => Class::Pistols,
        "GROUP_SMG" => Class::Smgs,
        "GROUP_RIFLE" => Class::Rifles,
        "GROUP_SHOTGUN" => Class::Shotguns,
        "GROUP_SNIPER" => Class::Snipers,
        "GROUP_MG" => Class::MachineGuns,
        "GROUP_HEAVY" => Class::Heavy,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reload_steps_ignore_odd_guns_and_do_not_overlap() {
        let set = |ids: &[u32]| -> BTreeSet<_> {
            ids.iter().map(|id| SoundRef { file: "resident/weapons".into(), id: *id }).collect()
        };
        let guns = |list: &[(&str, &[u32])]| list.iter().map(|g| (g.0.to_string(), set(g.1))).collect();
        let steps = Steps::from([
            ((Class::Pistols, ReloadPart::MagOut), guns(&[("A", &[1]), ("B", &[1, 9])])),
            (
                (Class::Pistols, ReloadPart::MagIn),
                guns(&[("A", &[1, 2, 7]), ("B", &[1, 2, 7]), ("C", &[3]), ("D", &[4])]),
            ),
        ]);
        let got = reloads(&steps, &set(&[7]));
        assert_eq!(got[0].sounds, set(&[1, 9]));
        assert_eq!((&got[1].sounds, &got[1].guns), (&set(&[2]), &vec!["A".to_string(), "B".to_string()]));
    }
}
