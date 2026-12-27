//! The game's compiled audio settings (`.rel`).
//!
//! Layout: type, data length, data, a name table, an index of items, then a
//! list of every place in the data that holds a link to another item. That
//! list lets us follow links without knowing each item type's layout.

use anyhow::{Context, Result};
use std::collections::{HashMap as StdMap, HashSet as StdSet};
use std::hash::{BuildHasherDefault, Hasher};

/// Item types in `sounds.dat54`.
const SIMPLE_SOUND: u8 = 12;
/// Item types in `game.dat151`.
pub const WEAPON: u8 = 17;
pub const WEAPON_AUDIO_ITEM: u8 = 50;
/// What happens when a vehicle hits something.
pub(crate) const VEHICLE_COLLISION: u8 = 1;
/// What a surface sounds like when things hit it.
pub(crate) const MATERIAL: u8 = 5;
pub(crate) const MELEE: u8 = 9;
pub(crate) const SHOES: u8 = 18;
pub(crate) const CLOTHES: u8 = 85;
pub(crate) const TRAILER: u8 = 2;
pub(crate) const CAR: u8 = 3;
pub(crate) const CAR_ENGINE: u8 = 4;
pub(crate) const HELICOPTER: u8 = 8;
pub(crate) const BOAT: u8 = 16;
pub(crate) const DOOR: u8 = 47;
pub(crate) const TRAIN: u8 = 53;
pub(crate) const WEATHER: u8 = 54;
pub(crate) const PLANE: u8 = 57;
/// Footsteps of animals.
pub(crate) const PAWS: u8 = 82;
pub(crate) const EXPLOSION: u8 = 87;
/// Types with moments that a pack can change.
pub(crate) const MOMENTS: [u8; 6] = [WEAPON, VEHICLE_COLLISION, MATERIAL, MELEE, SHOES, CLOTHES];
/// Other types that are read. Most only help to name sounds. The rest of the
/// game's types are about music, radio and so on.
const EXTRA: [u8; 12] =
    [WEAPON_AUDIO_ITEM, TRAILER, CAR, CAR_ENGINE, HELICOPTER, BOAT, DOOR, TRAIN, WEATHER, PLANE, PAWS, EXPLOSION];

/// Names in these files are already hashes, so mixing the bits is enough.
type HashMap<K, V> = StdMap<K, V, BuildHasherDefault<Mix>>;
type HashSet<K> = StdSet<K, BuildHasherDefault<Mix>>;

#[derive(Default)]
struct Mix(u64);

impl Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|b| self.write_u32(*b as u32));
    }
    fn write_u32(&mut self, v: u32) {
        self.0 = (self.0 ^ v as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
}

impl Cursor<'_> {
    fn u32(&mut self) -> Result<u32> {
        let b = self.data.get(self.at..self.at + 4).context("audio settings are cut short")?;
        self.at += 4;
        Ok(u32::from_le_bytes(b.try_into().unwrap()))
    }
}

pub fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().unwrap()))
}

/// Name hash, and byte range in the file, of each item.
struct Index {
    items: Vec<(u32, usize, usize)>,
    /// File offsets that hold links.
    links: Vec<usize>,
}

fn index(file: &[u8]) -> Result<Index> {
    let mut c = Cursor { data: file, at: 4 };
    let data_len = c.u32()? as usize;
    c.at += data_len;
    let names_len = c.u32()? as usize;
    c.at += names_len;
    let count = c.u32()? as usize;
    let mut items = Vec::with_capacity(count.min(file.len() / 12));
    for _ in 0..count {
        let (hash, start, len) = (c.u32()?, c.u32()? as usize + 8, c.u32()? as usize);
        file.get(start..start + len).context("audio settings item is out of range")?;
        items.push((hash, start, len));
    }
    let mut links = Vec::new();
    if c.at + 4 <= file.len() {
        for _ in 0..c.u32()? {
            links.push(c.u32()? as usize);
        }
    }
    links.sort_unstable();
    Ok(Index { items, links })
}

/// Raw items of `game.dat151`, by name hash.
#[derive(Default)]
pub struct GameItems(HashMap<u32, Vec<u8>>);

impl GameItems {
    /// Adds a file's items; they replace earlier ones with the same name.
    pub fn add(&mut self, file: &[u8]) -> Result<()> {
        self.0.extend(read_items(file)?);
        Ok(())
    }

    pub(crate) fn extend(&mut self, items: Vec<(u32, Vec<u8>)>) {
        self.0.extend(items);
    }

