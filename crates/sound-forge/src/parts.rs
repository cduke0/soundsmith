//! Small events that several models share: metal clacks, cracks and rooms.

use crate::dsp::*;

/// A short uneven contact, used to set things ringing.
pub fn tick(rng: &mut Rng, seconds: f32, dull_hz: f32) -> Vec<f32> {
    let n = samples(seconds).max(4);
    let mut soft = Filter::low(dull_hz);
    (0..n + 48)
        .map(|i| {
            let shape = sine(0.5 * (i as f32 + 0.5) / n as f32).max(0.0);
            soft.run(if i < n { (0.6 + 0.4 * rng.noise()) * shape } else { 0.0 })
        })
        .collect()
}

/// Two solid parts meeting: a bolt, a magazine, a buckle. Never one hit, but a
/// few within some thousandths of a second, each on a slightly different spot.
#[derive(Clone, Copy)]
pub struct Clack {
    /// Middle of its resonances.
    pub hz: f32,
    /// Seconds the metal rings. Plastic is about 0.002, a steel slide 0.01.
    pub ring: f32,
    /// 0 is a dull knock, 1 a bright snap.
    pub bright: f32,
    /// The hollow knock of the part it is mounted in.
    pub body: f32,
    /// How many times the parts bounce before they settle.
    pub bounces: usize,
    pub gain: f32,
}

impl Clack {
    /// `own` picks what the thing is made of, `take` how it lands this time.
    pub fn add(&self, out: &mut [f32], at: f32, own: &mut Rng, take: &mut Rng) {
        // Many short notes at once: too few, or too long, and it turns into a toy bell.
        let mut parts: Vec<Mode> = (0..18)
            .map(|_| {
                let up = own.between(-0.9, 1.7);
                // Past 10 kHz only a few notes would be left, and those stick out.
                let hz = self.hz * exp2(up);
                Mode {
                    hz: if hz < 10_000.0 { hz } else { own.between(3000.0, 10_000.0) },
                    decay: self.ring * own.between(0.3, 1.5) * exp2(-0.5 * up.max(0.0)),
                    gain: own.between(0.2, 1.0) * exp2((self.bright - 0.4) * 1.2 * up),
                }
            })
            .collect();
        for low in [0.17, 0.31] {
            let hz = own.near(self.hz * low, 0.3);
            parts.push(Mode { hz, decay: 0.0025 + self.ring * 0.3, gain: 0.45 * self.body });
        }
        // Half of all things brush against each other just before they really meet.
        let brush = own.between(0.0015, 0.006);
        let brushes = own.unit() < 0.5;

        let mut layer = silence(0.045 + self.ring * 12.0);
        let mut touch = |when: f32, force: f32| {
            let spot: Vec<Mode> =
                parts.iter().map(|m| Mode { gain: m.gain * exp2(1.3 * take.noise()), ..*m }).collect();
            let length = lerp(0.0004, 0.00006, self.bright) * take.between(0.8, 1.3);
            let mut hit = tick(take, length, lerp(3500.0, 20_000.0, self.bright));
            hit.iter_mut().for_each(|s| *s *= force);
            ring(&mut layer, when, &hit, &spot);
            let air = lerp(6500.0, 11_500.0, self.bright);
            for (hz, decay, gain) in
                [(self.hz, 0.0024, 0.5), (self.hz * 1.9, 0.0012, 1.4), (air, 0.0011, 0.6 + 4.2 * self.bright)]
            {
                let snap = Burst {
                    hz: take.near(hz, 0.2),
                    q: 0.5,
                    decay,
                    attack: 0.00002,
                    linger: 0.06,
                    rough: 1.0,
                    gain: force * gain,
                    ..Burst::default()
                };
                snap.add(&mut layer, when, take);
            }
        };
        if brushes {
            touch(0.0, 0.22);
        }
        let (mut when, mut force) = (brush, 1.0);
        for i in 0..=self.bounces {
            touch(when, force);
            // Each bounce is lower than the last, and so comes back sooner.
            when += own.between(0.003, 0.009) * exp2(-0.4 * i as f32);
            force *= own.between(0.2, 0.5);
        }
        place(out, at, &layer, self.gain);
    }
}

