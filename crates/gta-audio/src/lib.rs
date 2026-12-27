//! Reading and writing GTA V sound containers (`.awc`) and the sounds in them.

pub mod awc;
pub mod cipher;
pub mod sound;

pub use awc::{Awc, Format, Shape, Stream};
pub use cipher::AwcKey;
pub use sound::Sound;

/// Sound ids are the low 29 bits of the game's name hash.
pub const ID_MASK: u32 = 0x1FFF_FFFF;

/// The game's name hash (Jenkins one-at-a-time, lower case).
pub fn name_hash(name: &str) -> u32 {
    let mut h = 0u32;
    for b in name.bytes() {
        h = h.wrapping_add(b.to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// The id a named sound has inside an `.awc`.
pub fn sound_id(name: &str) -> u32 {
    name_hash(name) & ID_MASK
}

#[cfg(test)]
mod tests {
    #[test]
    fn hashes_match_the_game() {
        assert_eq!(super::name_hash("player"), 1_862_763_509);
        assert_eq!(super::name_hash("PLAYER"), 1_862_763_509);
    }
}