    pub fn get(&self, hash: u32, kind: u8) -> Option<&[u8]> {
        self.0.get(&hash).filter(|d| d.first() == Some(&kind)).map(|d| &d[..])
    }

    /// Every item of one type, in a fixed order.
    pub(crate) fn of(&self, kind: u8) -> Vec<(u32, &[u8])> {
        let mut out: Vec<_> =
            self.0.iter().filter(|(_, d)| d.first() == Some(&kind)).map(|(h, d)| (*h, &d[..])).collect();
        out.sort_unstable_by_key(|i| i.0);
        out
    }
}

pub(crate) fn read_items(file: &[u8]) -> Result<Vec<(u32, Vec<u8>)>> {
    let items = index(file)?.items.into_iter();
    Ok(items
        .filter(|(_, start, _)| file.get(*start).is_some_and(|kind| MOMENTS.contains(kind) || EXTRA.contains(kind)))
        .map(|(hash, start, len)| (hash, file[start..start + len].to_vec()))
        .collect())
}

/// Which ears a sound plays in. The game stores many shots as separate left
/// and right halves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Both,
    Left,
    Right,
}

/// The settings every item in `sounds.dat54` starts with. Each `vary` is how
/// far the game moves the value up or down at random.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Header {
    /// Volume change in dB.
    pub db: f32,
    pub db_vary: f32,
    /// Pitch change in cents.
    pub cents: f32,
    pub cents_vary: f32,
    /// An angle: 0 is ahead, 45 right, 315 left.
    pub pan: Option<u16>,
    /// Seconds before it starts.
    pub delay: f32,
    pub delay_vary: f32,
    /// Seconds into the recording where it starts.
    pub start: f32,
    pub start_vary: f32,
    /// Seconds to fade in.
    pub fade_in: f32,
    /// Filters in Hz.
    pub low_pass: Option<f32>,
    pub low_pass_vary: f32,
    pub high_pass: Option<f32>,
    pub high_pass_vary: f32,
}

/// Size of the value behind each flag bit.
const WIDTHS: [usize; 32] =
    [4, 2, 2, 2, 2, 2, 2, 2, 2, 2, 4, 4, 2, 2, 2, 4, 2, 2, 2, 2, 4, 2, 1, 1, 1, 4, 4, 2, 2, 2, 2, 2];

impl Header {
    /// Also gives the place where the header ends.
    ///
    /// Four bytes of flags come first, then one value for each flag that is
    /// set. A flag byte of `AA` means that none of its eight values are there.
    pub fn read(item: &[u8]) -> (Header, usize) {
        let mut h = Header::default();
        let flags = u32_at(item, 1).unwrap_or(0);
        let mut at = 5;
        // In the first settings, how the start is measured: a part of the length or a time.
        let mut start_is_part = false;
        for bit in (0..32).filter(|b| flags >> (b & !7) & 0xFF != 0xAA && flags >> b & 1 == 1) {
            let mut raw = [0; 4];
            if let Some(b) = item.get(at..at + WIDTHS[bit]) {
                raw[..b.len()].copy_from_slice(b);
            }
            at += WIDTHS[bit];
            let whole = i32::from_le_bytes(raw) as f32;
            let short = u16::from_le_bytes([raw[0], raw[1]]);
            let (signed, plain) = (short as i16 as f32, short as f32);
            match bit {
                0 => start_is_part = raw[0] & 3 == 1,
                2 => h.db = signed / 100.0,
                3 => h.db_vary = plain / 100.0,
                4 => h.cents = signed,
                5 => h.cents_vary = plain,
                6 => h.pan = Some(short),
                8 => h.delay = plain / 1000.0,
                9 => h.delay_vary = plain / 1000.0,
                10 => h.start = whole / 1000.0,
                11 => h.start_vary = whole / 1000.0,
                12 => h.fade_in = plain / 1000.0,
                16 => h.low_pass = Some(plain).filter(|hz| *hz > 0.0),
                17 => h.low_pass_vary = plain,
                18 => h.high_pass = Some(plain).filter(|hz| *hz > 0.0),
                19 => h.high_pass_vary = plain,
                _ => {}
            }
        }
        if start_is_part {
            // The length is not known here, so these start at the beginning.
            (h.start, h.start_vary) = (0.0, 0.0);
        }
        (h, at)
    }

    pub fn side(&self) -> Side {
        match self.pan {
            Some(1..=179) => Side::Right,
            Some(181..=359) => Side::Left,
            _ => Side::Both,
        }
    }
}

