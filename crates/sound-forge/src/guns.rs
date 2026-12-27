//! Gunshots: ordinary, suppressed, science fiction, and tubes that throw something big.

use crate::dsp::*;
use crate::parts::*;

pub fn gunshot(v: &[f32], dice: Dice) -> Vec<f32> {
    let &[size, crack, body, thump, mech, bright, grit, room, tail, length] = v else { unreachable!() };
    let stretch = exp2(-1.2 + 2.3 * length);
    let mut dry = silence(0.1 + 0.6 * stretch);
    gas(&mut dry, size, body, lerp(-2.8, 0.2, bright), lerp(0.7, 2.1, grit), stretch, dice);
    let note = exp2(-1.35 * size) * 108.0;
    let push = Thump {
        from: note * 4.2,
        to: note,
        sweep: 0.008 + 0.02 * size,
        attack: 0.0012,
        decay: (0.022 + 0.06 * size) * stretch,
        gain: 7.0 * thump * thump,
    };
    push.add(&mut dry, 0.001, &mut dice.own(2));
    // The gas cloud itself is one slow swing of pressure, felt more than heard.
    pressure(&mut dry, 0.0022, 0.0021 * exp2(1.5 * size), 1.2 + 3.2 * thump);
    ease_in(&mut dry, 0.0002 + 0.007 * squared(1.0 - crack));
    muzzle(&mut dry, size, crack, dice);
    strike(&mut dry, 0.0008, 0.006, lerp(0.3, 3.4, crack) * lerp(1.2, 0.7, grit));
    let level = loudest(&dry, 0.01);
    saturate(&mut dry, lerp(0.5, 2.6, grit) / level);

    let mut out = dry.clone();
    out.resize(samples(0.3 + 2.1 * tail.max(room * 0.3) * lerp(0.6, 1.1, length)).max(dry.len()), 0.0);
    action(&mut out, size, mech * (2.2 - 0.9 * mech), bright, dice);
    walls(&mut out, &dry, room, dice);
    street(&mut out, &dry, tail, lerp(0.5, 1.2, length), dice);
    let scale = exp2(0.75 - 1.7 * size);
    let mut tone = voice(800.0 * scale, dice);
    tone.extend([
        Filter::low_shelf(150.0 * scale.sqrt(), lerp(-9.0, 8.0, thump)),
        Filter::bell(450.0 * scale, 0.5, lerp(-7.0, 4.0, body)),
        Filter::high_shelf(3000.0, lerp(-12.0, 5.5, bright)),
    ]);
    finish(out, lerp(48.0, 26.0, size), lerp(0.7, 2.3, grit) * lerp(1.2, 0.75, crack), &tone, -1.0)
}

/// Lifts the first few milliseconds, which is what makes a shot hit rather than swell.
fn strike(buf: &mut [f32], at: f32, seconds: f32, extra: f32) {
    let from = samples(at);
    for (i, s) in buf[from..].iter_mut().enumerate().take(samples(seconds * 9.0)) {
        *s *= 1.0 + extra * exp2(-(i as f32) / (seconds * 0.7 * RATE as f32));
    }
    buf[..from].iter_mut().for_each(|s| *s *= 1.0 + extra);
}

/// What makes one gun recognisable next to another of the same size: a part of
/// its sound that sticks out, and one that is missing.
fn voice(middle: f32, dice: Dice) -> Vec<Filter> {
    let mut own = dice.own(8);
    let loud = Filter::bell(own.near(middle, 0.9), own.between(0.8, 1.8), own.between(3.0, 8.0));
    let hollow = Filter::bell(own.near(middle * 1.6, 1.6), own.between(0.7, 1.6), own.between(-9.0, -3.0));
    vec![loud, hollow]
}

/// Rounds off the start, for shots with no snap to them.
fn ease_in(buf: &mut [f32], seconds: f32) {
    let n = samples(seconds).max(1);
    for (i, s) in buf.iter_mut().skip(samples(0.0008)).take(n).enumerate() {
        *s *= i as f32 / n as f32;
    }
}

