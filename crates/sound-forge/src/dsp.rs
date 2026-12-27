//! The maths every model is built from. Nothing here calls the system's `sin`
//! or `exp`: those differ slightly between PCs, and a recipe has to give the
//! same samples everywhere.

use std::f32::consts::{LN_2, LOG2_E, TAU};

pub const RATE: u32 = 48_000;
const STEP: f32 = 1.0 / RATE as f32;

pub fn samples(seconds: f32) -> usize {
    (seconds.max(0.0) * RATE as f32) as usize
}

pub fn silence(seconds: f32) -> Vec<f32> {
    vec![0.0; samples(seconds)]
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// `powi` is allowed to round differently from one build to the next; this is not.
pub fn squared(x: f32) -> f32 {
    x * x
}

/// 2 to the power of `x`.
pub fn exp2(x: f32) -> f32 {
    let x = x.clamp(-120.0, 120.0);
    let whole = x.floor();
    let f = x - whole;
    let part = 1.0
        + f * (LN_2 + f * (0.240_226_5 + f * (0.055_504_1 + f * (0.009_618_1 + f * (0.001_333_4 + f * 0.000_154)))));
    part * f32::from_bits(((whole as i32 + 127) as u32) << 23)
}

/// Decibels to a multiplier.
pub fn db(x: f32) -> f32 {
    exp2(x * 0.166_096_4)
}

/// e to the power of `-x`.
pub fn fade(x: f32) -> f32 {
    exp2(-LOG2_E * x)
}

/// What to multiply by each sample to fall by 1/e in `seconds`.
pub fn fall(seconds: f32) -> f32 {
    fade(STEP / seconds.max(1e-5))
}

/// Levels that need not change every sample are worked out once for this many.
pub const BLOCK: usize = 16;

/// The same as [`fall`], for a level that is updated once per block.
pub fn fall_per_block(seconds: f32) -> f32 {
    fall(seconds / BLOCK as f32)
}

/// Sine of an angle in whole turns, so 0.25 is the top.
pub fn sine(turns: f32) -> f32 {
    let mut x = turns - (turns + 0.5).floor();
    if x.abs() > 0.25 {
        x = 0.5 * x.signum() - x;
    }
    let y = x * TAU;
    let s = y * y;
    y * (1.0 - s / 6.0 * (1.0 - s / 20.0 * (1.0 - s / 42.0 * (1.0 - s / 72.0))))
}

/// A small random number generator (PCG).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u32, stream: u32) -> Self {
        let mut r = Rng(((stream as u64) << 32 | seed as u64) ^ 0x9E37_79B9_7F4A_7C15);
        // Nearby seeds start out alike, so the first few numbers are dropped.
        for _ in 0..4 {
            r.next();
        }
        r
    }

    pub fn next(&mut self) -> u32 {
        let s = self.0;
        self.0 = s.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        ((s ^ (s >> 22)) >> (22 + (s >> 61))) as u32
    }

    /// 0 to 1.
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }

    /// -1 to 1.
    pub fn noise(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        lerp(low, high, self.unit())
    }

    /// `x`, up to this many octaves higher or lower.
    pub fn near(&mut self, x: f32, octaves: f32) -> f32 {
        x * exp2(self.noise() * octaves)
    }

    pub fn sign(&mut self) -> f32 {
        if self.next() >> 31 == 0 {
            1.0
        } else {
            -1.0
        }
    }
}

/// The random numbers behind one sound. Every layer has its own, so moving one
/// slider never reshuffles the others.
#[derive(Clone, Copy)]
pub struct Dice(pub u32);

impl Dice {
    /// The same for all eight takes of a sound: its resonances and echoes.
    pub fn own(self, layer: u32) -> Rng {
        Rng::new(self.0 >> 3, layer)
    }

    /// Different for every take.
    pub fn take(self, layer: u32) -> Rng {
        Rng::new(self.0, layer + 1000)
    }
}

/// A two-pole filter that can be moved while it runs (Simper's state variable form).
#[derive(Clone, Copy)]
pub struct Filter {
    a: [f64; 3],
    mix: [f64; 3],
    state: [f64; 2],
}

const FLAT: f32 = 0.707;

