//! Level and fades. Everything works on a whole mono sound at once.

pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |top, s| top.max(s.abs()))
}

/// Level of the loudest 50 ms, in dB below full scale.
pub fn loudness_db(samples: &[f32], rate: u32) -> f32 {
    let window = (rate as usize / 20).clamp(1, samples.len().max(1));
    let mut sum: f64 = 0.0;
    let mut top: f64 = 0.0;
    for (i, s) in samples.iter().enumerate() {
        sum += (*s as f64).powi(2);
        if i >= window {
            sum -= (samples[i - window] as f64).powi(2);
        }
        top = top.max(sum);
    }
    10.0 * (top / window as f64).log10() as f32
}

pub fn fade(samples: &mut [f32], fade_in: usize, fade_out: usize) {
    for (i, s) in samples.iter_mut().take(fade_in).enumerate() {
        *s *= i as f32 / fade_in as f32;
    }
    for (i, s) in samples.iter_mut().rev().take(fade_out).enumerate() {
        *s *= i as f32 / fade_out as f32;
    }
}

/// Turns loud moments down smoothly so nothing goes over `ceiling`.
pub fn limit(samples: &mut [f32], rate: u32, ceiling: f32) {
    if peak(samples) <= ceiling {
        return;
    }
    let levels: Vec<f32> = samples.iter().map(|s| s.abs()).collect();
    for (s, gain) in samples.iter_mut().zip(safe_gains(&levels, rate, ceiling)) {
        *s = (*s * gain).clamp(-ceiling, ceiling);
    }
}

/// How much to turn each sample down so that `levels` stay under `ceiling`.
/// It goes down just before a loud moment, and comes back slower than a bass
/// wave moves, so neither can be heard as distortion.
pub fn safe_gains(levels: &[f32], rate: u32, ceiling: f32) -> Vec<f32> {
    let n = levels.len();
    let half = (rate as usize / 700).max(1);
    let recover = 1.0 - (-1.0 / (rate as f32 * 0.03)).exp();
    let need = |i: usize| ceiling / levels[i].max(ceiling);
    // The lowest gain needed nearby, then averaged over the same distance, so
    // the gain is always low enough at the peak itself.
    let mut lowest = vec![1f32; n];
    let mut queue = std::collections::VecDeque::<(usize, f32)>::new();
    let mut now = 1f32;
    for i in 0..n + half {
        if i < n {
            let need = need(i);
            while queue.back().is_some_and(|b| b.1 >= need) {
                queue.pop_back();
            }
            queue.push_back((i, need));
        }
        if i >= half {
            let at = i - half;
            while queue.front().is_some_and(|f| f.0 + half < at) {
                queue.pop_front();
            }
            now = (now + (1.0 - now) * recover).min(queue.front().map_or(1.0, |f| f.1));
            lowest[at] = now;
        }
    }
    let mut total = 0f64;
    let mut out = Vec::with_capacity(n);
    let (mut from, mut to) = (0, 0);
    for i in 0..n {
        while to < (i + half + 1).min(n) {
            total += lowest[to] as f64;
            to += 1;
        }
        while from + half < i {
            total -= lowest[from] as f64;
            from += 1;
        }
        out.push((total / (to - from) as f64) as f32);
    }
    out
}