/// The first two milliseconds: the pressure wave, its bounce off the ground and the snap of the bullet.
fn muzzle(out: &mut [f32], size: f32, crack: f32, dice: Dice) {
    let (mut own, mut take) = (dice.own(3), dice.take(3));
    let blast = 0.000_22 * exp2(3.6 * size);
    let bounce = 0.0011 * exp2(2.0 * own.unit());
    let wave = 2.5 + 4.0 * crack;
    for (when, gain) in [(0.0, wave), (bounce, -wave * 0.45), (bounce * 2.7, wave * 0.22)] {
        pressure(out, 0.0006 + when, blast, gain);
    }
    // The bullet is faster than sound, so its own tiny shock wave lands first.
    pressure(out, 0.0003, 0.000_12, 5.0 * crack);
    let snap = Burst {
        hz: 3600.0,
        q: 0.6,
        attack: 0.00004,
        decay: 0.0012,
        linger: 0.1,
        rough: 1.2,
        gain: 8.5 * crack,
        ..Burst::default()
    };
    snap.add(out, 0.0004, &mut take);
    // Splinters of the snap coming back from things close by.
    for _ in 0..5 {
        let shard = Burst {
            hz: take.near(4800.0, 0.6),
            q: 1.2,
            attack: 0.00004,
            decay: take.between(0.0003, 0.0009),
            gain: crack * take.between(0.8, 3.2),
            ..Burst::default()
        };
        shard.add(out, take.between(0.0015, 0.014), &mut take);
    }
}

/// A blast wave: straight up, then down past zero and back.
fn pressure(out: &mut [f32], at: f32, seconds: f32, gain: f32) {
    let from = samples(at);
    let n = seconds * RATE as f32;
    for (i, o) in out[from..].iter_mut().take((n * 9.0) as usize + 4).enumerate() {
        let t = i as f32 / n;
        let rise = (i as f32 / 2.0).min(1.0);
        *o += gain * rise * (1.0 - t) * fade(t);
    }
}

/// Hot gas rushing out: noise in eight bands. Highs die first, and all of them slide down as it cools.
fn gas(out: &mut [f32], size: f32, body: f32, tilt: f32, rough: f32, stretch: f32, dice: Dice) {
    let (mut own, mut take) = (dice.own(4), dice.take(4));
    let scale = exp2(0.55 - 1.15 * size);
    let octave = |i: usize| i as f32 * 1.05;
    let hz: [f32; BANDS] = std::array::from_fn(|i| own.near(90.0 * exp2(octave(i)) * scale, 0.2).min(15_000.0));
    let gain: [f32; BANDS] = std::array::from_fn(|i| {
        let o = octave(i);
        let middle = exp2(-squared((o - 2.7) / 1.9));
        db(own.noise() * 4.0 + (tilt - 1.0) * (o - 2.0) + lerp(-15.0, 5.0, body) * middle - 6.0 * (1.0 - body))
    });
    let decay: [f32; BANDS] =
        std::array::from_fn(|i| (0.013 + 0.034 * size) * stretch * exp2(-0.42 * (octave(i) - 2.0)));
    // Highs spike and drop, but what is left of them hangs on for a while.
    let linger: [f32; BANDS] = std::array::from_fn(|i| 0.08 + 0.028 * i as f32);
    let fumes = Fumes { hz, gain, decay, drop: 0.9, drop_time: 0.006 + 0.02 * size, linger, rough };
    fumes.add(out, 0.0008, &mut dice.own(14), &mut take);

    // The barrel and frame favour a few notes. This is most of what makes one gun sound unlike another.
    for _ in 0..3 {
        let voice = Burst {
            hz: own.near(900.0 * scale, 1.5),
            q: own.between(1.8, 3.6),
            drop: own.between(0.0, 0.5),
            drop_time: 0.02,
            attack: 0.0008,
            decay: (0.014 + 0.02 * size) * stretch * own.between(0.6, 1.3),
            linger: 0.05,
            rough,
            gain: own.between(0.3, 1.0) * (0.3 + body),
        };
        voice.add(out, 0.001, &mut own);
    }
}

/// The bolt or slide opening and closing.
fn action(out: &mut [f32], size: f32, gain: f32, bright: f32, dice: Dice) {
    let (mut own, mut take) = (dice.own(5), dice.take(5));
    let open = lerp(0.014, 0.03, size) * own.between(0.8, 1.3);
    let close = open + lerp(0.034, 0.085, size) * own.between(0.8, 1.3);
    for (when, force) in [(open, 0.55), (close, 1.0)] {
        let clack = Clack {
            hz: own.near(lerp(3400.0, 2000.0, size), 0.25),
            ring: own.between(0.003, 0.008),
            bright: 0.45 + 0.5 * bright,
            body: 0.4,
            bounces: 2,
            gain: gain * force,
        };
        clack.add(out, when * take.between(0.97, 1.03), &mut own, &mut take);
    }
}