/// How a group plays the sounds inside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// All at once.
    Together,
    /// One of them.
    OneOf,
}

#[derive(Clone, Debug)]
pub enum Node {
    /// Plays one sound: container hash, sound id, and which ears hear it.
    Simple(u32, u32, Side),
    Group(Mode, Vec<u32>),
    /// Automatic fire: first shot, each later shot, and the end of the burst.
    Burst([u32; 3]),
}

/// How the sounds in a group follow each other. [`Mode`] says enough to choose
/// slots; this is for playing an event as the game would.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Play {
    /// All at once.
    #[default]
    Together,
    /// One after the other.
    InTurn,
    /// Each starts this many seconds after the one before.
    Staggered(f32),
    /// One of them by weight, but not one of the last few again.
    Random { weights: Vec<f32>, memory: usize },
    /// Always this one. The others need something previews do not have, such
    /// as distance or a value set by the game.
    Only(usize),
    /// A volume curve over everything inside.
    Shaped(Envelope),
    /// Starts again after so many seconds for as long as it goes on, over what
    /// is still heard of the last time. Automatic fire works like this.
    Again { every: f32, most: Option<u32> },
}

/// Times are in seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Envelope {
    pub attack: f32,
    pub decay: f32,
    /// Level after the decay, from 0 to 1.
    pub sustain: f32,
    /// Nothing means until the sound is over.
    pub hold: Option<f32>,
    pub release: Option<f32>,
}

#[derive(Clone, Debug)]
struct Item {
    node: Node,
    header: Header,
    play: Play,
}

/// Item types that need special handling. Any other type is treated as
/// playing everything it links to.
const LOOP: u8 = 1;
const ENVELOPE: u8 = 2;
const TWIN_LOOP: u8 = 3;
const ON_STOP: u8 = 5;
const WRAPPER: u8 = 6;
const SEQUENCE: u8 = 7;
const BURST: u8 = 9;
/// Near and far version.
const CROSSFADE: u8 = 10;
const RANDOM: u8 = 14;
const STAGGERED: u8 = 17;
const SWITCH: u8 = 22;
const IF: u8 = 26;
const SOUND_SET: u8 = 32;
const ONE_OF: [u8; 3] = [RANDOM, SWITCH, IF];

/// Reads how a group plays its `count` sounds. `body` is what follows the header.
fn play_of(kind: u8, body: &[u8], count: usize) -> Play {
    let short = |at: usize| body.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
    let float = |at: usize| u32_at(body, at).map_or(0.0, f32::from_bits);
    let seconds = |ms: f32| ms / 1000.0;
    match kind {
        LOOP | TWIN_LOOP | ON_STOP | WRAPPER | CROSSFADE => Play::Only(0),
        SEQUENCE => Play::InTurn,
        STAGGERED => Play::Staggered(seconds(short(0) as f32)),
        BURST => Play::Again {
            every: seconds(short(4) as f32),
            most: Some(short(0) as u32).filter(|n| *n != u16::MAX as u32),
        },
        SWITCH => Play::Random { weights: vec![1.0; count], memory: 0 },
        RANDOM => {
            let memory = body.get(1).copied().unwrap_or(0) as usize;
            Play::Random { weights: (0..count).map(|i| float(7 + memory + i * 8)).collect(), memory }
        }
        // The first sound plays if a value set by the game passes a test. Here every value is 0.
        IF => {
            let limit = float(13);
            let pass = match body.get(12) {
                Some(0) => 0.0 < limit,
                Some(1) => 0.0 <= limit,
                Some(2) => 0.0 > limit,
                Some(3) => 0.0 >= limit,
                Some(4) => 0.0 == limit,
                _ => 0.0 != limit,
            };
            Play::Only(!pass as usize)
        }
        // Other kinds of curve change pitch or filters.
        ENVELOPE if body.get(60) == Some(&0) => {
            let time = |at| u32_at(body, at).map(|v| v as i32).filter(|v| *v >= 0).map(|v| seconds(v as f32));
            Play::Shaped(Envelope {
                attack: seconds(short(0) as f32),
                decay: seconds(short(4) as f32),
                sustain: body.get(8).map_or(1.0, |v| *v as f32 / 100.0),
                hold: time(10),
                release: time(16),
            })
        }
        _ => Play::Together,
    }
}

/// The tree in `sounds.dat54` that says which sounds an event plays.
#[derive(Default)]
pub struct SoundTree {
    items: HashMap<u32, Item>,
    /// Named entries of each sound set: name hash and event.
    sets: HashMap<u32, Vec<(u32, u32)>>,
}