impl Filter {
    fn new(hz: f32, k: f32, bend: f32, mix: [f32; 3]) -> Self {
        let half = hz.clamp(5.0, RATE as f32 * 0.45) * STEP / 2.0;
        let g = (sine(half) / sine(half + 0.25) * bend) as f64;
        let a = 1.0 / (1.0 + g * (g + k as f64));
        Filter { a: [a, g * a, g * g * a], mix: mix.map(f64::from), state: [0.0; 2] }
    }

    pub fn low(hz: f32) -> Self {
        Self::new(hz, 1.0 / FLAT, 1.0, [0.0, 0.0, 1.0])
    }

    pub fn high(hz: f32) -> Self {
        Self::new(hz, 1.0 / FLAT, 1.0, [1.0, -1.0 / FLAT, -1.0])
    }

    /// Lets one band through at its own level. A higher `q` is narrower.
    pub fn band(hz: f32, q: f32) -> Self {
        Self::new(hz, 1.0 / q, 1.0, [0.0, 1.0 / q, 0.0])
    }

    /// Turns a wide band around `hz` up or down.
    pub fn bell(hz: f32, q: f32, gain_db: f32) -> Self {
        let a = db(gain_db / 2.0);
        let k = 1.0 / (q * a);
        Self::new(hz, k, 1.0, [1.0, k * (a * a - 1.0), 0.0])
    }

    /// Turns everything below `hz` up or down.
    pub fn low_shelf(hz: f32, gain_db: f32) -> Self {
        let a = db(gain_db / 2.0);
        Self::new(hz, 1.0 / FLAT, 1.0 / a.sqrt(), [1.0, (a - 1.0) / FLAT, a * a - 1.0])
    }

    /// Turns everything above `hz` up or down.
    pub fn high_shelf(hz: f32, gain_db: f32) -> Self {
        let a = db(gain_db / 2.0);
        Self::new(hz, 1.0 / FLAT, a.sqrt(), [a * a, (1.0 - a) * a / FLAT, 1.0 - a * a])
    }

    /// Takes over another filter's settings without a click.
    pub fn follow(&mut self, other: Filter) {
        (self.a, self.mix) = (other.a, other.mix);
    }

    pub fn run(&mut self, x: f32) -> f32 {
        let ([a1, a2, a3], [s1, s2], x) = (self.a, self.state, x as f64);
        let v3 = x - s2;
        let v1 = a1 * s1 + a2 * v3;
        let v2 = s2 + a2 * s1 + a3 * v3;
        self.state = [2.0 * v1 - s1, 2.0 * v2 - s2];
        (self.mix[0] * x + self.mix[1] * v1 + self.mix[2] * v2) as f32
    }

    pub fn apply(mut self, buf: &mut [f32]) {
        buf.iter_mut().for_each(|s| *s = self.run(*s));
    }
}

pub const BANDS: usize = 8;

/// Eight band filters. They run side by side because that is several times
/// faster than one after another.
pub struct Bank {
    q: f32,
    a: [[f32; BANDS]; 3],
    state: [[f32; BANDS]; 2],
}

impl Bank {
    pub fn new(hz: &[f32; BANDS], q: f32) -> Self {
        let mut bank = Bank { q, a: [[0.0; BANDS]; 3], state: [[0.0; BANDS]; 2] };
        bank.tune(hz);
        bank
    }

    pub fn tune(&mut self, hz: &[f32; BANDS]) {
        for (i, hz) in hz.iter().enumerate() {
            let a = Filter::band(*hz, self.q).a;
            (0..3).for_each(|n| self.a[n][i] = a[n] as f32);
        }
    }

    /// One sample of all bands together, each with its own input and level.
    pub fn run(&mut self, x: &[f32; BANDS], gain: &[f32; BANDS]) -> f32 {
        let [a1, a2, a3] = &self.a;
        let [s1, s2] = &mut self.state;
        let mut out = [0.0f32; BANDS];
        for i in 0..BANDS {
            let v3 = x[i] - s2[i];
            let v1 = a1[i] * s1[i] + a2[i] * v3;
            let v2 = s2[i] + a2[i] * s1[i] + a3[i] * v3;
            s1[i] = 2.0 * v1 - s1[i];
            s2[i] = 2.0 * v2 - s2[i];
            out[i] = v1 * gain[i];
        }
        out.iter().sum::<f32>() / self.q
    }
}

