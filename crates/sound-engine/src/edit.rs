//! The settings from Trim & tune, and what they do.

use crate::filter::{self, Filter};
use crate::{clean, dsp, resample, room, shape, Clip, CEILING};
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};

const EQ_LIMIT_DB: f32 = 24.0;
/// A sound that is cut starts and ends in the middle of a wave, which clicks.
/// So it gets at least these fades, in seconds, where it was cut.
const CUT_IN: f32 = 0.001;
const CUT_OUT: f32 = 0.005;
/// The most that matching the loudness turns a sound up. More than this only
/// brings up the noise under it.
const MOST_BOOST_DB: f32 = 36.0;
/// Sounds below this are silence with a little noise in it.
const SILENCE_DB: f32 = -70.0;

/// Settings from Trim & tune. The source sound is never changed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Edit {
    /// Seconds into the source.
    pub start: f32,
    pub end: Option<f32>,
    /// Semitones. Higher is also shorter, like speeding up a tape.
    pub pitch: f32,
    pub bass_db: f32,
    pub mid_db: f32,
    pub treble_db: f32,
    /// Removes everything below this many Hz. 0 is off.
    pub low_cut: f32,
    /// Removes everything above this many Hz. 0 is off.
    pub high_cut: f32,
    /// -1 softens the attack, 1 sharpens it.
    pub punch: f32,
    /// Saturation, 0 to 1.
    pub drive: f32,
    /// How much room sound is added, 0 to 1.
    pub room: f32,
    /// How much steady background noise is removed, 0 to 1. For sounds cut
    /// out of videos.
    pub clean: f32,
    pub reverse: bool,
    pub fade_in: f32,
    pub fade_out: f32,
    pub volume_db: f32,
    /// Brings the sound to this loudness before `volume_db`, see
    /// [`Clip::loudness_db`]. It is never turned up by more than 36 dB for this,
    /// and silence stays silence.
    pub loudness_db: Option<f32>,
}

impl Edit {
    /// The samples of `clip` that are left after the trim.
    fn part(&self, clip: &Clip) -> std::ops::Range<usize> {
        let at = |seconds: f32| ((seconds.max(0.0) * clip.rate as f32).round() as usize).min(clip.samples.len());
        at(self.start)..self.end.map_or(clip.samples.len(), at)
    }

    /// How long `clip` will be, in seconds, before a room is added. For finding
    /// out that it would be far too long without making it.
    pub fn seconds(&self, clip: &Clip) -> f32 {
        self.part(clip).len() as f32 / clip.rate.max(1) as f32 / 2f32.powf(self.pitch / 12.0)
    }

