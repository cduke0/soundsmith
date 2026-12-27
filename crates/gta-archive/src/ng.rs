//! "NG" encryption.
//!
//! The game only ships the decryption tables. Each round turns four bytes into
//! one word by XOR-ing four table lookups, and that step is linear over bits.
//! So for every input byte there are eight bit masks that cancel out the other
//! three lookups, which lets us read the byte back from the word.

use anyhow::{ensure, Result};

type Tables = [[[u32; 256]; 16]; 17];

const ROUNDS: usize = 17;
const GROUPS_A: [[usize; 4]; 4] = [[0, 1, 2, 3], [4, 5, 6, 7], [8, 9, 10, 11], [12, 13, 14, 15]];
const GROUPS_B: [[usize; 4]; 4] = [[0, 7, 10, 13], [1, 4, 11, 14], [2, 5, 8, 15], [3, 6, 9, 12]];

fn groups(round: usize) -> &'static [[usize; 4]; 4] {
    if round < 2 || round == 16 {
        &GROUPS_A
    } else {
        &GROUPS_B
    }
}

struct Inverse {
    masks: [u32; 8],
    byte: [u8; 256],
}

pub(crate) struct NgEncryptor {
    inverse: Vec<Inverse>,
}

fn project(masks: &[u32; 8], word: u32) -> usize {
    masks.iter().enumerate().fold(0, |acc, (i, m)| acc | ((m & word).count_ones() as usize & 1) << i)
}

/// All masks whose overlap with every vector has even parity.
fn cancelling_masks(vectors: &[u32]) -> Vec<u32> {
    let mut pivot = [0u32; 32];
    for &start in vectors {
        let mut v = start;
        for b in (0..32).rev() {
            if v >> b & 1 == 0 {
                continue;
            }
            if pivot[b] == 0 {
                pivot[b] = v;
                break;
            }
            v ^= pivot[b];
        }
    }
    for b in 0..32 {
        if pivot[b] == 0 {
            continue;
        }
        for c in 0..32 {
            if c != b && pivot[c] >> b & 1 != 0 {
                pivot[c] ^= pivot[b];
            }
        }
    }
    (0..32)
        .filter(|&free| pivot[free] == 0)
        .map(|free| (0..32).fold(1u32 << free, |mask, b| if pivot[b] >> free & 1 != 0 { mask | 1 << b } else { mask }))
        .collect()
}

impl NgEncryptor {
    #[cfg(test)]
    pub fn none() -> Self {
        NgEncryptor { inverse: vec![] }
    }

    pub fn derive(tables: &Tables) -> Result<Self> {
        let mut slots: Vec<Option<Inverse>> = (0..ROUNDS * 16).map(|_| None).collect();
        for (round, table) in tables.iter().enumerate() {
            for group in groups(round) {
                for &j in group {
                    let mut others = Vec::with_capacity(3 * 255);
                    let mut base = 0;
                    for &i in group.iter().filter(|&&i| i != j) {
                        base ^= table[i][0];
                        others.extend(table[i][1..].iter().map(|v| v ^ table[i][0]));
                    }
                    let masks = cancelling_masks(&others);
                    ensure!(masks.len() == 8, "the game's encryption tables look different");
                    let masks: [u32; 8] = masks.try_into().unwrap();
                    let mut byte = [0u8; 256];
                    let mut seen = [false; 256];
                    for (x, v) in table[j].iter().enumerate() {
                        let p = project(&masks, v ^ base);
                        ensure!(!seen[p], "the game's encryption tables cannot be reversed");
                        seen[p] = true;
                        byte[p] = x as u8;
                    }
                    slots[round * 16 + j] = Some(Inverse { masks, byte });
                }
            }
        }
        Ok(NgEncryptor { inverse: slots.into_iter().flatten().collect() })
    }

    /// Encrypts whole 16-byte blocks; any shorter tail is left as it is.
    pub fn encrypt(&self, data: &mut [u8], key: &[u8]) {
        let key: Vec<u32> = key.as_chunks().0.iter().map(|c| u32::from_le_bytes(*c)).collect();
        for block in data.as_chunks_mut::<16>().0 {
            let mut state = *block;
            for round in (0..ROUNDS).rev() {
                let mut before = [0u8; 16];
                for (w, group) in groups(round).iter().enumerate() {
                    let word = u32::from_le_bytes(state[w * 4..w * 4 + 4].try_into().unwrap()) ^ key[round * 4 + w];
                    for &j in group {
                        let inv = &self.inverse[round * 16 + j];
                        before[j] = inv.byte[project(&inv.masks, word)];
                    }
                }
                state = before;
            }
            block.copy_from_slice(&state);
        }
    }
}
