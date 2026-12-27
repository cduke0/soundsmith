//! Finds sudden sounds, such as gunshots, in a long recording.

use crate::spectrum::Spectrum;
use crate::{split, Clip};
use serde::Serialize;

/// How long one step of the search is.
const STEP: f32 = 0.005;
/// How much louder than just before a sound must be to count.
const LEAST_RISE_DB: f32 = 6.0;
/// Sounds this far below the loudest one are ignored.
const RANGE_DB: f32 = 40.0;
/// Fast guns fire about every 60 ms.
const LEAST_GAP: usize = 12;
/// A second bump this soon after a sound may be its echo.
const ECHO_GAP: usize = 50;
/// Two bangs closer than this are one shot with two layers, unless there are more.
const PAIR_GAP: usize = 18;
/// The sound has ended once it is this far below its peak.
const ENDED_DB: f32 = 30.0;
const SHORTEST: usize = 10;
const LONGEST: usize = 300;

/// A guess at what was heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MomentKind {
    /// A burst of noise with a fading tail, like a gunshot.
    Shot,
    /// Short, bright and ringing, like a headshot marker.
    Ding,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Moment {
    /// Seconds into the recording.
    pub start: f32,
    pub end: f32,
    /// Higher is louder and more sudden. Shots are usually above 8.
    pub strength: f32,
    pub kind: MomentKind,
}

/// A sudden rise, before it is known what it is.
#[derive(Clone, Copy)]
struct Rise {
    at: usize,
    sudden: f32,
    peak: f32,
    kind: MomentKind,
}

impl Clip {
    pub fn moments(&self) -> Vec<Moment> {
        let step = ((self.rate as f32 * STEP) as usize).max(1);
        let parts: Vec<[f32; 3]> = split::steps(&self.samples, self.rate, step).iter().map(|s| s.power).collect();
        // Voices, music and engines are mostly low and middle. Shots and dings
        // reach much higher, so the high part counts for more.
        let power: Vec<f32> = parts.iter().map(|p| p[0] * 0.3 + p[1] + p[2] * 4.0 + 1e-10).collect();
        let loudest = db(power.iter().copied().fold(0.0, f32::max));
        if loudest < -60.0 {
            return Vec::new();
        }
        let mean = |from: usize, to: usize| {
            let part = &power[from.min(power.len())..to.min(power.len())];
            part.iter().sum::<f32>() / part.len().max(1) as f32
        };
        // How far a step stands above the 30 ms before it. Judged for each part
        // of the sound, since music can hide a shot in one but hardly in all;
        // the best two count. The floor keeps faint rustling from counting.
        let floor = 10f32.powf((loudest - RANGE_DB) / 10.0);
        let rise = |i: usize| {
            if i == 0 {
                return db(power[0]) + 100.0;
            }
            let before = &parts[i.saturating_sub(6)..i];
            let mut each = [0, 1, 2].map(|n| {
                let ground = before.iter().map(|p| p[n]).sum::<f32>() / before.len() as f32;
                db(parts[i][n] + floor) - db(ground + floor)
            });
            each.sort_by(f32::total_cmp);
            (each[1] + each[2]) / 2.0
        };

        let mut found: Vec<Rise> = Vec::new();
        for i in 0..power.len() {
            if rise(i) < LEAST_RISE_DB || loudest - db(power[i]) > RANGE_DB {
                continue;
            }
            // The peak can come a little after the start.
            let after = i..(i + 4).min(power.len());
            let sudden = after.clone().map(rise).fold(0.0, f32::max).min(24.0);
            let peak = db(after.map(|j| power[j]).fold(0.0, f32::max));
            if let Some(last) = found.last().filter(|last| i - last.at < LEAST_GAP) {
                // A tick just before a much louder sound must not hide it.
                if peak < last.peak + 10.0 {
                    continue;
                }
                found.pop();
            }
            found.push(Rise { at: i, sudden, peak, kind: self.kind(i * step, step, &power[i..], sudden) });
        }
        let found = without_echoes(found);

        let seconds = |i: usize| (i * step) as f32 / self.rate as f32;
        let mut out = Vec::with_capacity(found.len());
        for (n, rise) in found.iter().enumerate() {
            let i = rise.at;
            let next = found.get(n + 1).map_or(power.len(), |f| f.at);
            let last = next.min(i + LONGEST);
            let peak = db(power[i..last.min(i + 8)].iter().copied().fold(0.0, f32::max));
            // Music or a hum can hide the tail, so back to the level before it also counts.
            let quiet = (peak - ENDED_DB).max(db(mean(i.saturating_sub(6), i)) + 3.0);
            let end = (i + SHORTEST..last).find(|&j| db(mean(j, j + 4)) < quiet).unwrap_or(last);
            out.push(Moment {
                start: seconds(i),
                end: seconds(end).min(self.samples.len() as f32 / self.rate as f32),
                strength: rise.sudden + rise.peak - loudest,
                kind: rise.kind,
            });
        }
        out
    }

