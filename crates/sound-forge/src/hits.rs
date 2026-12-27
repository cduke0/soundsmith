//! Hits: headshots, blows to a body, and bodies falling.

use crate::dsp::*;
use crate::parts::*;

/// Where each note of a bell sits, in octaves from the main one.
const BELL: [f32; 11] = [-1.0, 0.0, 0.26, 0.58, 1.0, 1.32, 1.42, 1.58, 2.0, 2.42, 2.74];
/// The same for a small free disc, such as a coin.
const COIN: [f32; 11] = [0.0, 0.79, 1.22, 1.62, 1.97, 2.04, 2.32, 2.66, 2.75, 3.0, 3.2];

pub fn headshot(v: &[f32], dice: Dice) -> Vec<f32> {
    let &[ding, pitch, metal, crunch, wet, punch, snap, room, grit, length] = v else { unreachable!() };
    let (mut own, mut take) = (dice.own(50), dice.take(50));
    let mut dry = silence(0.12 + 1.1 * length);

    let main = own.near(640.0 * exp2(2.25 * pitch), 0.06);
    let long = 0.018 * exp2(3.2 * length);
    let mut modes = Vec::new();
    for (bell, coin) in BELL.into_iter().zip(COIN) {
        // From a bell to a coin to a plain clang, where the notes land anywhere.
        let clang = own.between(-0.6, 3.1);
        let at = if metal < 0.5 { lerp(bell, coin, metal * 2.0) } else { lerp(coin, clang, metal * 2.0 - 1.0) };
        // Nothing cast or stamped is ever quite in tune with itself.
        let hz = main * exp2(at + 0.03 * own.noise());
        let decay = long * exp2(-0.75 * at.max(0.0)) * own.between(0.45, 1.4);
        // The lowest note would drone on under everything if it were as loud as the rest.
        let gain = own.between(0.35, 1.0) * exp2(-0.1 * at.max(0.0)) * if at < -0.3 { 0.3 } else { 1.0 };
        modes.push(Mode { hz, decay, gain });
        // Metal is never perfectly round, so every note is really two that slowly drift in and out of step.
        modes.push(Mode { hz: hz + own.between(3.0, 14.0), decay: decay * own.between(0.6, 1.1), gain: gain * 0.4 });
    }
    // Rough metal has many more notes than anyone could name.
    for _ in 0..20 {
        let at = own.between(0.2, 3.4);
        let gain = 0.6 * metal * own.between(0.2, 1.0);
        modes.push(Mode { hz: main * exp2(at), decay: long * exp2(-0.8 * at) * own.between(0.4, 1.3), gain });
    }
    let mut bell = silence(0.1 + 1.1 * length);
    // Scratching over the surface for a few milliseconds, not one perfect tap.
    let mut strike = tick(&mut take, 0.0001, 18_000.0);
    strike.resize(samples(0.009), 0.0);
    let scratch = fall(0.0018);
    let mut left = 0.3;
    for s in &mut strike {
        *s += left * take.noise() * take.unit();
        left *= scratch;
    }
    ring(&mut bell, 0.0, &strike, &modes);
    // A second, lighter touch is what tells the ear that two things met.
    let again: Vec<f32> = tick(&mut take, 0.0003, 9000.0).into_iter().map(|s| s * 0.35).collect();
    ring(&mut bell, take.between(0.0025, 0.006), &again, &modes);
    place(&mut dry, 0.0006, &bell, 1.8 * ding);
    // The strike itself, which has no note, and a shimmer that swells just behind it.
    let blow = Burst { q: 0.6, attack: 0.00003, linger: 0.08, rough: 1.0, ..Burst::default() };
    for (hz, decay, gain) in [(1700.0, 0.0035, 0.7), (4200.0, 0.0024, 1.1), (9000.0, 0.0013, 1.1)] {
        Burst { hz: own.near(hz, 0.3), decay, gain: gain * ding, ..blow }.add(&mut dry, 0.0005, &mut take);
    }
    let shimmer = Burst {
        hz: own.near(main * 3.2, 0.3),
        q: 0.8,
        attack: 0.01,
        decay: long * 0.45,
        linger: 0.1,
        rough: 1.4,
        gain: 0.07 * ding * (0.35 + metal),
        ..Burst::default()
    };
    shimmer.add(&mut dry, 0.002, &mut take);

    let shell = Crunch {
        snaps: 22,
        seconds: 0.035 + 0.11 * length,
        hz: own.near(1500.0, 0.3),
        ring: 0.0016,
        gain: 3.6 * crunch,
        rush: 1.6,
    };
    shell.add(&mut dry, 0.0006, &mut own, &mut take);
    squelch(&mut dry, 0.004, wet, 0.05 + 0.08 * length, &mut take);
    let push = Thump {
        from: 290.0,
        to: 80.0,
        sweep: 0.009,
        attack: 0.0008,
        decay: 0.01 + 0.016 * length,
        gain: 1.3 * punch * punch,
    };
    push.add(&mut dry, 0.0006, &mut take);
    let knock = Burst {
        hz: own.near(430.0, 0.3),
        q: 1.2,
        drop: 0.6,
        drop_time: 0.008,
        decay: 0.011,
        gain: 0.6 * punch,
        ..Burst::default()
    };
    knock.add(&mut dry, 0.0006, &mut take);
    // Never quite nothing, so turning every slider down still leaves a tick.
    for (hz, decay, gain) in [(2400.0, 0.004, 0.7), (5200.0, 0.0022, 1.0), (10_500.0, 0.0014, 0.8)] {
        let hit = Burst {
            hz: own.near(hz, 0.2),
            q: 0.7,
            attack: 0.00004,
            decay,
            linger: 0.05,
            rough: 1.0,
            gain: gain * (0.03 + 1.7 * snap),
            ..Burst::default()
        };
        hit.add(&mut dry, 0.0005, &mut take);
    }

    dry.resize(dry.len() + samples(0.35 * room), 0.0);
    space(&mut dry, 0.12 + 0.88 * room, &mut dice.own(51));
    finish(dry, 45.0, lerp(0.3, 1.7, grit), &[], -1.5)
}