/// How much to turn up noise in a band so that it averages 1, however narrow the band is.
pub fn even(hz: f32, q: f32) -> f32 {
    let width = (1.57 * hz / q).min(RATE as f32 / 2.0);
    (1.5 * RATE as f32 / width).sqrt()
}

/// A burst of noise through one resonance.
#[derive(Clone, Copy)]
pub struct Burst {
    pub hz: f32,
    pub q: f32,
    /// How many octaves higher (or lower) the resonance starts, and how fast it gets to `hz`.
    pub drop: f32,
    pub drop_time: f32,
    pub attack: f32,
    pub decay: f32,
    /// Share of the level that dies four times slower.
    pub linger: f32,
    /// How unsteady the level is, in octaves. Real blasts never fade smoothly.
    pub rough: f32,
    /// Average level at the start, whatever the width of the band.
    pub gain: f32,
}

impl Default for Burst {
    fn default() -> Self {
        Burst {
            hz: 1000.0,
            q: 1.0,
            drop: 0.0,
            drop_time: 0.02,
            attack: 0.0002,
            decay: 0.02,
            linger: 0.0,
            rough: 0.5,
            gain: 1.0,
        }
    }
}

impl Burst {
    pub fn add(&self, out: &mut [f32], at: f32, rng: &mut Rng) {
        let gain = self.gain * even(self.hz, self.q);
        let last = self.decay * if self.linger > 0.01 { 20.0 } else { 8.0 };
        let (from, len) = (samples(at).min(out.len()), samples(last + self.attack * 4.0));
        let to = (from + len).min(out.len());

        let (fast_k, slow_k, rise_k) = (fall(self.decay), fall(self.decay * 4.0), fall(self.attack));
        let drop_k = fall_per_block(self.drop_time);
        let (mut fast, mut slow, mut rise, mut drop) = (1.0 - self.linger, self.linger, 1.0f32, self.drop);
        let mut filter = Filter::band(self.hz * exp2(drop), self.q);
        let (mut level, mut wanted, mut wait) = (1.0f32, 1.0f32, 0usize);
        for block in out[from..to].chunks_mut(BLOCK) {
            if self.drop != 0.0 {
                filter.follow(Filter::band(self.hz * exp2(drop), self.q));
                drop *= drop_k;
            }
            if wait == 0 {
                wanted = exp2(rng.noise() * self.rough);
                wait = 2 + (rng.unit() * 12.0) as usize;
            }
            wait -= 1;
            level += (wanted - level) * 0.35;
            for o in block {
                fast *= fast_k;
                slow *= slow_k;
                rise *= rise_k;
                *o += filter.run(rng.noise()) * gain * level * (fast + slow) * (1.0 - rise);
            }
        }
    }
}

/// A falling low note: the push you feel more than hear.
#[derive(Clone, Copy)]
pub struct Thump {
    pub from: f32,
    pub to: f32,
    pub sweep: f32,
    pub attack: f32,
    pub decay: f32,
    pub gain: f32,
}

impl Thump {
    pub fn add(&self, out: &mut [f32], at: f32, rng: &mut Rng) {
        let from = samples(at).min(out.len());
        let to = (from + samples(self.decay * 8.0)).min(out.len());
        let (sweep_k, rise_k, fade_k) = (fall(self.sweep), fall(self.attack), fall(self.decay));
        let (mut above, mut rise, mut fade, mut phase) = (self.from - self.to, 1.0f32, self.gain, 0.0f32);
        // Drifts a little, so it never sits still like a test tone.
        let mut drift = Filter::low(25.0);
        for o in &mut out[from..to] {
            above *= sweep_k;
            rise *= rise_k;
            fade *= fade_k;
            phase += (self.to + above) * (1.0 + drift.run(rng.noise()) * 5.0).max(0.2) * STEP;
            phase -= phase.floor();
            *o += sine(phase) * fade * (1.0 - rise);
        }
    }
}

/// One way a solid thing rings.
#[derive(Clone, Copy)]
pub struct Mode {
    pub hz: f32,
    pub decay: f32,
    pub gain: f32,
}