/// Two surfaces sliding: a run of tiny contacts, most of them barely there.
/// With `swell` at 1 it builds up to the end, as when a part is pushed home.
pub fn scrape(out: &mut [f32], at: f32, seconds: f32, hz: f32, swell: f32, gain: f32, take: &mut Rng) {
    if gain <= 0.0 {
        return;
    }
    let mut layer = silence(seconds + 0.03);
    let steps = (seconds / 0.0016) as usize;
    for i in 0..steps {
        let along = (i as f32 + take.unit()) / steps as f32;
        let hump = sine(along * 0.5).max(0.0).sqrt();
        let grain = Burst {
            hz: take.near(hz * lerp(0.85, 1.2, along), 0.9),
            q: 0.8,
            attack: 0.0001,
            decay: take.between(0.0003, 0.0018),
            gain: lerp(hump, squared(along), swell) * exp2(-5.0 * take.unit()),
            ..Burst::default()
        };
        grain.add(&mut layer, along * seconds, take);
    }
    place(out, at, &layer, gain);
}

/// Grit being pressed into the ground. `press` says how hard, for every moment
/// from 0 to `seconds`, so the noise belongs to the step instead of lying on top.
pub struct Grind {
    pub seconds: f32,
    /// Seconds between grains, and how long each one lasts.
    pub every: f32,
    pub grain: f32,
    pub hz: f32,
    /// How many octaves the grains differ.
    pub spread: f32,
    pub gain: f32,
}

impl Grind {
    pub fn add(&self, out: &mut [f32], at: f32, press: impl Fn(f32) -> f32, take: &mut Rng) {
        if self.gain <= 0.0 {
            return;
        }
        let mut t = 0.0;
        while t < self.seconds {
            let force = press(t);
            // Most grains only shift. A few give way with a crack.
            let luck = exp2(-5.5 * take.unit());
            let grain = Burst {
                hz: take.near(self.hz, self.spread),
                q: 0.9,
                attack: 0.00004,
                decay: self.grain * take.between(0.4, 1.6),
                gain: self.gain * force * luck,
                ..Burst::default()
            };
            if force * luck > 0.01 {
                grain.add(out, at + t, take);
            }
            t += self.every * take.between(0.3, 1.7);
        }
    }
}

/// Bone, shell or grit giving way: a spray of tiny snaps, thick at the start.
pub struct Crunch {
    pub snaps: usize,
    pub seconds: f32,
    pub hz: f32,
    /// Seconds each piece rings.
    pub ring: f32,
    pub gain: f32,
    /// Above 1 packs the snaps towards the start.
    pub rush: f32,
}

impl Crunch {
    pub fn add(&self, out: &mut [f32], at: f32, own: &mut Rng, take: &mut Rng) {
        let voices: Vec<f32> = (0..7).map(|_| own.near(self.hz, 0.9)).collect();
        let mut layer = silence(self.seconds + self.ring * 12.0 + 0.02);
        for i in 0..self.snaps {
            // The first snap is always the big one, right on time.
            let when =
                if i == 0 { 0.0 } else { exp2(self.rush * 1.6 * (take.unit() - 1.0)) * take.unit() * self.seconds };
            let force = if i == 0 { 1.0 } else { exp2(-3.6 * take.unit() - 1.2 * when / self.seconds) };
            let pick = (take.unit() * voices.len() as f32) as usize;
            let hz = take.near(voices[pick.min(voices.len() - 1)], 0.12);
            let decay = self.ring * take.between(0.5, 1.4);
            let modes = [
                Mode { hz, decay, gain: 1.0 },
                Mode { hz: hz * take.between(1.5, 1.9), decay: decay * 0.7, gain: 0.7 },
                Mode { hz: hz * take.between(2.3, 3.1), decay: decay * 0.5, gain: 0.5 },
            ];
            // Small pieces make shorter contacts.
            let mut hit = tick(take, 0.0001 + 0.0002 * force, 14_000.0);
            hit.iter_mut().for_each(|s| *s *= force);
            ring(&mut layer, when, &hit, &modes);
            let grain =
                Burst { hz: hz * 1.8, q: 0.8, attack: 0.00005, decay: 0.0012, gain: force * 0.3, ..Burst::default() };
            grain.add(&mut layer, when, take);
        }
        place(out, at, &layer, self.gain);
    }
}

