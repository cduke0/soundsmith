//! Plays an event on paper: makes the game's random choices and adds up the
//! settings of every level, down to the recordings that would be heard.

use crate::rel::{Envelope, Header, Node, Play, SoundTree};
use crate::{Cut, SoundRef, Take, Voice};
use gta_audio::name_hash;
use std::collections::HashMap;

/// How many different takes are kept, and how often to try for one.
const TAKES: usize = 4;
const TRIES: usize = 12;
const MAX_DEPTH: usize = 24;
/// How long a sound lasts when another waits for it. That only happens with
/// shells that bounce and small gun parts, which last 0.1 to 0.2 seconds.
/// Reading the real lengths would take longer than the rest of the scan.
const LENGTH: f32 = 0.15;
/// Too quiet to hear under anything else.
const SILENT_DB: f32 = -60.0;
/// Filters above this do nothing.
const TOP_HZ: f32 = 20_000.0;
/// An envelope that drops to less than this has faded out.
const FADED: f32 = 0.3;

/// Which part of a burst to play. Events that are not bursts ignore it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Part {
    First,
    Later,
    End,
}

/// An event to play some seconds after the start, at a changed level.
#[derive(Clone, Copy)]
pub(crate) struct Cue {
    pub event: u32,
    pub part: Part,
    pub delay: f32,
    pub db: f32,
    /// How many seconds of a burst to play. Some guns have two that run side
    /// by side at different speeds. 0 is one start of each.
    pub length: f32,
}

impl Cue {
    pub fn new(event: u32) -> Self {
        Cue { event, part: Part::First, delay: 0.0, db: 0.0, length: 0.0 }
    }
}

pub(crate) struct Player<'a> {
    pub tree: &'a SoundTree,
    /// The file of a container.
    pub name: &'a dyn Fn(u32) -> String,
}

impl Player<'_> {
    /// A few different takes, and at least one for each of `options`. An option
    /// is a list of cues that play together. The same `seed` always gives the
    /// same takes.
    pub fn takes(&self, seed: &str, options: &[Vec<Cue>]) -> Vec<Take> {
        let mut run = Run::new(self, Some(Dice::new(seed)));
        let mut takes: Vec<Take> = Vec::new();
        for cues in options.iter().cycle().take(TRIES.max(options.len())) {
            let take = run.take(cues);
            if !take.is_empty() && !takes.iter().any(|t| same(t, &take)) {
                takes.push(take);
            }
            if takes.len() == TAKES.max(options.len()) {
                break;
            }
        }
        takes
    }

    /// Takes for something that is heard many times in a row, where small
    /// changes in level and pitch count too.
    pub fn many(&self, seed: &str, cue: Cue, count: usize) -> Vec<Take> {
        let mut run = Run::new(self, Some(Dice::new(seed)));
        let mut takes: Vec<Take> = Vec::new();
        for _ in 0..count {
            let take = run.take(&[cue]);
            if !take.is_empty() && !takes.contains(&take) {
                takes.push(take);
            }
        }
        takes
    }

    /// Every sound an event can play, with nothing left to chance.
    pub fn every(&self, event: u32) -> Take {
        let mut run = Run::new(self, None);
        run.play(event, Way::default(), 0);
        run.out
    }
}

/// Whether two takes use the same recordings. Small random changes in level and
/// pitch alone are not worth another take.
fn same(a: &Take, b: &Take) -> bool {
    a.len() == b.len() && a.iter().all(|v| b.iter().any(|w| v.sound == w.sound && v.side == w.side))
}

/// What the levels above a sound add up to. Times are from the start of the event.
#[derive(Clone, Copy, Default)]
struct Way {
    db: f32,
    cents: f32,
    at: f32,
    /// How much of what is inside to skip.
    skip: f32,
    pan: Option<u16>,
    low_pass: Option<f32>,
    high_pass: Option<f32>,
    /// When fading in is done.
    full_at: f32,
    /// When it starts to fade out, and for how long.
    stop: Option<(f32, f32)>,
}

struct Run<'a> {
    player: &'a Player<'a>,
    /// Without dice, random groups play everything and nothing varies.
    dice: Option<Dice>,
    /// The last choices of each random group.
    recent: HashMap<u32, Vec<usize>>,
    part: Part,
    length: f32,
    out: Take,
}

impl<'a> Run<'a> {
    fn new(player: &'a Player<'a>, dice: Option<Dice>) -> Self {
        Run { player, dice, recent: HashMap::new(), part: Part::First, length: 0.0, out: vec![] }
    }

    fn take(&mut self, cues: &[Cue]) -> Take {
        for cue in cues {
            (self.part, self.length) = (cue.part, cue.length);
            self.play(cue.event, Way { at: cue.delay, db: cue.db, ..Way::default() }, 0);
        }
        let mut take = std::mem::take(&mut self.out);
        take.sort_by(|a, b| a.delay.total_cmp(&b.delay).then_with(|| a.sound.cmp(&b.sound)));
        take
    }

