//! Small helpers for files, names and ids.

use anyhow::{Context, Result};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::cmp::Ordering;
use std::fs::Metadata;
use std::hash::{BuildHasher, Hasher};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Finished game files are far larger than this, and can be made again.
const WORTH_WAITING: usize = 8 << 20;
/// Longest name given to a file. Windows still limits whole paths to 260.
const MAX_NAME: usize = 80;

/// Writes beside the file, then swaps, so a crash cannot leave half a file.
pub fn write(path: &Path, data: &[u8]) -> Result<()> {
    // Without waiting for the disk, a power cut could leave a file full of
    // zeros. On a slow disk that takes seconds for a large file.
    write_and_wait(path, data, data.len() < WORTH_WAITING)
}

/// For what the app can work out again. Losing it only costs time, so nobody
/// has to know or wait.
pub fn write_cache(path: &Path, value: &impl Serialize) {
    if let Ok(data) = serde_json::to_vec(value) {
        let _ = write_and_wait(path, &data, false);
    }
}

fn write_and_wait(path: &Path, data: &[u8], wait: bool) -> Result<()> {
    let named = || format!("could not save {}", path.display());
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(named)?;
    }
    // Two saves at once must not share the unfinished file.
    let mut part = path.as_os_str().to_owned();
    part.push(format!(".{}.part", token(6)));
    let written = std::fs::File::create(&part)
        .and_then(|mut f| f.write_all(data).and_then(|_| if wait { f.sync_all() } else { Ok(()) }))
        .and_then(|_| std::fs::rename(&part, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written.with_context(named)
}

pub fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    write(path, serde_json::to_string_pretty(value)?.as_bytes())
}

/// `None` when there is no such file.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("could not read {}", path.display())),
    };
    // Some editors put an invisible mark at the start.
    let parsed = serde_json::from_str(text.trim_start_matches('\u{feff}'));
    parsed.map(Some).with_context(|| format!("{} is damaged", path.display()))
}

/// Reads a file. Virus scanners and programs that make copies hold on to files
/// for a moment, so it tries a few times.
pub fn read_patiently(path: &Path) -> std::io::Result<Vec<u8>> {
    const TRIES: u32 = 5;
    for _ in 1..TRIES {
        match std::fs::read(path) {
            Err(e) if e.kind() != ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(60)),
            done => return done,
        }
    }
    std::fs::read(path)
}

/// The player's own choices, and the file they are in. Nothing in that file is
/// lost for good: a damaged one is put aside, and one that cannot be read right
/// now is not replaced.
pub struct Kept<T> {
    path: PathBuf,
    now: T,
    /// Whether `now` is what the file says.
    read: bool,
}

impl<T: DeserializeOwned + Serialize + Default + Clone + PartialEq> Kept<T> {
    pub fn new(path: PathBuf) -> Self {
        let mut kept = Kept { path, now: T::default(), read: false };
        // If it does not work now, it is tried again before anything is saved.
        let _ = kept.read();
        kept
    }

    pub fn now(&self) -> &T {
        &self.now
    }

    fn read(&mut self) -> Result<()> {
        let path = &self.path;
        self.now = match read_patiently(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => T::default(),
            Err(e) => return Err(e).with_context(|| format!("could not read {}", path.display())),
            // Some editors put an invisible mark at the start.
            Ok(data) => match serde_json::from_slice(data.strip_prefix("\u{feff}".as_bytes()).unwrap_or(&data)) {
                Ok(value) => value,
                Err(_) => {
                    let name = path.file_stem().unwrap_or_default().to_string_lossy();
                    std::fs::rename(path, path.with_file_name(format!("{name}.damaged-{}.json", now())))
                        .with_context(|| format!("{} is damaged, and could not be put aside", path.display()))?;
                    T::default()
                }
            },
        };
        self.read = true;
        Ok(())
    }

    /// Changes them and saves the file. If that fails, nothing is changed.
    pub fn change(&mut self, change: impl FnOnce(&mut T)) -> Result<()> {
        if !self.read {
            self.read().context("your changes were not saved")?;
        }
        let mut new = self.now.clone();
        change(&mut new);
        if new != self.now {
            write_json(&self.path, &new)?;
            self.now = new;
        }
        Ok(())
    }
}

/// Changes whenever a file does.
pub fn stamp(meta: &Metadata) -> String {
    format!("{}-{}", meta.len(), millis(meta.modified().unwrap_or(UNIX_EPOCH)))
}

pub fn stamp_of(path: &Path) -> Option<String> {
    std::fs::metadata(path).ok().map(|m| stamp(&m))
}

/// Milliseconds since 1970.
pub fn millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_millis() as u64
}

pub fn now() -> u64 {
    millis(SystemTime::now())
}