    pub fn apply(&self, clip: &Clip) -> Result<Clip> {
        self.check()?;
        let (rate, hz) = (clip.rate, clip.rate as f32);
        let part = self.part(clip);
        ensure!(!part.is_empty(), "the trim leaves nothing to play");
        if *self == Edit::default() {
            return Ok(clip.clone());
        }

        let (mut cut_in, mut cut_out) = (part.start > 0, part.end < clip.samples.len());
        let mut s = if self.clean > 0.0 {
            clean::clean(&clip.samples, rate, part, self.clean)
        } else {
            clip.samples[part].to_vec()
        };
        if self.reverse {
            s.reverse();
            (cut_in, cut_out) = (cut_out, cut_in);
        }
        // Before any effect, because a room would repeat the click. A longer
        // fade of the player's own does the same work further down.
        let least = |cut: bool, own: f32, least: f32| if cut && own < least { (least * hz) as usize } else { 0 };
        let (fade_in, fade_out) = (least(cut_in, self.fade_in, CUT_IN), least(cut_out, self.fade_out, CUT_OUT));
        let len = s.len();
        dsp::fade(&mut s, fade_in.min(len / 4), fade_out.min(len / 2));
        if self.pitch != 0.0 {
            // Playing at a different speed is the same as resampling and
            // keeping the original rate.
            let speed = 2f64.powf(self.pitch as f64 / 12.0);
            s = resample::resample(&s, 1.0 / speed);
        }
        if self.low_cut > 0.0 {
            filter::low_cut(&mut s, hz, self.low_cut);
        }
        if self.high_cut > 0.0 {
            filter::high_cut(&mut s, hz, self.high_cut);
        }
        if self.bass_db != 0.0 {
            Filter::low_shelf(hz, 150.0, self.bass_db).run(&mut s);
        }
        if self.mid_db != 0.0 {
            Filter::bell(hz, 900.0, 0.6, self.mid_db).run(&mut s);
        }
        if self.treble_db != 0.0 {
            Filter::high_shelf(hz, 5000.0, self.treble_db).run(&mut s);
        }
        shape::punch(&mut s, hz, self.punch);
        shape::drive(&mut s, rate, self.drive);
        room::room(&mut s, rate, self.room);
        dsp::fade(&mut s, (self.fade_in * hz) as usize, (self.fade_out * hz) as usize);

        let level = self.loudness_db.map_or(0.0, |want| match dsp::loudness_db(&s, rate) {
            now if now >= SILENCE_DB => (want - now).min(MOST_BOOST_DB),
            _ => 0.0,
        });
        let gain = 10f32.powf((self.volume_db + level) / 20.0);
        s.iter_mut().for_each(|s| *s *= gain);
        dsp::limit(&mut s, rate, CEILING);
        Ok(Clip { rate, samples: s })
    }