/// A wide burst of noise in eight bands, each fading in its own time.
pub struct Fumes {
    pub hz: [f32; BANDS],
    pub gain: [f32; BANDS],
    pub decay: [f32; BANDS],
    /// How many octaves higher it all starts, and how fast it comes down.
    pub drop: f32,
    pub drop_time: f32,
    /// Share of each band that dies four times slower.
    pub linger: [f32; BANDS],
    /// How unsteady each band is, in octaves.
    pub rough: f32,
}

impl Fumes {
    /// The lowest bands only swing a few times before they are gone, so chance
    /// alone would make every take a different gun. They follow `own` instead.
    pub fn add(&self, out: &mut [f32], at: f32, own: &mut Rng, take: &mut Rng) {
        const STEADY: usize = 4;
        const Q: f32 = 0.9;
        let from = samples(at).min(out.len());
        let last = self.decay.iter().fold(0.0f32, |a, b| a.max(*b)) * 20.0;
        let full: [f32; BANDS] = std::array::from_fn(|i| self.gain[i] * even(self.hz[i], Q));
        let fast_k = self.decay.map(fall_per_block);
        let slow_k = self.decay.map(|d| fall_per_block(d * 4.0));
        let drop_k = fall_per_block(self.drop_time);
        let (mut fast, mut slow, mut drop) = (self.linger.map(|l| 1.0 - l), self.linger, self.drop);
        let (mut flicker, mut aim, mut level) = ([1.0f32; BANDS], [1.0f32; BANDS], [0.0f32; BANDS]);
        let mut bank = Bank::new(&self.hz.map(|hz| hz * exp2(drop)), Q);
        for (n, block) in out[from..].chunks_mut(BLOCK).enumerate().take(samples(last) / BLOCK) {
            if drop > 0.01 {
                bank.tune(&self.hz.map(|hz| hz * exp2(drop)));
                drop *= drop_k;
            }
            let mut wanted = [0.0f32; BANDS];
            for b in 0..BANDS {
                // High bands flicker faster than low ones.
                let dice = if b < STEADY { &mut *own } else { &mut *take };
                if dice.unit() < 0.05 + 0.03 * b as f32 {
                    aim[b] = exp2(dice.noise() * self.rough);
                }
                flicker[b] += (aim[b] - flicker[b]) * 0.4;
                fast[b] *= fast_k[b];
                slow[b] *= slow_k[b];
                wanted[b] = full[b] * flicker[b] * (fast[b] + slow[b]);
            }
            // The very start has to be instant; after that, changes are smoothed.
            let glide = if n < 4 { 0.12 } else { 0.05 };
            for o in block {
                (0..BANDS).for_each(|b| level[b] += (wanted[b] - level[b]) * glide);
                let (low, high) = (own.noise(), take.noise());
                *o += bank.run(&std::array::from_fn(|b| if b < STEADY { low } else { high }), &level);
            }
        }
    }
}

/// One copy of `dry` for each echo, given as seconds and strength.
pub fn echo(out: &mut [f32], dry: &[f32], echoes: impl IntoIterator<Item = (f32, f32)>) {
    for (at, gain) in echoes {
        for (o, d) in out.iter_mut().skip(samples(at)).zip(dry) {
            *o += d * gain;
        }
    }
}

