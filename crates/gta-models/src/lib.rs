//! Reads models, textures and animations out of the player's own game, for the
//! 3D scene of the Range. Nothing from the game is shipped or saved elsewhere.

mod clip;
mod corners;
mod drawable;
mod game;
mod guns;
mod keep;
mod library;
mod material;
mod pack;
mod ped;
mod resource;
mod scan;
mod texture;
pub mod wire;

pub use clip::{read_clips, read_clips_where, Clip, Tag, Track};
pub use game::Told;
pub use guns::{FirstPerson, GunLook, GunPart, Offset};
pub use library::{Library, NotInGame, Wish};
pub use scan::Index;
pub use wire::Packed;