/// The first part of a shot, faded out, for echoes.
fn start_of(dry: &[f32], seconds: f32) -> Vec<f32> {
    let n = dry.len().min(samples(seconds));
    dry[..n].iter().enumerate().map(|(i, s)| s * (1.0 - squared(i as f32 / n as f32))).collect()
}

/// Close walls: a handful of clear reflections, then a short dense wash.
fn walls(out: &mut [f32], dry: &[f32], room: f32, dice: Dice) {
    let (mut own, mut take) = (dice.own(6), dice.take(6));
    let mut dull = start_of(dry, 0.12);
    Filter::low(4500.0).apply(&mut dull);
    let near = |i: i32| 0.35 * room * exp2(-0.3 * i as f32);
    echo(out, &dull, (0..8).map(|i| (0.004 + 0.0055 * (i as f32 + own.unit()), near(i) * own.sign())));
    let wash = Wash {
        from: 0.012,
        hold: 0.03 + 0.04 * room,
        near: 0.35 * room,
        long: 0.15 + 0.6 * room,
        far: 0.45 * room,
        clumps: 0.2,
        dull: 0.5,
    };
    wash.add(out, dry, &mut own, &mut take);
}

/// Open air: nearby fronts answer in clumps, a few big ones further off throw
/// the whole shot back, and what is left gets darker the further it has come.
fn street(out: &mut [f32], dry: &[f32], tail: f32, stretch: f32, dice: Dice) {
    let (mut own, mut take) = (dice.own(7), dice.take(7));
    let wash = Wash {
        from: 0.015,
        hold: (0.09 + 0.17 * tail) * stretch * own.between(0.75, 1.3),
        near: 0.85 * tail * exp2(tail - 1.0),
        long: (0.7 + 2.0 * tail) * stretch,
        far: 0.34 * tail,
        clumps: 0.85,
        dull: 2.3,
    };
    wash.add(out, dry, &mut own, &mut take);

    let mut heard = start_of(dry, 0.09);
    let mut when = own.between(0.07, 0.14) * stretch;
    for i in 0..4 {
        Filter::low(2800.0 * exp2(-0.55 * i as f32)).apply(&mut heard);
        let gain = 0.7 * tail * tail * exp2(-0.8 * i as f32 + 0.5 * own.noise());
        // No wall is flat, so each answer is a few copies on top of each other.
        for n in 0..4 {
            let late = (0.004 + 0.004 * i as f32) * (n as f32 + own.unit());
            echo(out, &heard, [(when + late, gain * exp2(-0.6 * n as f32) * own.sign())]);
        }
        when += own.between(0.07, 0.2) * stretch;
    }
}