/// Rings `modes` by hitting them with `hit`.
pub fn ring(out: &mut [f32], at: f32, hit: &[f32], modes: &[Mode]) {
    let from = samples(at).min(out.len());
    for m in modes.iter().filter(|m| m.hz < RATE as f32 * 0.42) {
        let turn = m.hz * STEP;
        let r = fall(m.decay) as f64;
        let (b1, b2) = (2.0 * r * sine(turn + 0.25) as f64, -r * r);
        let gain = m.gain as f64 * sine(turn) as f64;
        let (mut y1, mut y2) = (0.0, 0.0);
        let mut step = |x: f64| {
            let y = x + b1 * y1 + b2 * y2;
            (y1, y2) = (y, y1);
            y as f32
        };
        let struck = hit.len().min(out.len() - from);
        let (start, rest) = out[from..].split_at_mut(struck);
        start.iter_mut().zip(hit).for_each(|(o, x)| *o += step(*x as f64 * gain));
        rest.iter_mut().take(samples(m.decay * 7.5)).for_each(|o| *o += step(0.0));
    }
}

/// Adds a finished layer, with its loudest sample at `peak`.
pub fn place(out: &mut [f32], at: f32, layer: &[f32], peak: f32) {
    let top = layer.iter().fold(1e-9f32, |m, s| m.max(s.abs()));
    let from = samples(at).min(out.len());
    for (o, s) in out[from..].iter_mut().zip(layer) {
        *o += s * peak / top;
    }
}

/// Average level of the loudest stretch of this length.
pub fn loudest(buf: &[f32], seconds: f32) -> f32 {
    let n = samples(seconds).clamp(1, buf.len().max(1));
    let (mut sum, mut top) = (0.0f64, 0.0f64);
    for (i, s) in buf.iter().enumerate() {
        sum += *s as f64 * *s as f64;
        if i >= n {
            sum -= buf[i - n] as f64 * buf[i - n] as f64;
        }
        top = top.max(sum);
    }
    (top / n as f64).sqrt() as f32
}

/// What lies halfway between the samples, starting just before the first one.
pub fn halfway(x: &[f32]) -> Vec<f32> {
    const REACH: usize = 16;
    // Half-band filter: every second weight of a windowed sinc is zero.
    let mut weights = [0.0f32; REACH];
    for (k, w) in weights.iter_mut().enumerate() {
        let x = k as f32 + 0.5;
        let window = 0.42 + 0.5 * sine(x / (2.0 * REACH as f32) + 0.25) + 0.08 * sine(x / REACH as f32 + 0.25);
        let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
        *w = sign * window / (std::f32::consts::PI * x);
    }
    let total: f32 = weights.iter().sum::<f32>() * 2.0;

    let padded = [&[0.0; REACH], x, &[0.0; REACH + 1]].concat();
    let mut out = vec![0.0f32; x.len() + 1];
    for (k, w) in weights.iter().enumerate() {
        let (before, after) = (&padded[REACH - 1 - k..], &padded[REACH + k..]);
        for ((o, a), b) in out.iter_mut().zip(before).zip(after) {
            *o += w / total * (a + b);
        }
    }
    out
}

/// Soft clipping after `gain`. Works at twice the rate and averages the curve
/// between samples, so the new overtones do not fold back down as whistles.
pub fn saturate(buf: &mut [f32], gain: f32) {
    let mut between = halfway(buf);
    let mut last = 0.0f32;
    let mut clip = |x: f32| {
        let x = x * gain;
        let y = (x + last) / ((1.0 + x * x).sqrt() + (1.0 + last * last).sqrt());
        last = x;
        y
    };
    for (s, b) in buf.iter_mut().zip(&mut between) {
        *b = clip(*b);
        *s = clip(*s);
    }
    for (s, a) in buf.iter_mut().zip(&halfway(&between[1..])) {
        *s = 0.5 * (*s + a);
    }
}