    /// Up to `by` more or less.
    fn vary(&mut self, by: f32) -> f32 {
        self.dice.as_mut().filter(|_| by != 0.0).map_or(0.0, |d| (d.roll() * 2.0 - 1.0) * by)
    }

    /// Plays an event and gives the time it ends.
    fn play(&mut self, event: u32, way: Way, depth: usize) -> f32 {
        let Some((node, header, play)) = self.player.tree.playing(event).filter(|_| depth < MAX_DEPTH) else {
            return way.at;
        };
        let mut way = self.step(way, header);
        let inside = match node {
            Node::Simple(container, id, _) => return self.sound(*container, *id, way),
            Node::Burst([first, later, end]) => {
                let every = if let Play::Again { every, .. } = play { *every } else { 0.0 };
                let starts = match self.part {
                    Part::First | Part::Later if every > 0.0 => (self.length / every).round().max(1.0) as usize,
                    _ => 1,
                };
                let at = way.at;
                return (0..starts).fold(at, |over, i| {
                    let part = match self.part {
                        Part::End => end,
                        Part::First if i == 0 => first,
                        _ => later,
                    };
                    way.at = at + i as f32 * every;
                    over.max(self.play(*part, way, depth + 1))
                });
            }
            Node::Group(_, inside) => inside,
        };
        let random = matches!(play, Play::Random { .. });
        let one = match if random && self.dice.is_none() { &Play::Together } else { play } {
            Play::Together => {
                return inside.iter().map(|e| self.play(*e, way, depth + 1)).fold(way.at, f32::max);
            }
            Play::InTurn => {
                for e in inside {
                    way.at = self.play(*e, way, depth + 1);
                    way.skip = 0.0;
                }
                return way.at;
            }
            Play::Staggered(gap) => {
                let at = way.at;
                return inside.iter().enumerate().fold(at, |end, (i, e)| {
                    way.at = at + i as f32 * gap;
                    end.max(self.play(*e, way, depth + 1))
                });
            }
            Play::Random { weights, memory } => self.choose(event, weights, *memory),
            Play::Only(i) => *i,
            // Only bursts have this, and they are dealt with above.
            Play::Again { .. } => 0,
            Play::Shaped(envelope) => {
                way.shape(envelope);
                0
            }
        };
        inside.get(one).map_or(way.at, |e| self.play(*e, way, depth + 1))
    }

    /// Applies an item's own settings.
    fn step(&mut self, mut way: Way, h: &Header) -> Way {
        way.db += h.db + self.vary(h.db_vary);
        way.cents += h.cents + self.vary(h.cents_vary);
        let wait = (h.delay + self.vary(h.delay_vary)).max(0.0);
        way.at += (wait - way.skip).max(0.0);
        way.skip = (way.skip - wait).max(0.0) + (h.start + self.vary(h.start_vary)).max(0.0);
        way.full_at = way.full_at.max(way.at + h.fade_in);
        // The left and right halves are set on the recordings, inside groups that say "ahead".
        way.pan = h.pan.or(way.pan);
        let low = h.low_pass.map(|hz| hz + self.vary(h.low_pass_vary));
        way.low_pass = [way.low_pass, low].into_iter().flatten().reduce(f32::min);
        let high = h.high_pass.map(|hz| hz + self.vary(h.high_pass_vary));
        way.high_pass = [way.high_pass, high].into_iter().flatten().reduce(f32::max);
        way
    }

    /// Picks one by weight, leaving out the last few picks as the game does.
    fn choose(&mut self, event: u32, weights: &[f32], memory: usize) -> usize {
        let roll = self.dice.as_mut().map_or(0.0, Dice::roll);
        let recent = self.recent.entry(event).or_default();
        let free = |i: usize| memory >= weights.len() || !recent.contains(&i);
        let weight = |i: usize| if free(i) { weights[i].max(0.0) } else { 0.0 };
        let mut left = roll * (0..weights.len()).map(weight).sum::<f32>();
        let mut pick = 0;
        for i in (0..weights.len()).filter(|i| weight(*i) > 0.0) {
            pick = i;
            left -= weight(i);
            if left < 0.0 {
                break;
            }
        }
        recent.push(pick);
        if recent.len() > memory {
            recent.remove(0);
        }
        pick
    }

