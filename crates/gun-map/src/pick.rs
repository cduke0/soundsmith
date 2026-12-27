//! Chooses which slots should carry a new gunshot.
//!
//! The game builds a shot from several sounds played together, often with
//! separate left and right halves, and automatic guns use different ones for
//! the first shot, later shots and the end of a burst. A complete gunshot in
//! every slot would play several times over. In only one half, it would play
//! in one ear.

use crate::rel::{Mode, Node, Side, SoundTree};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};

type Id = (u32, u32);
type Choice = BTreeSet<Id>;

/// Limits on how many options are tried, so odd data cannot stall the scan.
const MAX_CHOICES: usize = 32;
const KEEP: usize = 12;
const MAX_DEPTH: usize = 20;
const ROUNDS: usize = 3;

/// Scores, in "other guns affected". Stacked shots are much worse than
/// sharing a slot with a few more guns.
const COPY_COST: usize = 40;
const END_COST: usize = 6;
/// Using none of the gun's own sounds.
const NOT_OWN_COST: usize = 4;

/// How well the chosen slots work.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fit {
    /// Most times the new sound plays at once in one ear. 1 is ideal.
    pub copies: u32,
    /// Some shots would be silent.
    pub gaps: bool,
    /// Some shots would only play in one ear.
    pub one_ear: bool,
    /// The new sound also plays when a burst ends.
    pub plays_at_end: bool,
}

#[derive(Default)]
pub struct Picked {
    pub sounds: Choice,
    pub fit: Fit,
    /// Slots to turn down, in dB, so both ears are equally loud.
    pub trims: Vec<(Id, f32)>,
}

/// What a container may be used for.
#[derive(Clone, Copy, PartialEq)]
pub enum Use {
    /// The gun's own shot file.
    Own,
    /// Layers shared between guns, which hold the other half of many shots.
    Shared,
    No,
}

pub struct Picker<'a> {
    pub tree: &'a SoundTree,
    pub usage: &'a dyn Fn(u32) -> Use,
    /// Guns that play each sound.
    pub users: HashMap<Id, BTreeSet<usize>>,
}

/// One gun's events, split up.
struct Moments {
    shots: Vec<u32>,
    ends: Vec<u32>,
}

/// Fewest and most times something plays, for the left and right ear.
type Plays = [(u32, u32); 2];

/// The events a gun really plays when fired. Automatic guns also list a
/// generic single shot that most of them share.
pub fn fired(tree: &SoundTree, events: &[u32]) -> Vec<u32> {
    let bursts: Vec<u32> = events.iter().copied().filter(|&e| burst(tree, e).is_some()).collect();
    if bursts.is_empty() {
        events.to_vec()
    } else {
        bursts
    }
}

/// The first shot, later shots and end of an automatic gun's event.
pub(crate) fn burst(tree: &SoundTree, event: u32) -> Option<[u32; 3]> {
    let mut event = event;
    for _ in 0..=MAX_DEPTH {
        match tree.node(event)? {
            Node::Burst(parts) => return Some(*parts),
            // A burst can sit inside a wrapper.
            Node::Group(_, links) if links.len() == 1 => event = links[0],
            _ => return None,
        }
    }
    None
}

/// Which sounds may be used. Later ones reach further into other guns, so
/// they are only tried when the earlier ones leave an ear empty.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Reach {
    Own,
    /// Shared left and right halves.
    Halves,
    Anything,
}