/// The last step of every sound: no rumble or offset, a set level, and an end
/// that fades out instead of clicking. `density` is how hard the loudest part
/// pushes into the clipper; 0.2 leaves it alone and 2 is a wall. Clipping makes
/// everything sound alike, so `tone` comes after it.
pub fn finish(mut buf: Vec<f32>, low_cut: f32, density: f32, tone: &[Filter], peak_db: f32) -> Vec<f32> {
    const QUIET: f32 = 0.0006;
    Filter::high(low_cut).apply(&mut buf);
    let level = loudest(&buf, 0.03);
    if level > 0.0 {
        saturate(&mut buf, density / level);
    }
    if !tone.is_empty() {
        tone.iter().for_each(|f| f.apply(&mut buf));
        // The new peaks are caught lightly, or the sound would end up quieter than its neighbours.
        let level = loudest(&buf, 0.03).max(1e-6);
        saturate(&mut buf, 0.6 * density / level);
    }
    Filter::high(low_cut * 0.7).apply(&mut buf);
    // A speaker draws a curve through the samples, and that can go higher than any of them.
    let top = buf.iter().chain(&halfway(&buf)).fold(1e-9f32, |m, s| m.max(s.abs()));
    let heard = buf.iter().rposition(|s| s.abs() > top * QUIET).map_or(1, |i| i + 1);
    buf.truncate(heard);
    let gain = db(peak_db) / top;
    let fade = (heard / 5).min(samples(0.03)).max(1);
    for (i, s) in buf.iter_mut().rev().enumerate() {
        let left = (i as f32 / fade as f32).min(1.0);
        *s *= gain * left * left * (3.0 - 2.0 * left);
    }
    // Filters smear a little of the first hit to the front; without this it would start with a step.
    let start = 12.min(heard);
    buf[..start].iter_mut().enumerate().for_each(|(i, s)| *s *= i as f32 / start as f32);
    buf
}

/// Turns a sound down if its loudest moment is above `level`. Soft sounds have
/// low peaks, so with the peaks lined up they would come out louder than hard ones.
pub fn at_most(mut buf: Vec<f32>, level: f32) -> Vec<f32> {
    let gain = (db(level) / loudest(&buf, 0.05).max(1e-6)).min(1.0);
    buf.iter_mut().for_each(|s| *s *= gain);
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maths_is_close_to_the_real_thing() {
        for i in -4000..4000 {
            let x = i as f32 / 173.0;
            assert!((exp2(x) / x.exp2() - 1.0).abs() < 2e-5, "{x}");
            assert!((sine(x) - (x as f64 * std::f64::consts::TAU).sin() as f32).abs() < 2e-5, "{x}");
        }
    }

    #[test]
    fn filters_cut_and_boost_where_they_should() {
        let level = |filter: Filter, hz: f32| {
            let mut tone: Vec<f32> = (0..RATE as usize / 2).map(|i| sine(i as f32 * hz / RATE as f32)).collect();
            filter.apply(&mut tone);
            20.0 * (loudest(&tone[RATE as usize / 4..], 0.1) * std::f32::consts::SQRT_2).log10()
        };
        assert!(level(Filter::low(1000.0), 8000.0) < -34.0);
        assert!(level(Filter::high(1000.0), 100.0) < -38.0);
        assert!(level(Filter::band(1000.0, 4.0), 1000.0).abs() < 0.1);
        assert!((level(Filter::bell(1000.0, 1.0, 6.0), 1000.0) - 6.0).abs() < 0.1);
        assert!((level(Filter::low_shelf(500.0, -9.0), 40.0) + 9.0).abs() < 0.2);
        assert!((level(Filter::high_shelf(2000.0, 9.0), 15000.0) - 9.0).abs() < 0.2);
    }

    /// Clipping a 9 kHz tone makes overtones at 27, 45 and 63 kHz. None of them
    /// fit, so any that fold back show up at 21, 3 and 15 kHz.
    #[test]
    fn clipping_does_not_fold_overtones_back() {
        let mut tone: Vec<f32> = (0..RATE as usize / 2).map(|i| sine(i as f32 * 9000.0 / RATE as f32)).collect();
        saturate(&mut tone, 3.0);
        let at = |hz: f32| {
            let part = |shift: f32| -> f32 {
                tone[4800..19_200]
                    .iter()
                    .enumerate()
                    .map(|(i, s)| s * sine((i as f32 * hz / RATE as f32) % 1.0 + shift))
                    .sum()
            };
            (part(0.0).powi(2) + part(0.25).powi(2)).sqrt()
        };
        // The last one is so close to the limit that some is left, but nobody hears 21 kHz.
        for (folded, most) in [(3000.0, -50.0), (15_000.0, -50.0), (21_000.0, -40.0)] {
            let level = 20.0 * (at(folded) / at(9000.0)).log10();
            assert!(level < most, "{level} dB at {folded} Hz");
        }
    }
}