/// Changes with the program, so saved results of older code are not trusted.
/// While developing, every build counts as a new version.
pub fn program_stamp() -> String {
    let version = env!("CARGO_PKG_VERSION").to_string();
    let exe = std::env::current_exe().ok().filter(|_| cfg!(debug_assertions));
    exe.and_then(|e| stamp_of(&e)).map_or(version.clone(), |s| format!("{version}-{s}"))
}

/// FNV-1a. Kept in files, so it has to stay the same between versions.
pub fn hash(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// Random letters and digits.
pub fn token(len: usize) -> String {
    const ALPHABET: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";
    // Every `RandomState` starts from fresh random keys.
    let mut bits = std::collections::hash_map::RandomState::new().build_hasher().finish();
    (0..len.min(12))
        .map(|_| {
            let c = ALPHABET[(bits % 32) as usize] as char;
            bits /= 32;
            c
        })
        .collect()
}

/// Makes a name safe for a file or folder.
pub fn safe_name(name: &str) -> String {
    let short: String = name.trim().chars().take(MAX_NAME).collect();
    allowed_name(&short)
}

/// The same without making it shorter. An ending or a number can make a name
/// longer than what `safe_name` gives.
pub fn allowed_name(name: &str) -> String {
    let safe: String =
        name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let safe = safe.trim();
    let safe = safe.trim_end_matches(['.', ' ']);
    // Windows keeps these for devices, with any ending.
    let stem = safe.split('.').next().unwrap_or_default().to_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    match safe {
        "" => "sound".into(),
        s if device => format!("_{s}"),
        s => s.into(),
    }
}

/// `Name`, or `Name 2`, `Name 3` and so on when it is taken.
pub fn free_name(name: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let numbered = (2..).map(|n| format!("{name} {n}"));
    std::iter::once(name.to_string()).chain(numbered).find(|n| !taken(n)).unwrap_or_default()
}

/// The end of a file name, in lower case, without the dot.
pub fn ending(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

pub fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// What is in a folder, `step 2` before `step 10`. Empty if it cannot be read.
pub fn list(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|i| i.path()).collect();
    all.sort_by(|a, b| natural(&file_name(a), &file_name(b)));
    all
}

/// Orders names the way people do: `step 2` before `Step 10`.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (x, y) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (x.as_str(), y.as_str());
    loop {
        let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (n, m) = (digits(x), digits(y));
        if n > 0 && m > 0 {
            let (p, q) = (x[..n].trim_start_matches('0'), y[..m].trim_start_matches('0'));
            match p.len().cmp(&q.len()).then_with(|| p.cmp(q)) {
                Ordering::Equal => (x, y) = (&x[n..], &y[m..]),
                other => return other,
            }
            continue;
        }
        let (mut p, mut q) = (x.chars(), y.chars());
        match (p.next(), q.next()) {
            (Some(c), Some(d)) if c == d => (x, y) = (p.as_str(), q.as_str()),
            // The same but for capitals or zeros: still keep a fixed order.
            (None, None) => return a.cmp(b),
            (c, d) => return c.cmp(&d),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_safe() {
        for (name, want) in [
            ("Coin", "Coin"),
            (" a:b/c? ", "a_b_c_"),
            ("..", "sound"),
            ("", "sound"),
            ("dots...", "dots"),
            ("con", "_con"),
            ("NUL.wav", "_NUL.wav"),
            ("com1", "_com1"),
            ("comet", "comet"),
        ] {
            assert_eq!(safe_name(name), want, "{name}");
        }
        assert_eq!(safe_name(&"x".repeat(500)).len(), MAX_NAME);
    }

    #[test]
    fn numbers_sort_like_people_do() {
        let mut names = ["step 10", "Step 2", "step 1", "boom", "step 02b", "Step"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["boom", "Step", "step 1", "Step 2", "step 02b", "step 10"]);
    }

    #[test]
    fn taken_names_are_numbered() {
        assert_eq!(free_name("a", &|n| n == "a" || n == "a 2"), "a 3");
        assert_eq!(free_name("a", &|_| false), "a");
    }

    #[test]
    fn writes_whole_files_and_cleans_up() {
        let dir = std::env::temp_dir().join(format!("soundsmith-files-{}", token(8)));
        write(&dir.join("a/b.json"), b"[1]").unwrap();
        write(&dir.join("a/b.json"), b"[2]").unwrap();
        assert_eq!(read_json::<Vec<u8>>(&dir.join("a/b.json")).unwrap(), Some(vec![2]));
        assert_eq!(read_json::<Vec<u8>>(&dir.join("a/c.json")).unwrap(), None);
        // A folder is in the way, so the swap fails.
        std::fs::create_dir_all(dir.join("a/folder/x")).unwrap();
        assert!(write(&dir.join("a/folder"), b"1").is_err());
        assert_eq!(list(&dir.join("a")).len(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tokens_differ() {
        assert_ne!(token(8), token(8));
        assert_eq!(token(6).len(), 6);
    }
}