impl Picker<'_> {
    /// Picks for several guns, one list of events each. Guns that share sounds
    /// choose together, so the result still works when all of them are changed.
    pub fn pick_all(&self, guns: &[Vec<u32>]) -> Vec<Picked> {
        let moments: Vec<Moments> = guns.iter().map(|e| self.moments(e)).collect();
        let mut picked: Vec<Choice> = vec![Choice::new(); guns.len()];
        // Each round lets every gun react to what the others chose.
        for _ in 0..ROUNDS {
            for (i, m) in moments.iter().enumerate() {
                let others =
                    picked.iter().enumerate().filter(|(j, _)| *j != i).flat_map(|(_, p)| p.iter().copied()).collect();
                picked[i] = self.pick(m, &others);
            }
        }
        let all: Choice = picked.iter().flatten().copied().collect();
        picked
            .into_iter()
            .zip(&moments)
            .map(|(sounds, m)| {
                let fit = if sounds.is_empty() { Fit::default() } else { self.fit(&m.shots, &m.ends, &all) };
                let trims = self.trims(&m.shots, &sounds);
                Picked { sounds, fit, trims }
            })
            .collect()
    }

    /// Picks slots for many events that are set as one, each with how often it
    /// is used, so that a new sound plays once in each ear. It starts with the
    /// sounds that serve the most events, and adds others only where that
    /// makes fewer events play twice than it saves from being silent.
    pub(crate) fn cover(&self, events: &[(u32, usize)]) -> Choice {
        let mut chosen = Choice::new();
        for (ear, not) in [Side::Right, Side::Left].into_iter().enumerate() {
            let options: BTreeSet<Choice> = events.iter().flat_map(|e| self.choices(e.0, not, Reach::Own, 0)).collect();
            // Events that always play come first, then those where only some variants can.
            for always in [true, false] {
                let heard = |c: &Choice, event: u32| {
                    let (least, most) = self.plays(event, c, 0)[ear];
                    (if always { least } else { most }) > 0
                };
                loop {
                    let silent: Vec<_> = events.iter().filter(|e| !heard(&chosen, e.0)).collect();
                    let score = |option: &Choice| {
                        let both: Choice = chosen.union(option).copied().collect();
                        let saved: usize = silent.iter().filter(|e| heard(&both, e.0)).map(|e| e.1).sum();
                        let copies = |c: &Choice, event| self.plays(event, c, 0)[ear].1;
                        let twice = |e: &&(u32, usize)| copies(&both, e.0) > copies(&chosen, e.0).max(1);
                        let doubled: usize = events.iter().filter(twice).map(|e| e.1).sum();
                        let users: usize = option.iter().filter_map(|c| self.users.get(c)).map(BTreeSet::len).sum();
                        (saved as i64 - doubled as i64, Reverse(users), Reverse(option.len()), both)
                    };
                    match options.iter().map(score).max() {
                        Some((gain, _, _, both)) if gain > 0 => chosen = both,
                        _ => break,
                    }
                }
            }
        }
        chosen
    }

    fn moments(&self, events: &[u32]) -> Moments {
        let mut m = Moments { shots: vec![], ends: vec![] };
        for e in fired(self.tree, events) {
            match burst(self.tree, e) {
                Some([first, repeat, end]) => {
                    m.shots.extend([first, repeat]);
                    m.ends.push(end);
                }
                None if self.tree.node(e).is_some() => m.shots.push(e),
                None => {}
            }
        }
        m.shots.retain(|&s| self.tree.sounds(s).iter().any(|(c, _)| (self.usage)(*c) == Use::Own));
        m
    }

    /// `others` are slots that linked guns fill; they count as playing too.
    fn pick(&self, m: &Moments, others: &Choice) -> Choice {
        let mut picks = vec![Choice::new()];
        for (i, &shot) in m.shots.iter().enumerate() {
            for (ear, not) in [Side::Right, Side::Left].into_iter().enumerate() {
                let options = self.options(shot, ear, not);
                if options.is_empty() {
                    continue;
                }
                let mut next: Vec<Choice> = Vec::new();
                for p in &picks {
                    for o in &options {
                        let both: Choice = p.union(o).copied().collect();
                        if !next.contains(&both) {
                            next.push(both);
                        }
                    }
                }
                next.sort_by_cached_key(|c| self.score(&m.shots[..=i], ear == 1, &m.ends, c, others));
                next.truncate(KEEP);
                picks = next;
            }
        }
        picks.swap_remove(0)
    }

    fn options(&self, shot: u32, ear: usize, not: Side) -> Vec<Choice> {
        let mut found = vec![];
        for reach in [Reach::Own, Reach::Halves, Reach::Anything] {
            let next = self.choices(shot, not, reach, 0);
            if next.iter().any(|c| self.plays(shot, c, 0)[ear].0 > 0) {
                return next;
            }
            if !next.is_empty() {
                found = next;
            }
        }
        found
    }

    /// Sets of sounds that would each give one shot for this event, leaving
    /// out sounds that only play on the side `not`.
    fn choices(&self, event: u32, not: Side, reach: Reach, depth: usize) -> Vec<Choice> {
        if depth > MAX_DEPTH {
            return vec![];
        }
        let of = |links: &[u32]| -> Vec<Vec<Choice>> {
            links.iter().map(|l| self.choices(*l, not, reach, depth + 1)).filter(|c| !c.is_empty()).collect()
        };
        let mut out: Vec<Choice> = match self.tree.node(event) {
            Some(Node::Simple(c, id, side))
                if *side != not
                    && match (self.usage)(*c) {
                        Use::Own => true,
                        Use::Shared => reach > if *side == Side::Both { Reach::Halves } else { Reach::Own },
                        Use::No => false,
                    } =>
            {
                vec![Choice::from([(*c, *id)])]
            }
            // Every alternative needs a sound, so take one from each.
            Some(Node::Group(Mode::OneOf, links)) => {
                let each = of(links);
                let most = each.iter().map(Vec::len).max().unwrap_or(0);
                (0..most).map(|i| each.iter().flat_map(|c| c[i % c.len()].iter().copied()).collect()).collect()
            }
            Some(Node::Group(Mode::Together, links)) => of(links).into_iter().flatten().collect(),
            Some(Node::Burst(parts)) => of(parts).into_iter().flatten().collect(),
            _ => vec![],
        };
        let mut seen = BTreeSet::new();
        out.retain(|c| seen.insert(c.clone()));
        out.truncate(MAX_CHOICES);
        out
    }

    fn plays(&self, event: u32, chosen: &Choice, depth: usize) -> Plays {
        if depth > MAX_DEPTH {
            return Plays::default();
        }
        match self.tree.node(event) {
            Some(Node::Simple(c, id, side)) if chosen.contains(&(*c, *id)) => {
                let ear = |silent| if *side == silent { (0, 0) } else { (1, 1) };
                [ear(Side::Right), ear(Side::Left)]
            }
            Some(Node::Group(mode, links)) => {
                let each = links.iter().map(|l| self.plays(*l, chosen, depth + 1));
                let join = |a: (u32, u32), b: (u32, u32)| match mode {
                    Mode::Together => (a.0 + b.0, a.1 + b.1),
                    Mode::OneOf => (a.0.min(b.0), a.1.max(b.1)),
                };
                each.reduce(|a, b| [join(a[0], b[0]), join(a[1], b[1])]).unwrap_or_default()
            }
            Some(Node::Burst(parts)) => self.plays(parts[0], chosen, depth + 1),
            _ => Plays::default(),
        }
    }

    fn fit(&self, shots: &[u32], ends: &[u32], chosen: &Choice) -> Fit {
        let mut f = Fit::default();
        for &s in shots {
            let [l, r] = self.plays(s, chosen, 0);
            f.gaps |= l.0 == 0 && r.0 == 0;
            f.one_ear |= (l.0 == 0) != (r.0 == 0);
            f.copies = f.copies.max(l.1).max(r.1);
        }
        f.plays_at_end = ends.iter().any(|&e| self.plays(e, chosen, 0).iter().any(|p| p.1 > 0));
        f
    }

    /// Loudest level each chosen one-sided sound reaches in an event.
    fn levels(&self, event: u32, chosen: &Choice, db: f32, depth: usize, out: &mut [HashMap<Id, f32>; 2]) {
        if depth > MAX_DEPTH {
            return;
        }
        let db = db + self.tree.volume(event);
        match self.tree.node(event) {
            Some(Node::Simple(c, id, side)) if chosen.contains(&(*c, *id)) => {
                for (ear, silent) in [Side::Right, Side::Left].into_iter().enumerate() {
                    if *side != silent {
                        let level = out[ear].entry((*c, *id)).or_insert(db);
                        *level = level.max(db);
                    }
                }
            }
            Some(Node::Group(_, links)) => {
                links.iter().for_each(|l| self.levels(*l, chosen, db, depth + 1, out));
            }
            _ => {}
        }
    }

    /// The loudest level in each ear, and how loud each sound is there.
    fn balance(&self, shot: u32, chosen: &Choice) -> ([f32; 2], [HashMap<Id, f32>; 2]) {
        let mut levels = Default::default();
        self.levels(shot, chosen, 0.0, 0, &mut levels);
        let top = |e: usize| levels[e].values().copied().fold(f32::NEG_INFINITY, f32::max);
        ([top(0), top(1)], levels)
    }

    /// How far apart the two ears are at worst, in dB.
    fn lean(&self, shots: &[u32], chosen: &Choice) -> f32 {
        shots
            .iter()
            .map(|&s| self.balance(s, chosen).0)
            .filter(|t| t[0].is_finite() && t[1].is_finite())
            .map(|t| (t[0] - t[1]).abs())
            .fold(0.0, f32::max)
    }

    fn trims(&self, shots: &[u32], chosen: &Choice) -> Vec<(Id, f32)> {
        let mut trims: HashMap<Id, f32> = HashMap::new();
        for &s in shots {
            let (top, levels) = self.balance(s, chosen);
            if !top.iter().all(|t| t.is_finite()) {
                continue;
            }
            for ear in 0..2 {
                for (id, level) in &levels[ear] {
                    // A sound heard in both ears cannot cause a lean.
                    if levels[1 - ear].contains_key(id) {
                        continue;
                    }
                    let cut = (top[1 - ear] - level).min(0.0);
                    let t = trims.entry(*id).or_insert(cut);
                    // Used in several places: cut only as much as all need.
                    *t = t.max(cut);
                }
            }
        }
        let mut out: Vec<_> = trims.into_iter().filter(|t| t.1 < -0.5).collect();
        out.sort_by_key(|t| t.0);
        out
    }

    /// Lower is better. `ears` is false while only the left has been chosen.
    fn score(
        &self,
        shots: &[u32],
        ears: bool,
        ends: &[u32],
        chosen: &Choice,
        others: &Choice,
    ) -> (bool, bool, usize, usize, usize) {
        let alone = self.fit(shots, ends, chosen);
        let both = self.fit(shots, ends, &chosen.union(others).copied().collect());
        let affected: BTreeSet<usize> = chosen.iter().filter_map(|c| self.users.get(c)).flatten().copied().collect();
        let own = chosen.iter().any(|c| (self.usage)(c.0) == Use::Own);
        let cost = both.copies.saturating_sub(1) as usize * COPY_COST
            + both.plays_at_end as usize * END_COST
            + affected.len()
            + self.lean(shots, chosen).round() as usize
            + if own { 0 } else { NOT_OWN_COST };
        (alone.gaps, ears && alone.one_ear, cost, chosen.difference(others).count(), chosen.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Side::*;

    const OWN: u32 = 1;
    const SHARED: u32 = 2;
    const OTHER: u32 = 3;

    fn all(links: &[u32]) -> Node {
        Node::Group(Mode::Together, links.to_vec())
    }
    fn any(links: &[u32]) -> Node {
        Node::Group(Mode::OneOf, links.to_vec())
    }
    fn own(id: u32, side: Side) -> (u32, Node) {
        (id, Node::Simple(OWN, id, side))
    }
    fn shared(id: u32, side: Side) -> (u32, Node) {
        (id, Node::Simple(SHARED, id, side))
    }

    fn run(nodes: Vec<(u32, Node)>, users: &[(Id, usize)], guns: &[u32]) -> Vec<Picked> {
        run_tree(SoundTree::from_nodes(nodes), users, guns)
    }

    fn run_tree(tree: SoundTree, users: &[(Id, usize)], guns: &[u32]) -> Vec<Picked> {
        let usage = |c| match c {
            OWN => Use::Own,
            SHARED => Use::Shared,
            _ => Use::No,
        };
        let users = users.iter().map(|(id, n)| (*id, (0..*n).collect())).collect();
        Picker { tree: &tree, usage: &usage, users }.pick_all(&guns.iter().map(|g| vec![*g]).collect::<Vec<_>>())
    }

    fn good() -> Fit {
        Fit { copies: 1, ..Fit::default() }
    }

    #[test]
    fn fills_both_ears_with_the_least_shared_partner() {
        let nodes =
            vec![(1, all(&[10, 11, 12, 13])), own(10, Right), shared(11, Left), shared(12, Left), shared(13, Both)];
        let p = run(nodes, &[((SHARED, 11), 20), ((SHARED, 12), 2), ((SHARED, 13), 30)], &[1]).remove(0);
        assert_eq!(p.sounds, Choice::from([(OWN, 10), (SHARED, 12)]));
        assert_eq!(p.fit, good());
    }

    #[test]
    fn covers_many_events_without_playing_twice() {
        // Most events have 10 with 11 or 12 on top, a few only have 13, and one has both.
        let nodes = vec![
            (1, all(&[10, 11])),
            (2, all(&[10, 12])),
            (3, any(&[13, 14])),
            (4, all(&[10, 3])),
            own(10, Both),
            own(11, Both),
            own(12, Both),
            own(13, Both),
            own(14, Both),
        ];
        let tree = SoundTree::from_nodes(nodes);
        let picker = Picker { tree: &tree, usage: &|_| Use::Own, users: HashMap::new() };
        let slots = |ids: &[u32]| -> Choice { ids.iter().map(|id| (OWN, *id)).collect() };
        assert_eq!(picker.cover(&[(1, 5), (2, 5), (3, 2), (4, 1)]), slots(&[10, 13, 14]));
        // Not worth it when it would double more than it saves.
        assert_eq!(picker.cover(&[(1, 5), (2, 5), (3, 2), (4, 3)]), slots(&[10]));
    }

    #[test]
    fn evens_out_the_ears() {
        let nodes = || vec![(1, all(&[2, 11, 12])), (2, all(&[10])), own(10, Right), own(11, Left), own(12, Left)];
        // 10 is 8 dB down through its group, so 12 is the better partner.
        let mut t = SoundTree::from_nodes(nodes());
        t.set_volume(2, -8.0);
        t.set_volume(12, -8.0);
        let p = run_tree(t, &[], &[1]).remove(0);
        assert_eq!(p.sounds, Choice::from([(OWN, 10), (OWN, 12)]));
        assert!(p.trims.is_empty());
        // With no even partner, the louder side is turned down.
        let mut t = SoundTree::from_nodes(nodes());
        t.set_volume(2, -8.0);
        t.set_volume(12, -3.0);
        let p = run_tree(t, &[], &[1]).remove(0);
        assert_eq!(p.trims, [((OWN, 12), -5.0)]);
    }

    #[test]
    fn automatic_gun_gets_one_shot_per_bullet_in_each_ear() {
        // 11 plays at the end too, so 12 is the better first shot.
        let nodes = vec![
            (1, Node::Burst([2, 3, 4])),
            (2, all(&[11, 12, 20])),
            (3, any(&[5, 6])),
            (5, all(&[13, 14])),
            (6, all(&[15, 16])),
            (4, all(&[11])),
            (20, Node::Simple(OTHER, 20, Both)),
            own(11, Both),
            own(12, Both),
            own(13, Left),
            shared(14, Right),
            own(15, Left),
            shared(16, Right),
        ];
        let p = run(nodes, &[], &[1]).remove(0);
        assert_eq!(p.sounds, Choice::from([(OWN, 12), (OWN, 13), (SHARED, 14), (OWN, 15), (SHARED, 16)]));
        assert_eq!(p.fit, good());
    }

    #[test]
    fn linked_guns_choose_the_same_slot() {
        // Alone, the first gun could take 11 and the third has to take 12, and
        // changing both would play two shots at once.
        for order in [[1, 2, 3], [3, 2, 1], [2, 1, 3]] {
            let nodes = vec![
                (1, all(&[11, 12])),
                (2, all(&[12, 13, 11])),
                (3, all(&[12])),
                own(11, Both),
                own(12, Both),
                own(13, Both),
            ];
            let p = run(nodes, &[], &order);
            assert!(p.iter().all(|p| p.sounds == Choice::from([(OWN, 12)]) && p.fit == good()), "{order:?}");
        }
    }

    #[test]
    fn reports_what_it_cannot_avoid() {
        let gap = run(vec![(1, any(&[2, 3])), own(2, Both), (3, Node::Simple(OTHER, 3, Both))], &[], &[1]);
        assert!(gap[0].fit.gaps);
        let twice = run(vec![(1, all(&[2, 2])), own(2, Both)], &[], &[1]);
        assert_eq!(twice[0].fit.copies, 2);
        let half = run(vec![(1, all(&[2])), own(2, Right)], &[], &[1]);
        assert!(half[0].fit.one_ear && !half[0].fit.gaps);
        assert!(run(vec![], &[], &[9])[0].sounds.is_empty());
    }

    #[test]
    fn loops_in_the_data_do_not_hang() {
        assert!(run(vec![(1, all(&[2])), (2, any(&[1]))], &[], &[1])[0].sounds.is_empty());
    }
}