    fn sound(&mut self, container: u32, id: u32, way: Way) -> f32 {
        let mut end = way.at + ((LENGTH - way.skip) / 2f32.powf(way.cents / 1200.0)).max(0.0);
        let mut cut = None;
        if let Some((at, fade)) = way.stop {
            end = end.min(at + fade);
            // The fade may already be under way when the sound starts.
            let after = at - way.at;
            let fade = fade + after.min(0.0);
            if fade < 0.0 || after.max(0.0) + fade <= 0.0 {
                return way.at;
            }
            cut = Some(Cut { after: round(after.max(0.0), 1000.0), fade: round(fade, 1000.0) });
        }
        if way.db < SILENT_DB {
            return end;
        }
        let side = Header { pan: way.pan, ..Header::default() }.side();
        self.out.push(Voice {
            sound: SoundRef { file: (self.player.name)(container), id },
            side,
            pan: round(pan(way.pan), 100.0),
            db: round(way.db, 10.0),
            cents: way.cents.round(),
            delay: round(way.at, 1000.0),
            low_pass: way.low_pass.filter(|hz| *hz < TOP_HZ).map(f32::round),
            high_pass: way.high_pass.filter(|hz| *hz > 1.0).map(f32::round),
            start: round(way.skip, 1000.0),
            fade_in: round((way.full_at - way.at).max(0.0), 1000.0),
            cut,
        });
        end
    }
}

impl Way {
    fn shape(&mut self, e: &Envelope) {
        self.full_at = self.full_at.max(self.at + e.attack);
        let stop = if e.decay > 0.0 && e.sustain <= FADED {
            Some((self.at + e.attack, e.decay))
        } else {
            if e.decay == 0.0 {
                self.db += 20.0 * e.sustain.max(1e-6).log10();
            }
            e.hold.zip(e.release).map(|(hold, release)| (self.at + e.attack + e.decay + hold, release))
        };
        // The one that is over first wins.
        self.stop = [self.stop, stop].into_iter().flatten().reduce(|a, b| if b.0 + b.1 < a.0 + a.1 { b } else { a });
    }
}

/// From -1 for all left to 1 for all right. The speakers are at 45 degrees.
fn pan(angle: Option<u16>) -> f32 {
    let a = angle.unwrap_or(0) as f32 % 360.0;
    let side = if a > 180.0 { -1.0 } else { 1.0 };
    let off = if a > 180.0 { 360.0 - a } else { a };
    side * (off.min(180.0 - off) / 45.0).min(1.0)
}

fn round(v: f32, parts: f32) -> f32 {
    (v * parts).round() / parts
}

/// Random numbers that are the same on every computer.
struct Dice(u64);

impl Dice {
    fn new(seed: &str) -> Self {
        Dice(name_hash(seed) as u64)
    }

