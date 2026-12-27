//! Rockstar's variant of XXTEA, used to encrypt whole `.awc` files.

const DELTA: u32 = 0x9E37_79B9;
const SALT: u32 = 0x7B3A_207F;

pub type AwcKey = [u32; 4];

fn mix(prev: u32, next: u32, sum: u32, index: usize, key: &AwcKey) -> u32 {
    let k = key[(index & 3) ^ ((sum >> 2) & 3) as usize];
    ((prev >> 5 ^ next << 2).wrapping_add(next >> 3 ^ prev << 4)) ^ ((sum ^ next).wrapping_add(k ^ prev ^ SALT))
}

fn rounds(words: usize) -> u32 {
    6 + (52 / words) as u32
}

fn to_words(data: &[u8]) -> Vec<u32> {
    data.as_chunks().0.iter().map(|c| u32::from_le_bytes(*c)).collect()
}

fn store(words: &[u32], data: &mut [u8]) {
    for (c, w) in data.as_chunks_mut().0.iter_mut().zip(words) {
        *c = w.to_le_bytes();
    }
}

/// Decrypts in place. Bytes after the last whole 32-bit word are left alone.
pub fn decrypt(data: &mut [u8], key: &AwcKey) {
    let mut w = to_words(data);
    let n = w.len();
    if n < 2 {
        return;
    }
    let mut next = w[0];
    for round in (1..=rounds(n)).rev() {
        let sum = DELTA.wrapping_mul(round);
        for i in (0..n).rev() {
            let prev = w[if i > 0 { i - 1 } else { n - 1 }];
            w[i] = w[i].wrapping_sub(mix(prev, next, sum, i, key));
            next = w[i];
        }
    }
    store(&w, data);
}

/// Encrypts in place: the exact inverse of [`decrypt`].
pub fn encrypt(data: &mut [u8], key: &AwcKey) {
    let mut w = to_words(data);
    let n = w.len();
    if n < 2 {
        return;
    }
    let mut prev = w[n - 1];
    for round in 1..=rounds(n) {
        let sum = DELTA.wrapping_mul(round);
        for i in 0..n {
            let next = w[(i + 1) % n];
            w[i] = w[i].wrapping_add(mix(prev, next, sum, i, key));
            prev = w[i];
        }
    }
    store(&w, data);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypt_reverses_decrypt() {
        let key = [1, 0xDEAD_BEEF, 77, u32::MAX];
        for len in [8usize, 12, 64, 1000, 1003] {
            let plain: Vec<u8> = (0..len).map(|i| (i * 31 % 251) as u8).collect();
            let mut d = plain.clone();
            encrypt(&mut d, &key);
            assert_ne!(d, plain);
            decrypt(&mut d, &key);
            assert_eq!(d, plain, "length {len}");
        }
    }
}