    /// What starts at sample `from`, going by what it adds to the sound just
    /// before. `power` is the level from there on, in steps.
    fn kind(&self, from: usize, step: usize, power: &[f32], sudden: f32) -> MomentKind {
        let before = &self.samples[from.saturating_sub(step * 9)..from.saturating_sub(step)];
        let sound = &self.samples[from..(from + step * 20).min(self.samples.len())];
        let added = Spectrum::above(sound, before, self.rate);
        let level = |range: std::ops::Range<usize>| {
            let end = range.end.min(power.len());
            db(power[range.start.min(end)..end].iter().sum::<f32>() / range.len() as f32)
        };
        let peak = db(power.iter().take(4).copied().fold(0.0, f32::max));
        // A click is over at once; a shot or a bell is not.
        let lasts = level(3..7) > peak - 22.0;
        if added.new_share() < 0.3 || !lasts {
            return MomentKind::Other;
        }
        if added.tonal() > 0.5 && added.pitch() > 900.0 {
            return MomentKind::Ding;
        }
        // A shot has some of everything. A thump has no high part, a voice has
        // gaps, and a hiss has no middle.
        let edges = [250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];
        let parts = edges.windows(2).filter(|e| e[1] < self.rate as f32 * 0.45).map(|e| db(added.share(e[0]..e[1])));
        let (least, most) = parts.fold((0f32, -100f32), |(least, most), p| (least.min(p), most.max(p)));
        // The next shot can come before this one is gone, so any dip will do.
        let fades = (4..32).any(|i| level(i..i + 4) < peak - 6.0);
        if added.tonal() < 0.3 && most - least < 20.0 && sudden > 9.0 && fades {
            return MomentKind::Shot;
        }
        MomentKind::Other
    }
}

/// Drops the second bump of a sound: an echo, or the next layer of the same shot.
fn without_echoes(found: Vec<Rise>) -> Vec<Rise> {
    let mut out: Vec<Rise> = Vec::with_capacity(found.len());
    for (n, rise) in found.iter().enumerate() {
        let Some(last) = out.last() else {
            out.push(*rise);
            continue;
        };
        let gap = rise.at - last.at;
        let quieter = gap < ECHO_GAP && rise.peak < last.peak - 6.0;
        let more = out.len() > 1 && last.at - out[out.len() - 2].at < PAIR_GAP
            || found.get(n + 1).is_some_and(|next| next.at - rise.at < PAIR_GAP);
        let pair = gap < PAIR_GAP && rise.peak < last.peak + 6.0 && !more;
        // A marker often sounds right after the shot, and that is no echo.
        let marker = rise.kind == MomentKind::Ding && last.kind != MomentKind::Ding;
        if marker || !(quieter || pair) {
            out.push(*rise);
        }
    }
    out
}