    /// From 0 up to 1. This is SplitMix64.
    fn roll(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rel::{Mode, Side};

    type Item = (u32, Node, Header, Play);

    fn sound(id: u32, h: Header) -> Item {
        (id, Node::Simple(1, id, h.side()), h, Play::Together)
    }

    fn group(id: u32, inside: &[u32], h: Header, play: Play) -> Item {
        (id, Node::Group(Mode::Together, inside.to_vec()), h, play)
    }

    fn takes(items: Vec<Item>, part: Part) -> Vec<Take> {
        let tree = SoundTree::from_items(items);
        let player = Player { tree: &tree, name: &|_| "resident/weapons".into() };
        player.takes("test", &[vec![Cue { part, ..Cue::new(100) }]])
    }

    fn ids(take: &Take) -> Vec<u32> {
        take.iter().map(|v| v.sound.id).collect()
    }

    #[test]
    fn adds_up_every_level() {
        let top =
            Header { db: -6.0, cents: 100.0, delay: 0.1, low_pass: Some(5000.0), pan: Some(0), ..Default::default() };
        let low = Header { db: 2.0, delay: 0.05, low_pass: Some(8000.0), pan: Some(315), ..Default::default() };
        let quiet = Header { db: -90.0, ..Default::default() };
        let t = takes(
            vec![
                group(100, &[1, 2, 3], top, Play::Together),
                sound(1, low),
                sound(2, Header::default()),
                sound(3, quiet),
            ],
            Part::First,
        );
        assert_eq!(t.len(), 1);
        assert_eq!(ids(&t[0]), [2, 1]);
        let v = &t[0][1];
        assert_eq!((v.db, v.cents, v.delay, v.low_pass), (-4.0, 100.0, 0.15, Some(5000.0)));
        assert_eq!((v.side, v.pan, t[0][0].side), (Side::Left, -1.0, Side::Both));
    }

    #[test]
    fn random_groups_do_not_repeat_and_are_the_same_every_time() {
        let items = || {
            let random = Play::Random { weights: vec![1.0, 1.0, 1.0, 0.0], memory: 2 };
            let mut all = vec![group(100, &[1, 2, 3, 4], Header::default(), random)];
            all.extend((1..=4).map(|i| sound(i, Header::default())));
            all
        };
        let t = takes(items(), Part::First);
        let mut seen: Vec<u32> = t.iter().flat_map(ids).collect();
        seen.sort_unstable();
        assert_eq!(seen, [1, 2, 3]);
        assert_eq!(t, takes(items(), Part::First));
    }

    #[test]
    fn envelopes_cut_sounds_short() {
        let env = |e| Play::Shaped(e);
        let short = Envelope { attack: 0.0, decay: 0.0, sustain: 1.0, hold: Some(0.1), release: Some(0.05) };
        let late = Header { delay: 0.12, ..Default::default() };
        let gone = Header { delay: 0.2, ..Default::default() };
        let items = vec![
            group(100, &[50], Header::default(), env(short)),
            group(50, &[1, 2, 3], Header::default(), Play::Together),
            sound(1, Header::default()),
            sound(2, late),
            sound(3, gone),
        ];
        let t = takes(items, Part::First).remove(0);
        assert_eq!(ids(&t), [1, 2]);
        assert_eq!(t[0].cut, Some(Cut { after: 0.1, fade: 0.05 }));
        assert_eq!(t[1].cut, Some(Cut { after: 0.0, fade: 0.03 }));
        // A quick drop to nothing is a fade, even if it is then held.
        let drop = Envelope { attack: 0.01, decay: 0.09, sustain: 0.1, hold: None, release: None };
        let t = takes(vec![group(100, &[1], Header::default(), env(drop)), sound(1, Header::default())], Part::First)
            .remove(0);
        assert_eq!((t[0].cut, t[0].fade_in), (Some(Cut { after: 0.01, fade: 0.09 }), 0.01));
    }

    #[test]
    fn a_start_inside_a_group_skips_its_delays_first() {
        let top = Header { start: 0.3, ..Default::default() };
        let late = Header { delay: 0.5, ..Default::default() };
        let t = takes(
            vec![group(100, &[1, 2], top, Play::Together), sound(1, late), sound(2, Header::default())],
            Part::First,
        );
        let of = |id| t[0].iter().find(|v| v.sound.id == id).unwrap();
        assert_eq!((of(1).delay, of(1).start), (0.2, 0.0));
        assert_eq!((of(2).delay, of(2).start), (0.0, 0.3));
    }

    #[test]
    fn sequences_wait_and_bursts_have_parts() {
        let octave = Header { cents: 1200.0, ..Default::default() };
        let items = || {
            vec![
                (100, Node::Burst([50, 3, 99]), Header::default(), Play::Together),
                group(50, &[1, 2, 3], Header::default(), Play::InTurn),
                sound(1, octave),
                sound(2, Header::default()),
                sound(3, Header::default()),
            ]
        };
        let first = takes(items(), Part::First).remove(0);
        assert_eq!(first.iter().map(|v| v.delay).collect::<Vec<_>>(), [0.0, 0.075, 0.225]);
        assert_eq!(ids(&takes(items(), Part::Later)[0]), [3]);
        assert!(takes(items(), Part::End).is_empty());
    }

    #[test]
    fn bursts_side_by_side_keep_their_own_speed() {
        let again = |every| Play::Again { every, most: None };
        let varied = Header { cents_vary: 50.0, ..Default::default() };
        let tree = SoundTree::from_items(vec![
            group(100, &[60, 30], Header::default(), Play::Together),
            (60, Node::Burst([1, 2, 99]), Header::default(), again(0.06)),
            (30, Node::Burst([3, 3, 99]), Header::default(), again(0.03)),
            sound(1, Header::default()),
            sound(2, Header::default()),
            sound(3, varied),
        ]);
        let player = Player { tree: &tree, name: &|_| "resident/weapons".into() };
        let of = |part, length| {
            let take = player.many("test", Cue { part, length, ..Cue::new(100) }, 1).remove(0);
            take.iter().map(|v| (v.sound.id, v.delay)).collect::<Vec<_>>()
        };
        assert_eq!(of(Part::First, 0.06), [(1, 0.0), (3, 0.0), (3, 0.03)]);
        assert_eq!(of(Part::Later, 0.06), [(2, 0.0), (3, 0.0), (3, 0.03)]);
        assert_eq!(of(Part::Later, 0.0), [(2, 0.0), (3, 0.0)]);
        // The recordings are the same, but not how they are played.
        assert_eq!(player.many("test", Cue { part: Part::Later, ..Cue::new(100) }, 6).len(), 6);
    }

    #[test]
    fn pans_like_two_speakers() {
        let at = |a| (pan(Some(a)) * 100.0).round();
        assert_eq!(
            [at(0), at(45), at(90), at(180), at(315), at(345), at(15)],
            [0.0, 100.0, 100.0, 0.0, -100.0, -33.0, 33.0]
        );
    }
}