/// A can on the muzzle: the crack becomes a dull pop and a puff, and the gun's own clatter is suddenly loud.
pub fn suppressed(v: &[f32], dice: Dice) -> Vec<f32> {
    let &[size, pop, hiss, thump, click, can, crack, bright, room, length] = v else { unreachable!() };
    let stretch = exp2(-1.2 + 2.0 * length);
    let mut dry = silence(0.08 + 0.4 * stretch);
    let (mut own, mut take) = (dice.own(20), dice.take(20));

    gas(&mut dry, 0.1 + 0.55 * size, pop, lerp(-4.2, -0.8, bright), 0.7, 0.45 * stretch, dice);
    dry.iter_mut().for_each(|s| *s *= 0.25 + pop);
    let note = 125.0 * exp2(-1.1 * size);
    let push = Thump {
        from: note * 3.0,
        to: note,
        sweep: 0.009,
        attack: 0.0015,
        decay: 0.026 * stretch,
        gain: 2.6 * thump * thump,
    };
    push.add(&mut dry, 0.001, &mut take);
    // Gas squeezed through the baffles, a moment late.
    for (hz, gain, slow) in [(2600.0, 0.8, 1.0), (5200.0, 1.0, 0.8), (9500.0, 0.6, 0.6)] {
        let puff = Burst {
            hz: own.near(hz * lerp(0.75, 1.25, bright), 0.2),
            q: 0.8,
            drop: 0.5,
            drop_time: 0.03,
            attack: 0.0025,
            decay: 0.022 * stretch * slow,
            linger: 0.12,
            rough: 0.6,
            gain: gain * hiss * 1.5,
        };
        puff.add(&mut dry, 0.002, &mut take);
    }
    // The can itself: a short tube, rung by the noise inside it.
    let base = own.between(620.0, 1150.0) * exp2(-0.5 * size);
    let modes: Vec<Mode> = [1.0, 2.05, 3.2, 4.6]
        .into_iter()
        .map(|n| Mode {
            hz: base * n * own.between(0.95, 1.05),
            decay: 0.028 * stretch / n.sqrt(),
            gain: 1.0 / n.sqrt(),
        })
        .collect();
    let mut tube = silence(0.25);
    let hit: Vec<f32> = (0..200).map(|i| take.noise() * (1.0 - i as f32 / 200.0)).collect();
    ring(&mut tube, 0.0, &hit, &modes);
    place(&mut dry, 0.001, &tube, 6.0 * can);
    muzzle(&mut dry, 0.2, 0.9 * crack * crack, dice);
    strike(&mut dry, 0.0008, 0.005, 0.8);
    let level = loudest(&dry, 0.01).max(0.05);
    saturate(&mut dry, 0.7 / level);

    let mut out = dry.clone();
    out.resize(samples(0.25 + 0.9 * room).max(dry.len()), 0.0);
    action(&mut out, size, 1.5 * click, 0.3 + 0.6 * bright, dice);
    walls(&mut out, &dry, 0.8 * room, dice);
    street(&mut out, &dry, 0.5 * room, 0.6, dice);
    let mut tone = voice(1500.0 * exp2(0.5 - size), dice);
    tone.extend([
        Filter::low_shelf(170.0, lerp(-10.0, 5.0, thump)),
        Filter::bell(520.0, 0.5, lerp(-7.0, 6.0, pop)),
        Filter::high_shelf(3500.0, lerp(-6.0, 5.0, bright)),
    ]);
    finish(out, 38.0, 0.75, &tone, -2.0)
}

/// A gun that never existed: a note that falls like a stone, torn up by a second note and wrapped in sparks.
pub fn energy(v: &[f32], dice: Dice) -> Vec<f32> {
    let &[pitch, sweep, buzz, crack, thump, sparks, flutter, grit, tail, length] = v else { unreachable!() };
    let stretch = exp2(-1.2 + 2.2 * length);
    let mut dry = silence(0.12 + 0.55 * stretch);
    let (mut own, mut take) = (dice.own(30), dice.take(30));

    let low = 110.0 * exp2(2.6 * pitch);
    let ratio = own.between(1.3, 3.4);
    let speed = (0.018 + 0.05 * own.unit()) * stretch;
    for side in [-0.006, 0.0, 0.009] {
        let (mut phase, mut other) = (take.unit(), take.unit());
        let (mut above, mut force, mut bite) = (3.6 * sweep, 1.0f32, 1.0f32);
        let (above_k, force_k, bite_k) = (fall(speed), fall(0.05 * stretch), fall(0.03 * stretch));
        let mut wobble = Filter::low(60.0);
        for (i, o) in dry.iter_mut().enumerate() {
            let hz = low * exp2(above) * (1.0 + side + wobble.run(take.noise()) * (0.15 + 0.4 * grit));
            phase += hz / RATE as f32;
            other += (hz * ratio).min(9000.0) / RATE as f32;
            (phase, other) = (phase - phase.floor(), other - other.floor());
            above *= above_k;
            force *= force_k;
            bite *= bite_k;
            let rise = (i as f32 / 30.0).min(1.0);
            *o += rise * force * sine(phase + 0.55 * buzz * bite * sine(other));
        }
    }
    let arcs = Crunch { snaps: 26, seconds: 0.16 * stretch, hz: 4200.0, ring: 0.0012, gain: 1.3 * sparks, rush: 1.0 };
    arcs.add(&mut dry, 0.001, &mut own, &mut take);
    let sizzle = Burst {
        hz: 5200.0,
        q: 0.7,
        drop: 0.6,
        drop_time: 0.05,
        decay: 0.035 * stretch,
        linger: 0.15,
        rough: 1.8,
        gain: 0.7 * sparks,
        ..Burst::default()
    };
    sizzle.add(&mut dry, 0.001, &mut take);
    gas(&mut dry, 0.35, 0.4 * crack, -1.5, 1.0, 0.4 * stretch, dice);
    let push =
        Thump { from: 260.0, to: 52.0, sweep: 0.016, attack: 0.0012, decay: 0.05 * stretch, gain: 3.4 * thump * thump };
    push.add(&mut dry, 0.001, &mut take);
    ease_in(&mut dry, 0.0002 + 0.005 * squared(1.0 - crack));
    muzzle(&mut dry, 0.3, 1.2 * crack, dice);
    strike(&mut dry, 0.0008, 0.006, lerp(0.4, 2.6, crack));
    let level = loudest(&dry, 0.01);
    saturate(&mut dry, lerp(0.4, 2.4, grit) / level);

    let mut out = dry.clone();
    out.resize(samples(0.3 + 1.6 * tail.max(flutter * 0.5)).max(dry.len()), 0.0);
    // A few quick repeats, like the shot bouncing inside the machine.
    let gap = own.between(0.028, 0.06);
    let mut dull = dry.clone();
    Filter::low(3800.0).apply(&mut dull);
    echo(&mut out, &dull, (1..7).map(|i| (gap * i as f32, 1.9 * flutter * exp2(-0.9 * i as f32))));
    street(&mut out, &dry, tail, lerp(0.6, 1.2, length), dice);
    let mut tone = voice(700.0 * exp2(1.5 * pitch), dice);
    tone.push(Filter::low_shelf(120.0, lerp(-8.0, 5.0, thump)));
    finish(out, 32.0, lerp(0.6, 2.0, grit), &tone, -1.0)
}