/// Something wet being pushed aside: a sucking band of noise with a few bubbles in it.
fn squelch(out: &mut [f32], at: f32, gain: f32, seconds: f32, take: &mut Rng) {
    if gain <= 0.0 {
        return;
    }
    let mut layer = silence(seconds * 3.0 + 0.05);
    for i in 0..9 {
        let when = seconds * (i as f32 + take.unit()) / 9.0;
        let force = exp2(-1.6 * take.unit() - 1.3 * when / seconds);
        let slurp = Burst {
            hz: take.near(1100.0, 0.9),
            q: 3.2,
            drop: take.between(-0.9, 0.7),
            drop_time: 0.008,
            attack: 0.0015,
            decay: take.between(0.004, 0.013),
            rough: 1.2,
            gain: force,
            ..Burst::default()
        };
        slurp.add(&mut layer, when, take);
        // A bubble's note rises as it closes.
        let low = take.between(380.0, 900.0);
        let bubble = Thump {
            from: low,
            to: low * 1.9,
            sweep: 0.006,
            attack: 0.0012,
            decay: take.between(0.003, 0.007),
            gain: 0.5 * force,
        };
        bubble.add(&mut layer, when + 0.002, take);
    }
    place(out, at, &layer, 1.9 * gain);
}

/// What one blow is made of.
#[derive(Clone, Copy)]
struct Blow {
    size: f32,
    thud: f32,
    slap: f32,
    cloth: f32,
    bright: f32,
    stretch: f32,
}

impl Blow {
    fn add(&self, out: &mut [f32], at: f32, force: f32, own: &mut Rng, take: &mut Rng) {
        let (up, long) = (exp2(0.7 - 1.3 * self.size), self.stretch * lerp(0.75, 1.3, self.size));
        let note = own.near(82.0 * up, 0.12) * take.between(0.95, 1.06);
        let thud = Thump {
            from: note * 2.7,
            to: note,
            sweep: 0.012,
            attack: 0.0016,
            decay: 0.024 * long,
            gain: 1.2 * self.thud * self.thud * force,
        };
        thud.add(out, at, take);
        // Flesh and muscle: soft noise with no edge, darker the harder it is hit.
        for (hz, decay, gain) in [(170.0, 0.024, 0.7), (420.0, 0.015, 0.7), (900.0, 0.009, 0.65)] {
            let meat = Burst {
                hz: own.near(hz * up, 0.25),
                q: 1.1,
                drop: 0.6,
                drop_time: 0.01,
                attack: 0.0012,
                decay: decay * long,
                linger: 0.07,
                rough: 0.9,
                gain: gain * self.thud * force * exp2((self.bright - 0.5) * hz / 600.0),
            };
            meat.add(out, at, take);
        }
        for (hz, decay, gain) in [(1500.0, 0.009, 1.1), (3600.0, 0.0065, 1.3), (8200.0, 0.0035, 0.8)] {
            let slap = Burst {
                hz: own.near(hz * exp2(0.35 - 0.7 * self.size), 0.25),
                q: 0.8,
                attack: 0.0003,
                decay: decay * long,
                linger: 0.06,
                rough: 1.2,
                gain: gain * self.slap * force * exp2((self.bright - 0.5) * hz / 2800.0),
                ..Burst::default()
            };
            slap.add(out, at, take);
        }
        for (hz, late, gain) in [(2300.0, 0.0, 0.5), (5600.0, 0.006, 0.6)] {
            let rustle = Burst {
                hz: take.near(hz * lerp(0.75, 1.3, self.bright), 0.25),
                q: 0.8,
                attack: 0.006,
                decay: 0.024 * long,
                linger: 0.12,
                rough: 2.0,
                gain: gain * self.cloth * force,
                ..Burst::default()
            };
            rustle.add(out, at + late, take);
        }
    }
}

