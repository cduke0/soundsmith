//! Footsteps.

use crate::dsp::*;
use crate::parts::*;

/// How hard one part of the shoe presses, `t` seconds after it lands.
fn press(t: f32, rise: f32, hold: f32) -> f32 {
    if t < 0.0 {
        0.0
    } else {
        (1.0 - fade(t / rise)) * fade(t / hold)
    }
}

pub fn footstep(v: &[f32], dice: Dice) -> Vec<f32> {
    let &[heel, toe, floor, weight, grit, hollow, metal, soft, bright, pace] = v else { unreachable!() };
    let (mut own, mut take) = (dice.own(80), dice.take(80));
    let mut out = silence(0.49);
    let gap = lerp(0.04, 0.16, pace) * take.between(0.88, 1.14);
    // No two steps land alike, but the same shoe keeps the same balance.
    let force = [heel.max(0.03) * take.between(0.85, 1.1), 0.52 * toe * take.between(0.75, 1.15)];

    let up = exp2(1.1 * (bright - 0.5));
    let shoe = own.near(1.0, 0.25);
    let boards: Vec<Mode> = (0..5)
        .map(|i| Mode {
            hz: own.near(150.0 * exp2(0.55 * i as f32), 0.2),
            decay: own.between(0.012, 0.03),
            gain: exp2(-0.35 * i as f32),
        })
        .collect();
    let grate: Vec<Mode> = (0..14)
        .map(|_| {
            let o = own.between(0.0, 3.2);
            Mode { hz: 480.0 * exp2(o), decay: own.between(0.01, 0.04) * exp2(-0.4 * o), gain: own.between(0.3, 1.0) }
        })
        .collect();

    // One short contact, sharp on stone and round on carpet.
    let mut touch = |out: &mut [f32], at: f32, force: f32, light: f32| {
        let bands = [
            (260.0, 0.008, 0.5 * lerp(0.4, 1.3, weight) * (1.0 - light)),
            (780.0, 0.0038, 0.9),
            (1900.0, 0.0019, 0.5 + 0.9 * floor),
            (4400.0, 0.0011, 0.1 + 1.9 * floor),
            (9000.0, 0.0006, 0.05 + 1.0 * floor * floor),
        ];
        for (n, (hz, decay, gain)) in bands.into_iter().enumerate() {
            let hit = Burst {
                hz: take.near(hz * shoe * up * exp2(0.35 * light), 0.12),
                q: 0.9,
                attack: lerp(0.004, 0.00003, floor.sqrt()),
                decay: decay * lerp(3.2, 1.0, floor.sqrt()),
                linger: 0.05,
                rough: 0.8,
                gain: gain * (1.0 - 0.35 * grit) * force * exp2((bright - 0.5) * 0.8 * (n as f32 - 2.0)),
                ..Burst::default()
            };
            hit.add(out, at, &mut take);
        }
    };
    let mut roll = dice.take(81);
    touch(&mut out, 0.001, force[0], 0.0);
    // The sole rolls down after the heel, and the toe lands as several small
    // touches. This is what keeps a step from sounding like two drum hits.
    for i in 0..5 {
        let when = 0.004 + 0.045 * squared((i as f32 + roll.unit()) / 5.0);
        touch(&mut out, when, force[0] * exp2(-1.6 - 2.4 * roll.unit()), 0.5);
    }
    let mut when = gap;
    for i in 0..4 {
        let part = if i == 1 { 1.0 } else { exp2(-0.8 - 2.2 * roll.unit()) };
        touch(&mut out, when, force[1] * part, 1.0);
        when += roll.between(0.002, 0.011);
    }

    let mut take = dice.take(82);
    for (at, force, light) in [(0.001, force[0], 0.0), (gap + 0.004, force[1], 0.35)] {
        let push = Thump {
            from: 190.0 * shoe,
            to: 78.0,
            sweep: 0.009,
            attack: 0.002,
            decay: 0.018,
            gain: 1.3 * weight * weight * force * (1.0 - light),
        };
        push.add(&mut out, at, &mut take);
        let blow = tick(&mut take, lerp(0.0016, 0.0003, floor), lerp(1500.0, 11_000.0, floor));
        for (modes, gain) in [(&boards, 2.4 * hollow), (&grate, 3.6 * metal)] {
            let mut layer = silence(0.4);
            ring(&mut layer, 0.0, &blow, modes);
            place(&mut out, at, &layer, gain * force);
        }
    }

    // Everything loose under the shoe moves only while the shoe presses on it.
    let hold = 0.014 + 0.012 * weight + 0.012 * grit;
    let (rise, late) = (lerp(0.007, 0.002, floor), gap - 0.006);
    let under = |t: f32| force[0] * press(t, rise, hold) + 1.5 * force[1] * press(t - late, 0.009, hold * 1.2);
    let seconds = gap + 0.16;
    let stones =
        Grind { seconds, every: 0.0011, grain: 0.0007, hz: 4000.0 * up, spread: 0.9, gain: 7.0 * grit * (0.4 + grit) };
    stones.add(&mut out, 0.001, under, &mut take);
    let dust = Grind { seconds, every: 0.0009, grain: 0.0005, hz: 4000.0 * up, spread: 0.8, gain: 0.5 + 0.8 * floor };
    dust.add(&mut out, 0.001, under, &mut take);
    let rubber = Grind { seconds, every: 0.0016, grain: 0.0032, hz: 1900.0 * up, spread: 0.7, gain: 5.5 * soft };
    rubber.add(&mut out, 0.001, under, &mut take);

    space(&mut out, 0.1, &mut own);
    let step = finish(out, 42.0, lerp(0.06, 0.5, weight * weight), &[], -2.0);
    // Heavy people are loud. Everyone else should sit under the rest of the game.
    at_most(step, -19.3 + 7.0 * weight)
}
