//! Encryption keys, read from the user's own `GTA5.exe`. None are bundled.

use crate::ng::NgEncryptor;
use anyhow::{Context, Result};
use rpf_archive::GtaKeys;
use sha1::{Digest, Sha1};
use std::path::Path;
use std::sync::Arc;

/// SHA-1 of the 16-byte key that encrypts `.awc` files.
const AWC_KEY_SHA1: [u8; 20] = include!("awc_key_sha1.in");

/// Cheap to clone: the tables are shared.
#[derive(Clone)]
pub struct Keys {
    pub(crate) game: Arc<GtaKeys>,
    pub(crate) ng: Arc<NgEncryptor>,
    pub awc: [u32; 4],
}

impl Keys {
    pub fn from_exe(exe: &Path) -> Result<Self> {
        let named = || format!("could not read the game keys from {}", exe.display());
        // Both searches hash the whole program bit by bit, so they run side by side.
        let (game, awc) = std::thread::scope(|scope| {
            let game = scope.spawn(|| GtaKeys::extract_from_exe(exe, None));
            let awc = std::fs::read(exe).map(|bytes| find_awc_key(&bytes));
            (game.join().expect("the key search does not panic"), awc)
        });
        let game = game.with_context(named)?;
        let ng = NgEncryptor::derive(&game.ng_decrypt_tables)?;
        let awc = awc.with_context(named)?.context("could not find the sound key in GTA5.exe")?;
        Ok(Keys { game: Arc::new(game), ng: Arc::new(ng), awc })
    }

    /// For tests with archives that are not encrypted.
    #[cfg(test)]
    pub(crate) fn none() -> Self {
        let game = GtaKeys { aes_key: [0; 32], ng_keys: vec![], ng_decrypt_tables: Box::new([[[0; 256]; 16]; 17]) };
        Keys { game: Arc::new(game), ng: Arc::new(NgEncryptor::none()), awc: [0; 4] }
    }
}

fn find_awc_key(exe: &[u8]) -> Option<[u32; 4]> {
    const STEP: usize = 4;
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let places = exe.len().saturating_sub(15).div_ceil(STEP);
    let share = places.div_ceil(threads).max(1);
    let found = |i: &usize| Sha1::digest(&exe[*i..*i + 16])[..] == AWC_KEY_SHA1;
    let at = std::thread::scope(|scope| {
        let parts: Vec<_> = (0..places)
            .step_by(share)
            .map(|from| scope.spawn(move || (from..(from + share).min(places)).map(|n| n * STEP).find(found)))
            .collect();
        parts.into_iter().filter_map(|p| p.join().ok().flatten()).next()
    })?;
    let word = |n: usize| u32::from_le_bytes(exe[at + n * 4..at + n * 4 + 4].try_into().unwrap());
    Some([word(0), word(1), word(2), word(3)])
}