/// Echoes too many to tell apart. They are noise in the same colour as the
/// sound that caused them, coming back in clumps, with the highs lost first.
#[derive(Clone, Copy)]
pub struct Wash {
    pub from: f32,
    /// How long nearby surfaces keep answering, and how loudly.
    pub hold: f32,
    pub near: f32,
    /// Seconds for the rest to fall by 60 dB, and its strength.
    pub long: f32,
    pub far: f32,
    /// 0 is a smooth hall, 1 is separate walls down a street.
    pub clumps: f32,
    /// How fast the air swallows the highs: each band loses this many times 6 dB
    /// per second more than the one below it.
    pub dull: f32,
}

const PARTS: [f32; BANDS] = [62.0, 140.0, 320.0, 720.0, 1520.0, 3040.0, 6000.0, 11_000.0];

impl Wash {
    /// `own` places the walls, so they stay put between takes.
    pub fn add(&self, out: &mut [f32], dry: &[f32], own: &mut Rng, take: &mut Rng) {
        const Q: f32 = 1.1;
        let start = samples(self.from);
        if self.near + self.far < 0.001 || start >= out.len() {
            return;
        }
        let mut walls = Vec::new();
        let mut t = 0.0;
        while t < self.hold * 3.0 + self.long {
            walls.push((samples(t) / BLOCK, exp2(-3.0 * own.unit())));
            t += own.between(0.006, 0.05) * (1.0 + t * 2.0);
        }
        let mut next = walls.into_iter().peekable();
        let colour = PARTS.map(|hz| {
            let mut heard = dry[..dry.len().min(samples(0.06))].to_vec();
            Filter::band(hz, Q).apply(&mut heard);
            loudest(&heard, 0.02) * even(hz, Q)
        });
        let top = colour.iter().fold(0.0f32, |a, b| a.max(*b));
        // Highs clump tighter and die sooner.
        let clump: [f32; BANDS] = std::array::from_fn(|i| fall_per_block(0.055 * exp2(-0.45 * i as f32)));
        let long: [f32; BANDS] = std::array::from_fn(|i| self.long * (1.1 - 0.11 * i as f32));

        let mut bank = Bank::new(&PARTS, Q);
        let (mut answer, mut level) = ([0.0f32; BANDS], [0.0f32; BANDS]);
        for (i, block) in out[start..].chunks_mut(BLOCK).enumerate() {
            let t = (i * BLOCK) as f32 / RATE as f32;
            let mut arrived = 0.0;
            while let Some(w) = next.next_if(|w| w.0 <= i) {
                arrived += w.1;
            }
            let near = self.near / (1.0 + squared(squared(t / self.hold)));
            let mut wanted = [0.0f32; BANDS];
            for b in 0..BANDS {
                answer[b] = answer[b] * clump[b] + arrived;
                let far = self.far * exp2(-9.966 * t / long[b]);
                // Bright while the nearest walls answer, dark later on.
                let air = exp2(self.dull * (0.1 - t) * b as f32);
                wanted[b] = colour[b] * (near + far) * air * lerp(0.5, answer[b], self.clumps);
            }
            if i > 100 && wanted.iter().all(|w| *w < top * 0.0005) {
                break;
            }
            for o in block {
                (0..BANDS).for_each(|b| level[b] += (wanted[b] - level[b]) * 0.02);
                *o += bank.run(&[take.noise(); BANDS], &level);
            }
        }
    }
}

/// The room a small sound was made in: a few dozen faint copies. Without any,
/// it sounds cut out with scissors.
pub fn space(out: &mut [f32], room: f32, own: &mut Rng) {
    const COPIES: usize = 60;
    let long = 0.05 + 0.3 * room;
    let dry = out.to_vec();
    let mut dull = dry.clone();
    Filter::low(3200.0).apply(&mut dull);
    let copies: Vec<(f32, f32)> = (0..COPIES)
        .map(|i| {
            let along = (i as f32 + own.unit()) / COPIES as f32;
            (0.003 + along * long, 0.24 * room * own.sign() * exp2(-6.0 * along))
        })
        .collect();
    let (near, far) = copies.split_at(COPIES / 3);
    echo(out, &dry, near.iter().copied());
    echo(out, &dull, far.iter().copied());
}