/// A tube that throws something: a hollow pop, a push of air, and a rocket leaving if there is one.
pub fn launcher(v: &[f32], dice: Dice) -> Vec<f32> {
    let &[size, pop, puff, rocket, roar, thump, clunk, bright, tail, length] = v else { unreachable!() };
    let stretch = exp2(-0.9 + 1.45 * length);
    let mut dry = silence(0.2 + 0.4 * stretch + if rocket + roar > 0.0 { 1.0 * stretch } else { 0.0 });
    let (mut own, mut take) = (dice.own(40), dice.take(40));

    // A tube shut at one end only sounds the odd notes of its scale.
    let base = own.near(210.0 * exp2(-1.3 * size), 0.15);
    let modes: Vec<Mode> = [1.0, 3.0, 5.0, 7.0, 9.0]
        .into_iter()
        .map(|n| Mode {
            hz: base * n * own.between(0.96, 1.04),
            decay: (0.03 + 0.03 * size) / n.sqrt(),
            gain: exp2(-0.35 * (n - 1.0)),
        })
        .collect();
    let mut tube = silence(0.5);
    let mut hit = silence(0.012);
    pressure(&mut hit, 0.0, 0.0012, 1.5);
    hit.iter_mut().enumerate().for_each(|(i, s)| *s += 0.35 * take.noise() * exp2(-(i as f32) / 150.0));
    ring(&mut tube, 0.0, &hit, &modes);
    place(&mut dry, 0.001, &tube, 4.6 * pop);
    muzzle(&mut dry, 0.4 + 0.5 * size, 0.35 * pop, dice);
    gas(&mut dry, 0.35 + 0.6 * size, puff, lerp(-4.0, -0.5, bright), 0.9, 0.8 * stretch, dice);
    let push = Thump {
        from: base * 1.4,
        to: 40.0,
        sweep: 0.03,
        attack: 0.002,
        decay: 0.09 * stretch,
        gain: 4.2 * thump * thump,
    };
    push.add(&mut dry, 0.001, &mut take);

    motor(&mut dry[samples(0.01)..], rocket, roar, bright, stretch, dice);
    strike(&mut dry, 0.0008, 0.03, 1.2);
    let level = loudest(&dry, 0.02);
    saturate(&mut dry, 1.0 / level);

    let mut out = dry.clone();
    out.resize(samples(0.4 + 1.8 * tail).max(dry.len()), 0.0);
    let lock = Clack { hz: 1500.0, ring: 0.012, bright: 0.3 + 0.5 * bright, body: 0.9, bounces: 3, gain: 8.0 * clunk };
    lock.add(&mut out, 0.055 + 0.05 * size, &mut own, &mut take);
    street(&mut out, &dry, 1.5 * tail, 1.0, dice);
    let mut tone = voice(900.0 * exp2(0.8 - 1.6 * size), dice);
    tone.extend([
        Filter::low_shelf(120.0, lerp(-8.0, 5.0, thump)),
        Filter::high_shelf(2800.0, lerp(-10.0, 5.0, bright)),
    ]);
    finish(out, 26.0, 0.8, &tone, -1.0)
}