/// One file's part of a [`SoundTree`].
#[derive(Default)]
pub(crate) struct Branch {
    items: Vec<(u32, Item)>,
    sets: Vec<(u32, Vec<(u32, u32)>)>,
}

impl Branch {
    pub fn read(file: &[u8]) -> Result<Self> {
        let index = index(file)?;
        let mut out = Branch { items: Vec::with_capacity(index.items.len()), sets: vec![] };
        for (hash, start, len) in index.items {
            let item = &file[start..start + len];
            let kind = item.first().copied().unwrap_or(0);
            let word = |at| u32_at(item, at).unwrap_or(0);
            let (header, end) = Header::read(item);
            let mut play = Play::Together;
            let node = if kind == SIMPLE_SOUND && len >= 13 {
                // Container, sound, then one byte at the end.
                Node::Simple(word(len - 9), word(len - 5) & gta_audio::ID_MASK, header.side())
            } else if kind == BURST && len >= 12 {
                play = play_of(kind, item.get(end..).unwrap_or_default(), 3);
                Node::Burst([word(len - 12), word(len - 8), word(len - 4)])
            } else {
                let from = index.links.partition_point(|&l| l < start);
                let places = index.links[from..].iter().copied().take_while(|&l| l + 4 <= start + len);
                let mut links: Vec<u32> = places.clone().filter_map(|l| u32_at(file, l)).collect();
                if kind == SOUND_SET {
                    // Each entry is a name, then the event it plays.
                    out.sets
                        .push((hash, places.filter_map(|l| Some((u32_at(file, l - 4)?, u32_at(file, l)?))).collect()));
                }
                if kind == WRAPPER {
                    // The second link is only a stand-in for the first.
                    links.truncate(1);
                }
                play = play_of(kind, item.get(end..).unwrap_or_default(), links.len());
                Node::Group(if ONE_OF.contains(&kind) { Mode::OneOf } else { Mode::Together }, links)
            };
            out.items.push((hash, Item { node, header, play }));
        }
        Ok(out)
    }
}

impl SoundTree {
    pub fn add(&mut self, file: &[u8]) -> Result<()> {
        self.extend(Branch::read(file)?);
        Ok(())
    }

    pub(crate) fn extend(&mut self, branch: Branch) {
        self.items.extend(branch.items);
        self.sets.extend(branch.sets);
    }

    /// The part of the tree under some events, without the sounds that `keep` turns down.
    pub(crate) fn only(&self, events: &[u32], keep: impl Fn((u32, u32)) -> bool) -> SoundTree {
        let mut out = SoundTree::default();
        let mut todo = events.to_vec();
        while let Some(h) = todo.pop() {
            let Some(item) = self.items.get(&h).filter(|_| !out.items.contains_key(&h)) else { continue };
            match &item.node {
                Node::Simple(c, id, _) if !keep((*c, *id)) => continue,
                Node::Simple(..) => {}
                Node::Group(_, inside) => todo.extend(inside),
                Node::Burst(parts) => todo.extend(parts),
            }
            out.items.insert(h, item.clone());
        }
        out
    }

    /// The event a sound set plays under a name.
    pub fn named(&self, set: u32, name: &str) -> Option<u32> {
        let name = gta_audio::name_hash(name);
        self.sets.get(&set)?.iter().find(|e| e.0 == name).map(|e| e.1)
    }

    /// Everything in a sound set: name hash and event.
    pub(crate) fn set(&self, set: u32) -> &[(u32, u32)] {
        self.sets.get(&set).map_or(&[], |s| s)
    }

    /// Volume change an event applies to everything in it, in dB.
    pub fn volume(&self, event: u32) -> f32 {
        self.items.get(&event).map_or(0.0, |i| i.header.db)
    }

    #[cfg(test)]
    pub(crate) fn set_volume(&mut self, event: u32, db: f32) {
        self.items.get_mut(&event).unwrap().header.db = db;
    }

    #[cfg(test)]
    pub(crate) fn from_nodes(nodes: Vec<(u32, Node)>) -> Self {
        SoundTree::from_items(nodes.into_iter().map(|(h, n)| (h, n, Header::default(), Play::Together)))
    }

    #[cfg(test)]
    pub(crate) fn from_items(items: impl IntoIterator<Item = (u32, Node, Header, Play)>) -> Self {
        let items = items.into_iter().map(|(h, node, header, play)| (h, Item { node, header, play })).collect();
        SoundTree { items, ..Default::default() }
    }

