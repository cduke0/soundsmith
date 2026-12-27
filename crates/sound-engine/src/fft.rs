//! A small fast Fourier transform, for the effects and measurements that work
//! on frequencies.

use std::f64::consts::TAU;

pub struct Fft {
    size: usize,
    /// Pairs of samples that trade places before the first stage.
    swaps: Vec<(u32, u32)>,
    /// Cosines and sines for every stage, one stage after the other.
    cos: Vec<f32>,
    sin: Vec<f32>,
}

impl Fft {
    /// `size` must be a power of two, and at least 4.
    pub fn new(size: usize) -> Self {
        assert!(size.is_power_of_two() && size >= 4);
        let (mut cos, mut sin) = (Vec::with_capacity(size), Vec::with_capacity(size));
        let mut half = 4;
        while half < size {
            for i in 0..half {
                let angle = -TAU * i as f64 / (half * 2) as f64;
                cos.push(angle.cos() as f32);
                sin.push(angle.sin() as f32);
            }
            half *= 2;
        }
        let shift = u32::BITS - size.trailing_zeros();
        let swaps = (0..size as u32).map(|i| (i, i.reverse_bits() >> shift)).filter(|(i, j)| i < j).collect();
        Fft { size, swaps, cos, sin }
    }

    /// Transforms in place. Swap `re` and `im` to go back; that result is
    /// `size` times too large.
    pub fn run(&self, re: &mut [f32], im: &mut [f32]) {
        let n = self.size;
        assert!(re.len() == n && im.len() == n);
        for &(i, j) in &self.swaps {
            re.swap(i as usize, j as usize);
            im.swap(i as usize, j as usize);
        }
        // The first two stages need no multiplying.
        for (r, i) in re.as_chunks_mut::<4>().0.iter_mut().zip(im.as_chunks_mut::<4>().0) {
            let (ar, ai, br, bi) = (r[0] + r[1], i[0] + i[1], r[0] - r[1], i[0] - i[1]);
            let (cr, ci, dr, di) = (r[2] + r[3], i[2] + i[3], r[2] - r[3], i[2] - i[3]);
            (r[0], r[1], r[2], r[3]) = (ar + cr, br + di, ar - cr, br - di);
            (i[0], i[1], i[2], i[3]) = (ai + ci, bi - dr, ai - ci, bi + dr);
        }
        let (mut half, mut used) = (4, 0);
        while half < n {
            let (cos, sin) = (&self.cos[used..][..half], &self.sin[used..][..half]);
            for (r, i) in re.chunks_exact_mut(half * 2).zip(im.chunks_exact_mut(half * 2)) {
                let (ar, br) = r.split_at_mut(half);
                let (ai, bi) = i.split_at_mut(half);
                join(ar, ai, br, bi, cos, sin);
            }
            used += half;
            half *= 2;
        }
    }
}

/// Joins two transforms into one of twice the size. On its own, so that the
/// compiler knows the parts do not overlap and works on several at once.
fn join(ar: &mut [f32], ai: &mut [f32], br: &mut [f32], bi: &mut [f32], cos: &[f32], sin: &[f32]) {
    let n = ar.len();
    let (ai, br, bi, cos, sin) = (&mut ai[..n], &mut br[..n], &mut bi[..n], &cos[..n], &sin[..n]);
    for k in 0..n {
        let re = br[k] * cos[k] - bi[k] * sin[k];
        let im = br[k] * sin[k] + bi[k] * cos[k];
        br[k] = ar[k] - re;
        bi[k] = ai[k] - im;
        ar[k] += re;
        ai[k] += im;
    }
}

/// Plays every sample of `input` as a copy of `reply` and adds them all up,
/// which is what a room does to a sound.
pub fn convolve(input: &[f32], reply: &[f32]) -> Vec<f32> {
    if input.is_empty() || reply.is_empty() {
        return vec![];
    }
    let size = (reply.len() * 2).next_power_of_two().max(1024);
    let step = size - reply.len() + 1;
    let fft = Fft::new(size);
    let (mut hr, mut hi) = (reply.to_vec(), vec![0.0; size]);
    hr.resize(size, 0.0);
    fft.run(&mut hr, &mut hi);

    let mut out = vec![0.0; input.len() + reply.len() - 1];
    // The transform works on pairs of numbers, so two blocks go through at once.
    for (n, blocks) in input.chunks(step * 2).enumerate() {
        let (first, second) = blocks.split_at(step.min(blocks.len()));
        let (mut re, mut im) = (first.to_vec(), second.to_vec());
        re.resize(size, 0.0);
        im.resize(size, 0.0);
        fft.run(&mut re, &mut im);
        for (((r, i), hr), hi) in re.iter_mut().zip(&mut im).zip(&hr).zip(&hi) {
            (*r, *i) = (*r * hr - *i * hi, *r * hi + *i * hr);
        }
        fft.run(&mut im, &mut re);
        for (part, from) in [(&re, n * 2 * step), (&im, (n * 2 + 1) * step)] {
            let from = from.min(out.len());
            for (o, s) in out[from..].iter_mut().zip(part) {
                *o += s / size as f32;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_slow_way_and_goes_back() {
        for size in [4, 8, 64, 256] {
            let x: Vec<f32> = (0..size).map(|i| ((i * i * 7 + 3) % 11) as f32 - 5.0).collect();
            let y: Vec<f32> = (0..size).map(|i| ((i * 5 + 1) % 7) as f32 - 3.0).collect();
            let (mut re, mut im) = (x.clone(), y.clone());
            let fft = Fft::new(size);
            fft.run(&mut re, &mut im);
            for k in 0..size {
                let (mut r, mut i) = (0.0, 0.0);
                for (n, (x, y)) in x.iter().zip(&y).enumerate() {
                    let (s, c) = (-TAU * (n * k) as f64 / size as f64).sin_cos();
                    r += *x as f64 * c - *y as f64 * s;
                    i += *x as f64 * s + *y as f64 * c;
                }
                assert!((re[k] as f64 - r).abs() < 0.01 && (im[k] as f64 - i).abs() < 0.01, "{size} {k}");
            }
            fft.run(&mut im, &mut re);
            assert!(re.iter().zip(&x).all(|(a, b)| (a / size as f32 - b).abs() < 1e-4));
        }
    }

    #[test]
    fn convolve_matches_the_slow_way() {
        let input: Vec<f32> = (0..5000).map(|i| ((i * 37) % 101) as f32 / 50.0 - 1.0).collect();
        let reply: Vec<f32> = (0..700).map(|i| ((i * 13) % 17) as f32 / 170.0).collect();
        let fast = convolve(&input, &reply);
        assert_eq!(fast.len(), input.len() + reply.len() - 1);
        for at in [0, 1, 699, 1300, 1349, 2700, 4999, 5698] {
            let slow: f32 =
                (0..reply.len()).filter(|j| *j <= at && at - j < input.len()).map(|j| input[at - j] * reply[j]).sum();
            assert!((fast[at] - slow).abs() < 1e-3, "{at}: {} {slow}", fast[at]);
        }
    }
}