pub fn impact(v: &[f32], dice: Dice) -> Vec<f32> {
    let &[size, thud, slap, bone, wet, cloth, bounce, bright, grit, length] = v else { unreachable!() };
    let (mut own, mut take) = (dice.own(60), dice.take(60));
    let stretch = exp2(-0.9 + 1.9 * length);
    let mut out = silence(0.45 + 0.35 * stretch);
    let blow = Blow { size, thud: thud.max(0.03), slap, cloth, bright, stretch };
    blow.add(&mut out, 0.001, 1.0, &mut own, &mut take);
    let snaps = Crunch {
        snaps: 9,
        seconds: 0.05 * stretch,
        hz: own.near(1250.0, 0.35),
        ring: 0.0022,
        gain: 3.0 * bone,
        rush: 1.8,
    };
    snaps.add(&mut out, 0.001, &mut own, &mut take);
    squelch(&mut out, 0.003, 1.1 * wet, 0.07 * stretch, &mut take);
    if bounce > 0.0 {
        let again = Blow { size: size * 0.7, ..blow };
        let gap = own.between(0.075, 0.13) * lerp(0.8, 1.4, length);
        again.add(&mut out, gap * take.between(0.9, 1.1), 0.75 * bounce, &mut own, &mut take);
        again.add(&mut out, gap * take.between(1.5, 1.8), 0.3 * bounce, &mut own, &mut take);
    }
    space(&mut out, 0.12, &mut own);
    finish(out, 34.0, lerp(0.35, 1.8, grit), &[], -2.0)
}

/// A whole body going down: the heavy part first, then arms, legs and gear in their own time.
pub fn ragdoll(v: &[f32], dice: Dice) -> Vec<f32> {
    let &[weight, limbs, floor, cloth, gear, bone, spread, bright, grit, length] = v else { unreachable!() };
    let (mut own, mut take) = (dice.own(70), dice.take(70));
    let stretch = exp2(-0.8 + 1.7 * length);
    let span = 0.05 + 0.4 * spread;
    let mut out = silence(span + 0.35 + 0.25 * stretch);
    let torso = Blow { size: weight, thud: 0.95, slap: floor, cloth, bright, stretch };
    torso.add(&mut out, 0.001, 1.0, &mut own, &mut take);

    for i in 0..5 {
        let when = span * (0.2 + 0.8 * (i as f32 + 0.9 * take.unit()) / 5.0);
        let force = limbs * exp2(-1.9 * take.unit() - 1.2 * when / span);
        let limb = Blow {
            size: weight * take.between(0.2, 0.7),
            thud: 0.7,
            slap: floor * take.between(0.6, 1.3),
            stretch: stretch * 0.6,
            ..torso
        };
        limb.add(&mut out, when, 0.9 * force, &mut own, &mut take);
    }
    for i in 0..5 {
        let when = if i == 0 { 0.004 } else { span * take.unit() + 0.01 };
        let rattle = Clack {
            hz: own.near(2600.0, 0.5),
            ring: own.between(0.002, 0.008),
            bright: 0.35 + 0.5 * bright,
            body: 0.3,
            bounces: 2,
            gain: 2.0 * gear * exp2(-1.8 * take.unit()),
        };
        rattle.add(&mut out, when, &mut own, &mut take);
    }
    let slide = (span + 0.05).min(0.4);
    scrape(&mut out, 0.01, slide, 1900.0 * exp2(bright - 0.5), 0.0, 0.8 * cloth * spread.sqrt(), &mut take);
    let snaps =
        Crunch { snaps: 7, seconds: 0.06, hz: own.near(1150.0, 0.3), ring: 0.0022, gain: 5.0 * bone, rush: 1.4 };
    snaps.add(&mut out, 0.002, &mut own, &mut take);
    space(&mut out, 0.12, &mut own);
    finish(out, 34.0, lerp(0.35, 1.7, grit), &[], -2.0)
}