/// A rocket motor. It surges and sputters, and sinks and dulls as it flies off.
fn motor(out: &mut [f32], rocket: f32, roar: f32, bright: f32, stretch: f32, dice: Dice) {
    const HZ: [f32; BANDS] = [68.0, 150.0, 330.0, 740.0, 1600.0, 3300.0, 6200.0, 10_500.0];
    const LEVEL: [f32; BANDS] = [1.3, 1.1, 0.7, 1.0, 1.0, 0.85, 0.6, 0.4];
    if rocket + roar <= 0.0 {
        return;
    }
    let (mut own, mut take) = (dice.own(41), dice.take(41));
    let hz = HZ.map(|hz| own.near(hz, 0.15));
    let full: [f32; BANDS] = std::array::from_fn(|b| {
        let share = if b < 2 { roar } else { rocket * exp2(0.4 * (bright - 0.5) * (b as f32 - 3.0)) };
        0.6 * LEVEL[b] * share * even(hz[b], 0.9)
    });
    let mut bank = Bank::new(&hz, 0.9);
    let (mut surge, mut colour, mut pitch) = (Sway::new(0.05), Sway::new(0.09), Sway::new(0.12));
    let (mut spit, mut level) = ([1.0f32; BANDS], [0.0f32; BANDS]);
    let whole = out.len() as f32;
    for (n, block) in out.chunks_mut(BLOCK).enumerate() {
        let t = (n * BLOCK) as f32 / RATE as f32;
        let far = t / stretch;
        let left = 1.0 - squared((n * BLOCK) as f32 / whole);
        let power = (1.0 - fade(t / 0.03)) * (0.86 * fade(far / 0.22) + 0.14 * fade(far / 0.75)) * left;
        if power < 0.0005 && t > 0.2 {
            break;
        }
        let push = power * exp2(1.2 * surge.next(&mut own));
        let shine = 0.45 * colour.next(&mut own) - 0.5 * far;
        // The pitch drops as it leaves, and keeps sinking the further it gets.
        let shift = exp2(0.9 * fade(far / 0.16) - 0.8 * far + 0.25 * pitch.next(&mut own));
        if n % 4 == 0 {
            bank.tune(&hz.map(|hz| hz * shift));
        }
        let mut wanted = [0.0f32; BANDS];
        for b in 0..BANDS {
            // The fuel burns unevenly: short bangs and gaps, faster in the highs.
            if take.unit() < 0.03 + 0.03 * b as f32 {
                spit[b] = exp2(1.5 * take.noise());
            }
            wanted[b] = full[b] * push * spit[b] * exp2(shine * (b as f32 - 2.5));
        }
        for o in block {
            (0..BANDS).for_each(|b| level[b] += (wanted[b] - level[b]) * 0.03);
            *o += bank.run(&[take.noise(); BANDS], &level);
        }
    }
}

/// A slow random drift between -1 and 1.
struct Sway {
    /// About how long it takes to change its mind.
    seconds: f32,
    wait: f32,
    aim: f32,
    now: f32,
}

impl Sway {
    fn new(seconds: f32) -> Self {
        Sway { seconds, wait: 0.0, aim: 0.0, now: 0.0 }
    }

    /// Moves on by one block.
    fn next(&mut self, rng: &mut Rng) -> f32 {
        let step = BLOCK as f32 / RATE as f32;
        self.wait -= step;
        if self.wait <= 0.0 {
            (self.aim, self.wait) = (rng.noise(), self.seconds * rng.between(0.5, 2.0));
        }
        self.now += (self.aim - self.now) * step * 3.0 / self.seconds;
        self.now
    }
}
