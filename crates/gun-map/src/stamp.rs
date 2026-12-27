//! Tells whether a saved [`GunMap`](crate::GunMap) still fits the game.

use anyhow::{Context, Result};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Goes up whenever the map's data changes shape or meaning, so an old saved
/// map is not used.
pub const FORMAT: u32 = 3;

/// Changes when the map has to be read again. It only looks at sizes and
/// dates. The two sound files a pack replaces are left out: the map takes
/// nothing from them but the names of the files inside, which never change, and
/// installing a pack must not cost a new scan.
pub fn fingerprint(game: &Path) -> Result<String> {
    let mut files: Vec<PathBuf> =
        ["GTA5.exe", "x64/audio/audio_rel.rpf", "update/update.rpf", "x64w.rpf"].map(|f| game.join(f)).into();
    let packs = game.join("update/x64/dlcpacks");
    for pack in std::fs::read_dir(&packs).with_context(|| format!("could not read {}", packs.display()))? {
        files.extend(dlc_archives(&pack?.path())?);
    }
    files.sort();
    let mut text = String::new();
    for f in files {
        let info = f.metadata().with_context(|| format!("could not read {}", f.display()))?;
        let changed = info.modified()?.duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let name = f.strip_prefix(game).unwrap_or(&f).to_string_lossy().to_lowercase();
        writeln!(text, "{name} {} {changed}", info.len())?;
    }
    Ok(format!("{FORMAT}-{:016x}", hash(text.as_bytes())))
}

/// `dlc.rpf`, `dlc1.rpf` and so on, in order.
pub(crate) fn dlc_archives(folder: &Path) -> Result<Vec<PathBuf>> {
    let Ok(list) = std::fs::read_dir(folder) else {
        return Ok(vec![]);
    };
    let mut out = Vec::new();
    for e in list {
        let path = e?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        if name.starts_with("dlc") && name.ends_with(".rpf") {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}

/// FNV-1a. Unlike the standard library's hasher, it never changes.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x0100_0000_01B3))
}