    fn check(&self) -> Result<()> {
        ensure!(self.start.is_finite() && self.end.is_none_or(f32::is_finite), "the trim is not a number");
        let limits = [
            ("pitch", self.pitch, -24.0, 24.0, " semitones"),
            ("bass", self.bass_db, -EQ_LIMIT_DB, EQ_LIMIT_DB, " dB"),
            ("mid", self.mid_db, -EQ_LIMIT_DB, EQ_LIMIT_DB, " dB"),
            ("treble", self.treble_db, -EQ_LIMIT_DB, EQ_LIMIT_DB, " dB"),
            ("low cut", self.low_cut, 0.0, 24_000.0, " Hz"),
            ("high cut", self.high_cut, 0.0, 24_000.0, " Hz"),
            ("punch", self.punch, -1.0, 1.0, ""),
            ("drive", self.drive, 0.0, 1.0, ""),
            ("room", self.room, 0.0, 1.0, ""),
            ("clean", self.clean, 0.0, 1.0, ""),
            ("fade in", self.fade_in, 0.0, 600.0, " seconds"),
            ("fade out", self.fade_out, 0.0, 600.0, " seconds"),
            ("volume", self.volume_db, -120.0, 60.0, " dB"),
            ("loudness", self.loudness_db.unwrap_or(0.0), -120.0, 12.0, " dB"),
        ];
        for (name, value, low, high, unit) in limits {
            ensure!(value.is_finite(), "{name} is not a number");
            ensure!((low..=high).contains(&value), "{name} must be between {low} and {high}{unit}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fft::Fft;
    use crate::test_sounds::*;
    use crate::tests::pitch_of;

    #[test]
    fn no_edit_changes_nothing() {
        let c = tone(44100, 440.0, 0.5, 0.5);
        assert_eq!(Edit::default().apply(&c).unwrap().samples, c.samples);
    }

    #[test]
    fn trim_pitch_and_fade() {
        let c = tone(44100, 1000.0, 1.0, 0.5);
        let e = Edit { start: 0.25, end: Some(0.75), pitch: 12.0, fade_in: 0.01, fade_out: 0.01, ..Edit::default() };
        let out = e.apply(&c).unwrap();
        assert!((out.samples.len() as i32 - 11025).abs() <= 1);
        assert!((pitch_of(&out) - 2000.0).abs() < 20.0, "{}", pitch_of(&out));
        assert!(out.samples[0].abs() < 0.01 && out.samples.last().unwrap().abs() < 0.01);
        assert!(Edit { start: 2.0, ..Edit::default() }.apply(&c).is_err());
        assert!(Edit { volume_db: f32::NAN, ..Edit::default() }.apply(&c).is_err());
    }

    #[test]
    fn bass_and_treble_move_the_right_tones() {
        let level = |hz, e: &Edit| {
            let c = tone(44100, hz, 1.0, 0.05);
            e.apply(&c).unwrap().loudness_db() - c.loudness_db()
        };
        let bass = Edit { bass_db: 12.0, ..Edit::default() };
        assert!((level(40.0, &bass) - 12.0).abs() < 1.5);
        assert!(level(5000.0, &bass).abs() < 0.5);
        let treble = Edit { treble_db: -12.0, ..Edit::default() };
        assert!((level(15000.0, &treble) + 12.0).abs() < 1.5);
        assert!(level(200.0, &treble).abs() < 0.5);
    }

    #[test]
    fn loud_sounds_are_limited_and_loudness_is_matched() {
        let c = tone(44100, 300.0, 0.5, 0.5);
        let loud = Edit { volume_db: 30.0, ..Edit::default() }.apply(&c).unwrap();
        assert!(loud.samples.iter().all(|s| s.abs() <= CEILING + 1e-4));
        assert!(loud.loudness_db() > c.loudness_db() + 4.0);
        let m = Edit { loudness_db: Some(-20.0), ..Edit::default() }.apply(&c).unwrap();
        assert!((m.loudness_db() + 20.0).abs() < 0.1);
        let silent = Clip { rate: 44100, samples: vec![0.0; 100] };
        assert_eq!(
            Edit { loudness_db: Some(-20.0), ..Edit::default() }.apply(&silent).unwrap().samples,
            silent.samples
        );
    }

    /// How much an edit changes the level of a steady tone, in dB.
    fn change(hz: f32, edit: &Edit) -> f32 {
        let c = tone(44100, hz, 1.0, 0.05);
        let out = edit.apply(&c).unwrap();
        level(&out.samples[10_000..40_000]) - level(&c.samples[10_000..40_000])
    }

    #[test]
    fn mid_and_cuts_move_the_right_tones() {
        let mid = Edit { mid_db: 9.0, ..Edit::default() };
        assert!((change(900.0, &mid) - 9.0).abs() < 0.3);
        assert!(change(50.0, &mid) < 0.5 && change(14_000.0, &mid) < 0.5);
        let low = Edit { low_cut: 200.0, ..Edit::default() };
        assert!((change(200.0, &low) + 3.0).abs() < 0.3);
        assert!((change(100.0, &low) + 24.0).abs() < 1.0 && change(1000.0, &low).abs() < 0.1);
        let high = Edit { high_cut: 2000.0, ..Edit::default() };
        assert!((change(2000.0, &high) + 3.0).abs() < 0.3);
        assert!((change(4000.0, &high) + 24.0).abs() < 2.0 && change(400.0, &high).abs() < 0.1);
        // Nothing is above half the rate, so there is nothing to cut.
        let c = hiss(16_000, 0.2, 0.3);
        assert_eq!(Edit { high_cut: 9000.0, ..Edit::default() }.apply(&c).unwrap().samples, c.samples);
        assert!(Edit { low_cut: 24_000.0, ..Edit::default() }.apply(&c).unwrap().samples.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn impossible_settings_are_named() {
        let d = Edit::default;
        let c = tone(44100, 440.0, 0.1, 0.5);
        for (name, edit) in [
            ("pitch", Edit { pitch: 25.0, ..d() }),
            ("mid", Edit { mid_db: f32::INFINITY, ..d() }),
            ("low cut", Edit { low_cut: -1.0, ..d() }),
            ("high cut", Edit { high_cut: f32::NAN, ..d() }),
            ("punch", Edit { punch: 1.1, ..d() }),
            ("drive", Edit { drive: -0.1, ..d() }),
            ("room", Edit { room: 2.0, ..d() }),
            ("clean", Edit { clean: f32::NAN, ..d() }),
            ("fade out", Edit { fade_out: -1.0, ..d() }),
            ("volume", Edit { volume_db: 1000.0, ..d() }),
            ("loudness", Edit { loudness_db: Some(f32::NEG_INFINITY), ..d() }),
            ("trim", Edit { end: Some(f32::NAN), ..d() }),
        ] {
            let e = edit.apply(&c).unwrap_err().to_string();
            assert!(e.contains(name), "{name}: {e}");
        }
    }

    #[test]
    fn reverse_plays_the_trim_backwards() {
        let c = hiss(44100, 0.1, 0.5);
        let out = Edit { start: 0.05, reverse: true, ..Edit::default() }.apply(&c).unwrap();
        let mut back = c.samples[2205..].to_vec();
        back.reverse();
        // The place where it was cut is now at the end, so it fades there.
        let kept = back.len() - 220;
        assert_eq!(out.samples[..kept], back[..kept]);
        assert_eq!(*out.samples.last().unwrap(), 0.0);
    }

    #[test]
    fn a_cut_does_not_click() {
        // Loud all the way, so any cut is in the middle of a wave.
        let c = Clip { rate: 48_000, samples: vec![0.5; 48_000] };
        let cut = |edit: Edit| edit.apply(&c).unwrap().samples;
        let step = |s: &[f32]| s.windows(2).fold(0f32, |m, w| m.max((w[1] - w[0]).abs()));
        let both = cut(Edit { start: 0.25, end: Some(0.75), ..Edit::default() });
        assert_eq!((both.len(), both[0], *both.last().unwrap()), (24_000, 0.0, 0.0));
        assert!(step(&both) < 0.012, "{}", step(&both));
        // About 1 ms at the start and 5 at the end. The rest stays as it is.
        assert!(both[48..24_000 - 240].iter().all(|s| *s == 0.5) && both[47] < 0.5 && both[24_000 - 240] < 0.5);
        // The sound's own start and end are not touched.
        assert_eq!(cut(Edit { end: Some(0.5), ..Edit::default() })[0], 0.5);
        assert_eq!(*cut(Edit { start: 0.5, ..Edit::default() }).last().unwrap(), 0.5);
        assert_eq!(cut(Edit { end: Some(1.0), ..Edit::default() }), c.samples);
        assert_eq!(cut(Edit { end: Some(9.0), ..Edit::default() }), c.samples);
        // Longer fades of the player's own are enough.
        let own = Edit { start: 0.25, end: Some(0.75), fade_in: 0.01, fade_out: 0.02, ..Edit::default() };
        let mut want = c.samples[12_000..36_000].to_vec();
        dsp::fade(&mut want, 480, 960);
        assert_eq!(cut(own), want);
        // A very short piece keeps its middle, and one sample is not lost.
        let short = cut(Edit { start: 0.5, end: Some(0.5005), ..Edit::default() });
        assert!(short.len() == 24 && short[6..12].iter().all(|s| *s == 0.5), "{short:?}");
        assert_eq!(cut(Edit { start: 0.5, end: Some(0.500_02), ..Edit::default() }), [0.5]);
    }

    #[test]
    fn matching_the_loudness_does_not_blow_up_noise() {
        let boost = |level: f32| {
            let c = tone(48_000, 300.0, 0.5, level);
            Edit { loudness_db: Some(-8.0), ..Edit::default() }.apply(&c).unwrap().loudness_db() - c.loudness_db()
        };
        // A sine with a peak of 1 has a level of -3 dB.
        assert!((boost(0.03) - 25.5).abs() < 0.1, "{}", boost(0.03));
        assert!((boost(0.001) - 36.0).abs() < 0.1, "{}", boost(0.001));
        assert_eq!(boost(0.0001), 0.0);
    }

    #[test]
    fn a_length_can_be_told_before_the_work() {
        let c = hiss(48_000, 2.0, 0.5);
        for edit in [
            Edit::default(),
            Edit { start: 0.5, end: Some(1.5), pitch: 12.0, ..Edit::default() },
            Edit { pitch: -24.0, ..Edit::default() },
            Edit { start: 5.0, ..Edit::default() },
        ] {
            let real = edit.apply(&c).map_or(0.0, |c| c.samples.len() as f32 / 48_000.0);
            assert!((edit.seconds(&c) - real).abs() < 0.001, "{edit:?}: {} {real}", edit.seconds(&c));
        }
    }

    #[test]
    fn punch_moves_the_attack_against_the_rest() {
        for loud in [0.3, 1.0] {
            let c = shot(48000, 0.5, loud);
            let gap = |c: &Clip| level(&c.samples[..240]) - level(&c.samples[4800..9600]);
            let apply = |punch| Edit { punch, ..Edit::default() }.apply(&c).unwrap();
            assert!(gap(&apply(1.0)) > gap(&c) + 6.0, "{}", gap(&apply(1.0)) - gap(&c));
            assert!(gap(&apply(-1.0)) < gap(&c) - 6.0, "{}", gap(&apply(-1.0)) - gap(&c));
            assert!(apply(1.0).samples.iter().all(|s| s.abs() <= CEILING));
        }
        // The gain moves smoothly: a slow wave gets no steps.
        let c = tone(48000, 40.0, 0.5, 0.2);
        let steepest = |c: &Clip| c.samples.windows(2).fold(0f32, |m, w| m.max((w[1] - w[0]).abs()));
        let out = Edit { punch: 1.0, ..Edit::default() }.apply(&c).unwrap();
        assert!(steepest(&out) < steepest(&c) * 5.0);
    }

    #[test]
    fn drive_is_denser_but_not_louder() {
        let c = shot(48000, 0.5, 0.9);
        let out = Edit { drive: 0.8, ..Edit::default() }.apply(&c).unwrap();
        assert!((out.loudness_db() - c.loudness_db()).abs() < 0.2);
        assert!(dsp::peak(&out.samples) < dsp::peak(&c.samples) * 0.8);
        let fuller = level(&out.samples[4800..]) - level(&c.samples[4800..]);
        assert!(fuller > 3.0, "{fuller}");
    }

    #[test]
    fn drive_makes_no_false_tones() {
        // 5 kHz fits the blocks exactly, so a true overtone is one entry.
        let n = 48 * 256;
        let c = tone(48000, 5000.0, 1.0, 0.5);
        let out = Edit { drive: 1.0, ..Edit::default() }.apply(&c).unwrap();
        let size = 8192;
        let window = |i: usize| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / size as f32).cos();
        let mut re: Vec<f32> = out.samples[n..n + size].iter().enumerate().map(|(i, s)| s * window(i)).collect();
        let mut im = vec![0.0; size];
        Fft::new(size).run(&mut re, &mut im);
        let hz = |i: usize| i as f32 * 48000.0 / size as f32;
        let sum = |keep: &dyn Fn(f32) -> bool| -> f32 {
            (0..size / 2).filter(|i| keep(hz(*i))).map(|i| re[i] * re[i] + im[i] * im[i]).sum()
        };
        let overtone = |hz: f32| (hz - (hz / 5000.0).round() * 5000.0).abs() < 60.0;
        let (all, wrong) = (sum(&|_| true), sum(&|hz| hz < 20_000.0 && !overtone(hz)));
        assert!(10.0 * (wrong / all).log10() < -60.0, "{}", 10.0 * (wrong / all).log10());
    }

    #[test]
    fn room_adds_a_fading_tail() {
        let c = shot(48000, 0.2, 0.5);
        let apply = |room| Edit { room, ..Edit::default() }.apply(&c).unwrap();
        let (small, large) = (apply(0.2), apply(1.0));
        assert!(small.samples.len() > c.samples.len() + 4800);
        assert!(large.samples.len() > small.samples.len() + 9600 && large.samples.len() < 48000 * 2);
        assert_eq!(large.samples, apply(1.0).samples);
        let parts: Vec<f32> = large.samples[9600..].as_chunks::<4800>().0.iter().map(|part| level(part)).collect();
        assert!(parts.windows(2).all(|w| w[1] < w[0]), "{parts:?}");
        assert!(large.samples.last().unwrap().abs() < 1e-3);
        // The first milliseconds are the shot itself.
        assert!((level(&large.samples[..96]) - level(&c.samples[..96])).abs() < 0.5);
    }

    #[test]
    fn clean_removes_noise_and_keeps_the_attack() {
        let mut c = hiss(48000, 3.0, 0.02);
        put(&mut c, 0.0, &tone(48000, 100.0, 3.0, 0.02));
        let shot = shot(48000, 0.4, 0.8);
        put(&mut c, 2.0, &shot);
        let edit = Edit { start: 1.95, end: Some(2.9), clean: 1.0, ..Edit::default() };
        let out = edit.apply(&c).unwrap();
        assert_eq!(out.samples.len(), (0.95 * 48000f32).round() as usize);
        let raw = &c.samples[93_600..];
        assert!(level(&out.samples[30_000..]) < level(&raw[30_000..45_600]) - 25.0);
        assert!((level(&out.samples[2400..2880]) - level(&shot.samples[..480])).abs() < 0.5);
        // Without noise there is nothing to remove.
        let mut quiet = Clip { rate: 48000, samples: vec![0.0; 144_000] };
        put(&mut quiet, 2.0, &shot);
        let out = edit.apply(&quiet).unwrap();
        assert!(out.samples.iter().zip(&quiet.samples[93_600..]).all(|(a, b)| (a - b).abs() < 1e-4));
    }

    #[test]
    fn everything_at_once_works_for_any_length_and_rate() {
        let edit = Edit {
            clean: 0.5,
            reverse: true,
            pitch: -5.0,
            low_cut: 60.0,
            high_cut: 15_000.0,
            bass_db: 6.0,
            mid_db: -3.0,
            treble_db: 6.0,
            punch: 0.6,
            drive: 0.6,
            room: 0.6,
            fade_in: 0.002,
            fade_out: 0.05,
            loudness_db: Some(-8.0),
            volume_db: 3.0,
            ..Edit::default()
        };
        for rate in [4000, 11_025, 44_100, 192_000] {
            for length in [1, 2, 50, 3000, 20_000] {
                let mut c = shot(rate, 1.0, 0.7);
                c.samples.resize(length, 0.1);
                let out = edit.apply(&c).unwrap();
                assert!(!out.samples.is_empty() && out.samples.iter().all(|s| s.abs() <= CEILING), "{rate} {length}");
            }
        }
    }

    /// Prints how long each effect takes. Run it with
    /// `cargo test -p sound-engine how_fast -- --ignored --nocapture`.
    /// On a Ryzen 5600X all effects together take about 20 ms.
    #[test]
    #[ignore = "only prints timings"]
    fn how_fast() {
        let mut c = hiss(48000, 6.0, 0.01);
        put(&mut c, 3.0, &shot(48000, 1.5, 0.8));
        let d = Edit { start: 3.0, end: Some(4.5), ..Edit::default() };
        let all = Edit {
            clean: 0.7,
            pitch: -1.0,
            low_cut: 60.0,
            high_cut: 15_000.0,
            bass_db: 3.0,
            mid_db: 3.0,
            treble_db: 3.0,
            punch: 0.7,
            drive: 0.7,
            room: 0.7,
            loudness_db: Some(-8.0),
            volume_db: 3.0,
            ..d.clone()
        };
        for (name, edit) in [
            ("clean", Edit { clean: 0.7, ..d.clone() }),
            ("pitch", Edit { pitch: -1.0, ..d.clone() }),
            ("punch", Edit { punch: 0.7, ..d.clone() }),
            ("drive", Edit { drive: 0.7, ..d.clone() }),
            ("room", Edit { room: 0.7, ..d }),
            ("all", all),
        ] {
            let best = (0..10).map(|_| {
                let t = std::time::Instant::now();
                edit.apply(&c).unwrap();
                t.elapsed()
            });
            println!("{name:<6} {:.1?}", best.min().unwrap());
        }
    }
}
