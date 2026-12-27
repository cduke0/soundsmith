//! Reload clicks: magazines, slides, bolts and pumps.

use crate::dsp::*;
use crate::parts::*;

/// The same ending for all three: held close to the ear, so bright, with a
/// hint of the room. Hardly any clipping, because the peaks are the click.
fn wrap(mut out: Vec<f32>, size: f32, grit: f32, own: &mut Rng) -> Vec<f32> {
    // A hand and a sleeve moving, far below the clicks. Pure silence between them sounds like a computer.
    let hand = Burst {
        hz: 2400.0,
        q: 0.4,
        attack: 0.02,
        decay: 0.09,
        linger: 0.2,
        rough: 1.8,
        gain: 0.0025,
        ..Burst::default()
    };
    hand.add(&mut out, 0.0, own);
    space(&mut out, 0.1, own);
    out = finish(out, 130.0, lerp(0.22, 0.95, grit * grit), &[Filter::high_shelf(7500.0, 7.0)], -2.0);
    at_most(out, -15.0 + 4.0 * size)
}

/// A magazine coming out or going in. Out is a sharp catch, a slide and a soft
/// release; in is a touch, a slide and a firm knock. The slider moves the
/// weight from one to the other.
pub fn mag(v: &[f32], dice: Dice) -> Vec<f32> {
    let &[seat, size, metal, catch, slide, knock, rattle, bright, grit, pace] = v else { unreachable!() };
    let (mut own, mut take) = (dice.own(90), dice.take(90));
    let mut out = silence(0.6);
    let gap = lerp(0.035, 0.2, pace) * lerp(0.8, 1.2, size) * take.between(0.93, 1.07);
    let hz = 4300.0 * exp2(-1.1 * size + 0.5 * (bright - 0.5));
    let steel = 0.0018 + 0.009 * metal * metal;
    let small = Clack {
        hz: own.near(hz * 1.45, 0.2),
        ring: steel * 0.8,
        bright: 0.4 + 0.6 * bright,
        body: 0.15,
        bounces: 1,
        gain: 1.0,
    };
    let big = Clack {
        hz: own.near(hz * 0.72, 0.2),
        ring: steel,
        bright: 0.2 + 0.6 * bright,
        body: 0.05 + 0.25 * knock,
        bounces: 2,
        gain: 1.0,
    };
    let knock = knock.max(0.03);

    Clack { gain: catch * lerp(1.0, 0.2, seat), ..small }.add(&mut out, 0.001, &mut own, &mut take);
    Clack { gain: 0.4 * knock * lerp(0.8, 1.0, seat), ..big }.add(&mut out, 0.004, &mut own, &mut take);
    scrape(&mut out, 0.006, gap, hz * lerp(0.8, 1.05, metal), seat, 0.2 * slide, &mut take);
    Clack { gain: knock * lerp(0.35, 1.0, seat), ..big }.add(&mut out, gap, &mut own, &mut take);
    let thud = Thump {
        from: 330.0,
        to: 135.0,
        sweep: 0.007,
        attack: 0.0008,
        decay: 0.012 + 0.012 * size,
        gain: 0.09 * knock * knock * lerp(0.3, 1.0, seat),
    };
    thud.add(&mut out, gap, &mut take);
    // The catch snaps shut just after the magazine stops.
    let late = gap + own.between(0.008, 0.02);
    Clack { gain: 0.9 * catch * seat, ..small }.add(&mut out, late, &mut own, &mut take);
    loose(&mut out, gap, hz * 1.2, steel, rattle, &mut own, &mut take);
    wrap(out, size, grit, &mut own)
}

/// A slide or bolt: back against its stop, then home.
pub fn slide(v: &[f32], dice: Dice) -> Vec<f32> {
    let &[pace, back, home, size, metal, spring, body, rattle, bright, grit] = v else { unreachable!() };
    let (mut own, mut take) = (dice.own(100), dice.take(100));
    let mut out = silence(0.7);
    let gap = lerp(0.045, 0.3, pace) * take.between(0.95, 1.05);
    let hz = 3700.0 * exp2(-0.9 * size + 0.5 * (bright - 0.5));
    let steel = 0.002 + 0.01 * metal * metal;
    let stop = Clack {
        hz: own.near(hz * 1.15, 0.2),
        ring: steel * 0.8,
        bright: 0.3 + 0.6 * bright,
        body: 0.35 * body,
        bounces: 2,
        gain: back,
    };
    let shut = Clack {
        hz: own.near(hz * 0.85, 0.2),
        ring: steel,
        bright: 0.4 + 0.6 * bright,
        body: 0.5 * body,
        bounces: 3,
        gain: home.max(0.03),
    };

    let pull = (gap * 0.45).min(0.07);
    scrape(&mut out, 0.0, pull, hz * 0.9, 0.8, 0.12 * spring * back.max(0.3), &mut take);
    stop.add(&mut out, pull, &mut own, &mut take);
    // The spring drags the slide forward, faster and faster.
    coil(&mut out, pull + gap * 0.35, gap * 0.65, hz * 0.6, 0.32 * spring, &mut own, &mut take);
    scrape(&mut out, pull + gap * 0.4, gap * 0.6, hz * 1.2, 1.0, 0.16 * spring, &mut take);
    shut.add(&mut out, pull + gap, &mut own, &mut take);
    let thud = Thump {
        from: 300.0,
        to: 120.0 * exp2(-0.4 * size),
        sweep: 0.007,
        attack: 0.0008,
        decay: 0.014,
        gain: 0.16 * body * body * home,
    };
    thud.add(&mut out, pull + gap, &mut take);
    loose(&mut out, pull + gap, hz * 1.3, steel, rattle, &mut own, &mut take);
    wrap(out, size, grit, &mut own)
}