fn db(power: f32) -> f32 {
    10.0 * power.max(1e-10).log10()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_sounds::*;

    fn recording(hum: f32, shots: &[(f32, f32)]) -> Clip {
        let rate = 48000;
        let mut seed = 1;
        let mut samples: Vec<f32> = (0..rate * 4).map(|i| (i as f32 * 0.05).sin() * hum).collect();
        for &(at, level) in shots {
            let from = (at * rate as f32) as usize;
            for (i, s) in samples[from..].iter_mut().take(24000).enumerate() {
                *s += noise(&mut seed) * level * (-(i as f32) / 1500.0).exp();
            }
        }
        Clip { rate: rate as u32, samples }
    }

    #[test]
    fn finds_shots_over_a_hum() {
        // Two single shots, then three in quick succession.
        let shots = [(0.5, 0.8), (1.5, 0.6), (2.5, 0.8), (2.6, 0.8), (2.7, 0.8)];
        let found: Vec<_> = recording(0.03, &shots).moments().into_iter().filter(|m| m.strength > 8.0).collect();
        assert_eq!(found.len(), shots.len(), "{found:?}");
        for (m, (at, _)) in found.iter().zip(shots) {
            assert!((m.start - at).abs() <= 0.006, "{m:?} should start at {at}");
            assert!(m.end > m.start + 0.04 && m.end < m.start + 0.5, "{m:?}");
        }
        assert!(found[2].end <= found[3].start);
    }

    #[test]
    fn steady_or_silent_sound_has_none() {
        let hum = recording(0.3, &[]).moments();
        assert!(hum.iter().all(|m| m.start < 0.02), "{hum:?}");
        assert!(Clip { rate: 48000, samples: vec![0.0; 48000] }.moments().is_empty());
        assert!(Clip { rate: 48000, samples: Vec::new() }.moments().is_empty());
    }

    /// Voices of a tune that change four times a second, over soft noise.
    fn music(seconds: f32, level: f32) -> Clip {
        let mut seed = 3;
        let mut c = make(48000, seconds, |t| {
            let beat = (t * 4.0) as usize;
            let into = t * 4.0 - beat as f32;
            let note = [220.0, 330.0, 277.0, 415.0][beat % 4];
            let voices: f32 = (1..5).map(|n| (t * note * n as f32 * std::f32::consts::TAU).sin() / n as f32).sum();
            voices * (into * 12.0).min(1.0) * (1.0 - into * 0.7) * 0.5 + noise(&mut seed) * 0.05
        });
        c.samples.iter_mut().for_each(|s| *s *= level);
        c
    }

    /// What is found, as kind and start, leaving out the weak ones.
    fn strong(c: &Clip) -> Vec<(MomentKind, f32)> {
        c.moments().iter().filter(|m| m.strength > 8.0).map(|m| (m.kind, m.start)).collect()
    }

    fn assert_found(c: &Clip, want: &[(MomentKind, f32)]) {
        let found = strong(c);
        let fits = |(f, w): (&(MomentKind, f32), &(MomentKind, f32))| f.0 == w.0 && (f.1 - w.1).abs() <= 0.006;
        assert!(found.len() == want.len() && found.iter().zip(want).all(fits), "{found:?} should be {want:?}");
    }

    #[test]
    fn tells_shots_from_dings() {
        use MomentKind::*;
        let events = [(Shot, 0.5), (Ding, 1.2), (Shot, 2.0), (Shot, 2.1), (Shot, 2.2), (Ding, 2.6), (Shot, 3.5)];
        for bed in [0.0, 0.05, 0.15] {
            let mut c = music(4.5, bed);
            for (kind, at) in events {
                put(&mut c, at, &if kind == Shot { shot(48000, 0.5, 0.9) } else { ding(48000, 0.3, 0.8) });
            }
            assert_found(&c, &events);
        }
    }

    #[test]
    fn thumps_and_clicks_are_neither() {
        let mut c = Clip { rate: 48000, samples: vec![0.0; 96_000] };
        put(&mut c, 0.5, &make(48000, 0.3, |t| (t * 500.0).sin() * (-t / 0.05).exp() * 0.8));
        put(&mut c, 1.3, &make(48000, 0.01, |t| (t * 30_000.0).sin() * (-t / 0.001).exp() * 0.8));
        assert!(
            !c.moments().is_empty() && c.moments().iter().all(|m| m.kind == MomentKind::Other),
            "{:?}",
            c.moments()
        );
    }

    #[test]
    fn an_echo_or_a_second_layer_is_the_same_shot() {
        let mut c = hiss(48000, 3.0, 0.001);
        for (at, loud) in [(0.5, 0.9), (0.62, 0.25), (1.5, 0.8), (1.57, 0.7)] {
            put(&mut c, at, &shot(48000, 0.5, loud));
        }
        assert_found(&c, &[(MomentKind::Shot, 0.5), (MomentKind::Shot, 1.5)]);
    }
}