    pub fn node(&self, event: u32) -> Option<&Node> {
        self.items.get(&event).map(|i| &i.node)
    }

    /// An event with everything needed to play it.
    pub fn playing(&self, event: u32) -> Option<(&Node, &Header, &Play)> {
        self.items.get(&event).map(|i| (&i.node, &i.header, &i.play))
    }

    /// Sounds that only play in one ear.
    pub fn one_sided(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.items.values().filter_map(|i| match &i.node {
            Node::Simple(c, id, Side::Left | Side::Right) => Some((*c, *id)),
            _ => None,
        })
    }

    /// Every sound that any event plays, as container hash and sound id.
    pub fn all_sounds(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.items.values().filter_map(|i| match &i.node {
            Node::Simple(c, id, _) => Some((*c, *id)),
            _ => None,
        })
    }

    /// Every sound an event can play, as container hash and sound id.
    pub fn sounds(&self, event: u32) -> Vec<(u32, u32)> {
        let mut found = Vec::new();
        let mut seen = HashSet::default();
        let mut todo = vec![event];
        while let Some(h) = todo.pop() {
            if !seen.insert(h) {
                continue;
            }
            match self.node(h) {
                Some(Node::Simple(c, id, _)) => found.push((*c, *id)),
                Some(Node::Group(_, children)) => todo.extend(children),
                Some(Node::Burst(parts)) => todo.extend(parts),
                None => {}
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MULTI: u8 = 13;

    /// Builds a small `.rel` file from (hash, item bytes, link positions).
    fn file(items: &[(u32, Vec<u8>, Vec<usize>)]) -> Vec<u8> {
        let (mut data, mut idx, mut links) = (vec![0u8; 4], vec![], vec![]);
        for (h, d, l) in items {
            idx.extend([*h, data.len() as u32, d.len() as u32]);
            links.extend(l.iter().map(|p| (p + data.len() + 8) as u32));
            data.extend(d);
        }
        let mut out = 54u32.to_le_bytes().to_vec();
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        for v in [4, 0, items.len() as u32].into_iter().chain(idx).chain([links.len() as u32]).chain(links) {
            out.extend(v.to_le_bytes());
        }
        out
    }

    fn group(children: &[u32]) -> (Vec<u8>, Vec<usize>) {
        let mut d = vec![13u8, 0, 0];
        let links = (0..children.len()).map(|i| 3 + i * 4).collect();
        children.iter().for_each(|c| d.extend(c.to_le_bytes()));
        (d, links)
    }

    fn simple(container: u32, id: u32) -> Vec<u8> {
        let mut d = vec![SIMPLE_SOUND, 0, 0, 0, 0];
        d.extend(container.to_le_bytes());
        d.extend(id.to_le_bytes());
        d.push(0);
        d
    }

    fn header(flags: u32, values: &[u8]) -> (Header, usize) {
        Header::read(&[&[SIMPLE_SOUND][..], &flags.to_le_bytes(), values].concat())
    }

    #[test]
    fn reads_pan() {
        let side = |flags, values: &[u8]| header(flags, values).0.side();
        assert_eq!(side(0, &[0; 9]), Side::Both);
        assert_eq!(side(0x40, &[45, 0, 9, 9]), Side::Right);
        assert_eq!(side(0x44, &[1, 1, 0x3B, 1]), Side::Left);
        assert_eq!(header(0x44, &[0xE0, 0xFC, 45, 0]).0.db, -8.0);
        assert_eq!(header(0x40, &[45, 0]).0.db, 0.0);
        assert_eq!(side(0x41, &[1, 1, 1, 1, 45, 0]), Side::Right);
        assert_eq!(side(0xAAAA_AAAA, &[45, 0]), Side::Both);
        assert_eq!(side(0x40, &[]), Side::Both);
    }

    #[test]
    fn reads_every_group_of_the_header() {
        // Pitch, its variance, delay, low-pass, then two small values at the end.
        let (h, end) = header(0x80C1_0130, &[0x9C, 0xFF, 50, 0, 20, 0, 0xB8, 0x0B, 1, 2, 7, 7]);
        assert_eq!(
            h,
            Header { cents: -100.0, cents_vary: 50.0, delay: 0.02, low_pass: Some(3000.0), ..Default::default() }
        );
        assert_eq!(end, 5 + 12);
        // The middle group is marked as empty.
        let (h, end) = header(0x0001_AA04, &[0x9C, 0xFF, 0xB8, 0x0B]);
        assert_eq!((h.db, h.delay, h.low_pass, end), (-1.0, 0.0, Some(3000.0), 9));
    }

    #[test]
    fn reads_how_groups_play() {
        let weights =
            [&[0u8, 2, 255, 255, 2][..], &[1, 0, 0, 0], &1f32.to_le_bytes(), &[2, 0, 0, 0], &3f32.to_le_bytes()];
        assert_eq!(play_of(RANDOM, &weights.concat(), 2), Play::Random { weights: vec![1.0, 3.0], memory: 2 });
        let test = |op: u8, limit: f32| [&[0u8; 12][..], &[op], &limit.to_le_bytes()].concat();
        assert_eq!(play_of(IF, &test(2, 0.5), 2), Play::Only(1));
        assert_eq!(play_of(IF, &test(0, 0.5), 2), Play::Only(0));
        let mut curve = vec![0u8; 76];
        (curve[0], curve[4], curve[8], curve[10], curve[16]) = (10, 20, 50, 100, 200);
        let want = Envelope { attack: 0.01, decay: 0.02, sustain: 0.5, hold: Some(0.1), release: Some(0.2) };
        assert_eq!(play_of(ENVELOPE, &curve, 1), Play::Shaped(want));
        curve[10..14].fill(255);
        assert_eq!(play_of(ENVELOPE, &curve, 1), Play::Shaped(Envelope { hold: None, ..want }));
        assert_eq!(play_of(STAGGERED, &[250, 0], 2), Play::Staggered(0.25));
        let burst = |most| play_of(BURST, &[most, most, 0, 0, 77, 0, 0, 0], 3);
        assert_eq!(burst(0xFF), Play::Again { every: 0.077, most: None });
        assert_eq!(play_of(BURST, &[5, 0, 0, 0, 86, 0], 3), Play::Again { every: 0.086, most: Some(5) });
    }

    #[test]
    fn finds_named_entries() {
        let mut d = vec![SOUND_SET, 0, 0, 0, 0, 2, 0, 0, 0];
        for v in [gta_audio::name_hash("clipin"), 7, gta_audio::name_hash("clipout"), 8] {
            d.extend(v.to_le_bytes());
        }
        let mut t = SoundTree::default();
        t.add(&file(&[(1, d, vec![13, 21])])).unwrap();
        assert_eq!((t.named(1, "clipin"), t.named(1, "clipout"), t.named(1, "grab1")), (Some(7), Some(8), None));
    }

    #[test]
    fn follows_links_and_survives_loops() {
        let (a, al) = group(&[2, 3]);
        let (b, bl) = group(&[1, 4, 99]);
        let f = file(&[(1, a, al), (2, b, bl), (3, simple(7, 0xE000_0005), vec![]), (4, simple(7, 6), vec![])]);
        let mut t = SoundTree::default();
        t.add(&f).unwrap();
        assert_eq!(t.sounds(1), [(7, 5), (7, 6)]);
        assert_eq!(t.sounds(50), []);
        assert!(SoundTree::default().add(&f[..f.len() - 40]).is_err());
    }

    /// A header that is read wrongly ends in the wrong place, and then the
    /// rest of the item does not fit. Needs a game, like `tests/game.rs`.
    #[test]
    fn headers_fit_the_game() {
        let Some(game) = std::env::var_os("SOUNDSMITH_TEST_GAME").map(std::path::PathBuf::from) else {
            return println!("skipped: SOUNDSMITH_TEST_GAME is not set");
        };
        let keys = gta_archive::Keys::from_exe(&game.join("GTA5.exe")).unwrap();
        let archive = gta_archive::Volume::open(&game.join("x64/audio/audio_rel.rpf"), &keys, &|_| false).unwrap();
        let mut seen = 0;
        for f in archive.files.iter().filter(|f| f.name().ends_with("sounds.dat54.rel")) {
            let file = archive.read(f, &keys).unwrap();
            for (hash, start, len) in index(&file).unwrap().items {
                let item = &file[start..start + len];
                let (_, end) = Header::read(item);
                // One recording: a file, a sound and a slot. A group: a count and that many links.
                match item[0] {
                    SIMPLE_SOUND => assert_eq!(end + 9, len, "{hash:08x}"),
                    MULTI => assert_eq!(end + 1 + 4 * item[end] as usize, len, "{hash:08x}"),
                    _ => continue,
                }
                seen += 1;
            }
        }
        assert!(seen > 10_000, "only {seen} items");
    }
}