/// A pump: chk, then chuk. Longer and heavier than a slide, with a shell on the move.
pub fn pump(v: &[f32], dice: Dice) -> Vec<f32> {
    let &[pace, back, forward, size, metal, rail, shell, body, bright, grit] = v else { unreachable!() };
    let (mut own, mut take) = (dice.own(110), dice.take(110));
    let mut out = silence(0.78);
    let gap = lerp(0.09, 0.3, pace) * take.between(0.95, 1.05);
    let stroke = gap * 0.6;
    let hz = 3000.0 * exp2(-0.9 * size + 0.5 * (bright - 0.5));
    let steel = 0.002 + 0.009 * metal * metal;
    let knock = Clack { hz, ring: steel, bright: 0.25 + 0.65 * bright, body: 0.55 * body, bounces: 3, gain: 1.0 };

    for (start, force, tone) in [(0.0, back, 1.12), (gap, forward.max(0.03), 0.9)] {
        // Unlocking tick, the grip running along the tube, then the stop.
        Clack { hz: hz * 1.6 * tone, body: 0.1, bounces: 1, gain: 0.4 * force, ..knock }.add(
            &mut out,
            start + 0.001,
            &mut own,
            &mut take,
        );
        scrape(&mut out, start + 0.004, stroke, hz * tone, 0.6, 0.22 * rail * force.max(0.25), &mut take);
        Clack { hz: own.near(hz * tone, 0.12), gain: force, ..knock }.add(
            &mut out,
            start + stroke,
            &mut own,
            &mut take,
        );
        let thud = Thump {
            from: 270.0 * tone,
            to: 105.0 * tone,
            sweep: 0.009,
            attack: 0.001,
            decay: 0.018,
            gain: 0.2 * body * body * force,
        };
        thud.add(&mut out, start + stroke, &mut take);
    }
    // The old shell knocks its way out while the grip is back.
    for i in 0..3 {
        let hull = Clack {
            hz: own.near(1700.0, 0.2),
            ring: 0.004,
            bright: 0.45,
            body: 0.9,
            bounces: 1,
            gain: 1.4 * shell * exp2(-0.8 * i as f32),
        };
        hull.add(&mut out, stroke + 0.012 + take.between(0.01, 0.03) * i as f32, &mut own, &mut take);
    }
    wrap(out, size, grit, &mut own)
}

/// Small parts that keep shaking after a knock.
fn loose(out: &mut [f32], at: f32, hz: f32, steel: f32, gain: f32, own: &mut Rng, take: &mut Rng) {
    let mut when = at;
    for i in 0..5 {
        when += take.between(0.008, 0.026);
        let part = Clack {
            hz: own.near(hz, 0.4),
            ring: steel * 0.8,
            bright: 0.6,
            body: 0.1,
            bounces: 1,
            gain: 2.0 * gain * gain * exp2(-0.5 * i as f32 - 1.5 * take.unit()),
        };
        part.add(out, when, own, take);
    }
}

/// A spring being let go: its turns rub and click, closer and closer together.
fn coil(out: &mut [f32], at: f32, seconds: f32, hz: f32, gain: f32, own: &mut Rng, take: &mut Rng) {
    let mut layer = silence(seconds + 0.06);
    let turns = 13;
    for i in 0..turns {
        let along = 1.0 - squared(1.0 - (i as f32 + 0.9 * take.unit()) / turns as f32);
        let force = (0.2 + 0.8 * along) * exp2(-2.0 * take.unit());
        // Every turn is a different length, so no two give the same note.
        let modes: Vec<Mode> = (0..9)
            .map(|_| Mode {
                hz: own.near(hz * 1.8, 1.1),
                decay: own.between(0.0006, 0.0022),
                gain: force * own.between(0.3, 1.0),
            })
            .collect();
        ring(&mut layer, along * seconds, &tick(take, 0.0001, 14_000.0), &modes);
        let rub = Burst { hz: hz * 2.2, q: 0.6, attack: 0.0001, decay: 0.0016, gain: 0.5 * force, ..Burst::default() };
        rub.add(&mut layer, along * seconds, take);
    }
    place(out, at, &layer, gain);
}
