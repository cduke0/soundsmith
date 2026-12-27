//! The RPF7 archive, limited to what the sound archives use: one folder of
//! uncompressed files.

use crate::volume::{MOST_ENTRIES, MOST_NAME};
use crate::Keys;
use anyhow::{bail, ensure, Context, Result};
use rpf_archive::crypto::cipher::{decrypt_ng, get_ng_key_idx};
use std::path::Path;

const MAGIC: u32 = 0x5250_4637;
const ENC_NONE: u32 = 0;
const ENC_OPEN: u32 = 0x4E45_504F;
const ENC_NG: u32 = 0x0FEF_FFFF;
const BLOCK: usize = 512;
const FOLDER_MARK: u32 = 0x7FFF_FF00;

#[derive(Clone, Debug)]
pub struct ArchiveFile {
    pub name: String,
    pub data: Vec<u8>,
    entry: usize,
}

#[derive(Clone, Debug)]
pub struct Archive {
    /// File name including `.rpf`. The encryption key depends on it.
    pub name: String,
    entries: Vec<u8>,
    names: Vec<u8>,
    /// In the order they are stored.
    pub files: Vec<ArchiveFile>,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
fn u24_at(b: &[u8], at: usize) -> usize {
    b[at] as usize | (b[at + 1] as usize) << 8 | (b[at + 2] as usize) << 16
}

impl Archive {
    /// Whether the file list is encrypted the way Rockstar's own archives are.
    pub fn is_encrypted(raw: &[u8]) -> bool {
        raw.len() >= 16 && u32_at(raw, 0) == MAGIC && u32_at(raw, 12) == ENC_NG
    }

    pub fn open(path: &Path, keys: &Keys) -> Result<Self> {
        let raw = std::fs::read(path).with_context(|| format!("could not read {}", path.display()))?;
        let name = path.file_name().context("not a file")?.to_string_lossy();
        Self::parse(&raw, &name, keys).with_context(|| format!("could not open {}", path.display()))
    }

    pub fn parse(raw: &[u8], name: &str, keys: &Keys) -> Result<Self> {
        ensure!(raw.len() >= 16 && u32_at(raw, 0) == MAGIC, "not a GTA V archive");
        let entry_bytes = u32_at(raw, 4) as usize * 16;
        let name_bytes = u32_at(raw, 8) as usize;
        ensure!(entry_bytes >= 16 && 16 + entry_bytes + name_bytes <= raw.len(), "archive is cut short");
        ensure!(entry_bytes / 16 <= MOST_ENTRIES, "archive has an impossible file list");
        let mut entries = raw[16..16 + entry_bytes].to_vec();
        let mut names = raw[16 + entry_bytes..16 + entry_bytes + name_bytes].to_vec();
        match u32_at(raw, 12) {
            ENC_NONE | ENC_OPEN => {}
            ENC_NG => {
                let len = raw.len() as u32;
                entries = decrypt_ng(&entries, &keys.game, name, len);
                names = decrypt_ng(&names, &keys.game, name, len);
            }
            other => bail!("unknown archive encryption {other:#010X}"),
        }
        ensure!(u32_at(&entries, 4) == FOLDER_MARK, "archive header is unreadable (was the file renamed?)");

        let mut files = Vec::new();
        let mut total = 0;
        for (i, e) in entries.as_chunks::<16>().0.iter().enumerate().skip(1) {
            let start = u16::from_le_bytes([e[0], e[1]]) as usize;
            let text = names.get(start..).context("archive name table is broken")?;
            let end = text.iter().take(MOST_NAME + 1).position(|&b| b == 0).context("archive name table is broken")?;
            let name = String::from_utf8_lossy(&text[..end]).into_owned();
            ensure!(u32_at(e, 4) != FOLDER_MARK, "archives with folders ({name}) are not supported yet");
            ensure!(
                u24_at(e, 2) == 0 && e[7] & 0x80 == 0 && u32_at(e, 12) == 0,
                "{name} is stored in a way that is not supported yet"
            );
            let offset = u24_at(e, 5) * BLOCK;
            let data = raw
                .get(offset..offset + u32_at(e, 8) as usize)
                .with_context(|| format!("{name} runs past the end of the archive"))?;
            // Entries that share their contents could fill the memory.
            total += data.len();
            ensure!(total <= raw.len(), "archive has files on top of each other");
            files.push((offset, ArchiveFile { name, data: data.to_vec(), entry: i }));
        }
        files.sort_by_key(|f| f.0);
        Ok(Archive { name: name.to_string(), entries, names, files: files.into_iter().map(|f| f.1).collect() })
    }

    pub fn file(&self, name: &str) -> Option<&ArchiveFile> {
        self.files.iter().find(|f| f.name.eq_ignore_ascii_case(name))
    }

    pub fn file_mut(&mut self, name: &str) -> Option<&mut ArchiveFile> {
        self.files.iter_mut().find(|f| f.name.eq_ignore_ascii_case(name))
    }

    /// Writes the archive with NG encryption. The result only opens under
    /// [`Archive::name`], because the key depends on the name and size.
    pub fn write(&self, keys: &Keys) -> Result<Vec<u8>> {
        let header = 16 + self.entries.len() + self.names.len();
        let mut entries = self.entries.clone();
        let mut out = vec![0u8; header.div_ceil(BLOCK) * BLOCK];
        for f in &self.files {
            let block = out.len() / BLOCK;
            ensure!(block < 1 << 23, "archive would be over 4 GB");
            let e = &mut entries[f.entry * 16..f.entry * 16 + 16];
            e[5..8].copy_from_slice(&(block as u32).to_le_bytes()[..3]);
            e[8..12].copy_from_slice(&u32::try_from(f.data.len())?.to_le_bytes());
            out.extend(&f.data);
            out.resize(out.len().div_ceil(BLOCK) * BLOCK, 0);
        }
        let len = u32::try_from(out.len()).context("archive would be over 4 GB")?;
        let key = &keys.game.ng_keys[get_ng_key_idx(&self.name, len)];
        let mut names = self.names.clone();
        keys.ng.encrypt(&mut entries, key);
        keys.ng.encrypt(&mut names, key);

        out[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        out[4..8].copy_from_slice(&(entries.len() as u32 / 16).to_le_bytes());
        out[8..12].copy_from_slice(&(names.len() as u32).to_le_bytes());
        out[12..16].copy_from_slice(&ENC_NG.to_le_bytes());
        out[16..16 + entries.len()].copy_from_slice(&entries);
        out[16 + entries.len()..header].copy_from_slice(&names);
        Ok(out)
    }
}
