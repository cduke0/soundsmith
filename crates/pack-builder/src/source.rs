//! Turns sound ids into audio. See [`crate::spec::Source`] for the kinds of id.

use crate::cache::Cache;
use crate::originals::Originals;
use crate::spec::Source;
use anyhow::{bail, ensure, Context, Result};
use gta_archive::Keys;
use gun_map::SoundRef;
use sound_engine::{Clip, Edit};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// How much loaded sound is kept: about 17 minutes at 48 kHz. Finished sounds
/// get the same again.
const MOST_BYTES: usize = 200 << 20;
const MOST_LAYERS: usize = 24;
/// The longest sound a pack may have, in seconds. The game's own go up to 16,
/// and most files have room for one or two.
const LONGEST: f32 = 60.0;
/// The same for sounds that are only played in the app, and for the layers of
/// one sound together. No file that opens is longer.
const LONGEST_HEARD: f32 = 30.0 * 60.0;

/// Where `game:` sounds are read from.
#[derive(Clone)]
pub struct GameSounds {
    /// A folder with the original archives.
    pub originals: PathBuf,
    pub keys: Arc<Keys>,
}

/// Loads each sound once, however often it is used. Shared between threads.
/// Keep one for as long as the app runs: it also keeps the game's original
/// sound files open, which makes [`crate::measure`] and [`crate::Audition`] quick.
pub struct Sources {
    mine: PathBuf,
    game: Mutex<Option<GameSounds>>,
    extras: Mutex<Vec<(String, Arc<Extra>)>>,
    clips: Mutex<Cache<Arc<Clip>>>,
    finished: Mutex<Cache<Arc<Clip>>>,
    /// Held while a long file is open. Sounds are made side by side, and a few
    /// of those at once would fill the memory.
    long: Mutex<()>,
    originals: Mutex<Option<Arc<Originals>>>,
    /// Sounds ready to be mixed in a preview, see [`crate::Audition`].
    pub(crate) voices: Voices,
}

pub(crate) type Voices = Arc<Mutex<Cache<Arc<Clip>>>>;

/// Loads the sounds whose id starts with a prefix the app added.
pub type Extra = Box<dyn Fn(&str) -> Result<Clip> + Send + Sync>;

/// What an id turned out to be.
enum Place {
    File(PathBuf),
    Builtin,
    Popular,
    Forge,
    Game,
    Extra(Arc<Extra>, usize),
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Sources {
    /// `mine` is the folder behind `my:` ids.
    pub fn new(mine: &Path) -> Self {
        Sources {
            mine: mine.to_path_buf(),
            game: Mutex::default(),
            extras: Mutex::default(),
            clips: Mutex::new(Cache::new(MOST_BYTES)),
            finished: Mutex::new(Cache::new(MOST_BYTES)),
            long: Mutex::default(),
            originals: Mutex::default(),
            voices: Arc::new(Mutex::new(Cache::new(MOST_BYTES / 2))),
        }
    }

    /// Makes `game:` ids work.
    pub fn set_game(&self, game: GameSounds) {
        *lock(&self.game) = Some(game);
        *lock(&self.originals) = None;
        lock(&self.voices).retain(|_| false);
        self.forget_where(|key| key.contains("game:"));
    }

    /// Hands ids that start with `prefix` to `load`, without the prefix.
    /// Replaces an earlier one with the same prefix.
    pub fn serve(&self, prefix: &str, load: Extra) {
        let mut extras = lock(&self.extras);
        extras.retain(|(p, _)| p != prefix);
        extras.push((prefix.to_string(), Arc::new(load)));
        // The longest prefix that fits is the right one.
        extras.sort_by_key(|(p, _)| std::cmp::Reverse(p.len()));
        drop(extras);
        self.forget_where(|key| key.contains(prefix));
    }

    /// Forgets loaded files, for when they may have changed. Not needed for
    /// files that were edited: a new size or time already counts as a new sound.
    pub fn forget(&self) {
        self.forget_where(|_| true);
    }

    fn forget_where(&self, gone: impl Fn(&str) -> bool) {
        for cache in [&self.clips, &self.finished] {
            lock(cache).retain(|key| !gone(key));
        }
    }

    /// The original game files in `folder`, kept open between calls.
    pub fn originals(&self, folder: &Path, keys: &Keys) -> Result<Arc<Originals>> {
        let mut kept = lock(&self.originals);
        if let Some(open) = kept.as_ref().filter(|o| o.is_current(folder)) {
            return Ok(open.clone());
        }
        let open = Arc::new(Originals::open(folder, keys)?);
        *kept = Some(open.clone());
        Ok(open)
    }

    fn place(&self, id: &str, folder: &Path) -> Result<Place> {
        if let Some((prefix, load)) = lock(&self.extras).iter().find(|(p, _)| id.starts_with(p.as_str())) {
            return Ok(Place::Extra(load.clone(), prefix.len()));
        }
        // One letter before a colon is a drive.
        let kind = id.split_once(':').map(|(k, _)| k);
        match kind.filter(|k| k.len() > 1 && k.bytes().all(|b| b.is_ascii_alphanumeric())) {
            None => Ok(Place::File(folder.join(id))),
            Some("my") => Ok(Place::File(inside(&self.mine, &id[3..])?)),
            Some("builtin") => Ok(Place::Builtin),
            Some("popular") => Ok(Place::Popular),
            Some("forge") => Ok(Place::Forge),
            Some("game") => Ok(Place::Game),
            Some("pack") => bail!("the pack this sound is from is not open any more"),
            Some(other) => bail!("\"{other}:\" is not a kind of sound the app knows"),
        }
    }

    /// The file behind an id, when it is one.
    pub(crate) fn file(&self, id: &str, folder: &Path) -> Result<Option<PathBuf>> {
        Ok(match self.place(id, folder)? {
            Place::File(path) => Some(path),
            _ => None,
        })
    }

    /// Different for every sound, and for every version of a file.
    fn key(&self, id: &str, folder: &Path) -> Result<String> {
        let Place::File(path) = self.place(id, folder)? else { return Ok(id.to_string()) };
        let meta = path.metadata().ok();
        let time = meta.as_ref().and_then(|m| m.modified().ok());
        Ok(format!("{}|{:?}|{time:?}", path.display(), meta.map(|m| m.len())))
    }

    /// The untouched sound. `folder` is what relative paths start from.
    pub fn clip(&self, id: &str, folder: &Path) -> Result<Arc<Clip>> {
        let key = self.key(id, folder)?;
        if let Some(clip) = lock(&self.clips).get(&key) {
            return Ok(clip);
        }
        let clip = Arc::new(match self.place(id, folder)? {
            Place::File(path) => sound_engine::load(&path)?,
            Place::Builtin => builtin(&id["builtin:".len()..])?,
            Place::Popular => popular_sounds::load(&id["popular:".len()..])?,
            Place::Forge => {
                let recipe = serde_json::from_str(&id["forge:".len()..]).context("a sound recipe cannot be read")?;
                sound_forge::render(&recipe)?
            }
            Place::Game => self.game_sound(&id["game:".len()..])?,
            Place::Extra(load, prefix) => load(&id[prefix..])?,
        });
        lock(&self.clips).put(key, clip.clone(), clip.samples.len() * size_of::<f32>());
        Ok(clip)
    }

    fn game_sound(&self, id: &str) -> Result<Clip> {
        let game = lock(&self.game).clone().context("this sound is from the game. Choose your GTA V folder first")?;
        let sound = game_id(id).with_context(|| format!("\"game:{id}\" is not a sound in the game"))?;
        let originals = self.originals(&game.originals, &game.keys)?;
        Ok(originals.sound(&sound, &game.keys)?.0)
    }

    /// The sound with its edits and layers, for playing it in the app.
    pub fn finished(&self, source: &Source, folder: &Path) -> Result<Clip> {
        Ok((*self.finished_shared(source, folder)?).clone())
    }

    fn finished_key(&self, source: &Source, folder: &Path) -> Result<String> {
        let mut key = serde_json::to_string(source)?;
        for id in source.ids() {
            key += "\n";
            key += &self.key(id, folder)?;
        }
        Ok(key)
    }

    /// Whether the finished sound was made before.
    pub(crate) fn ready(&self, source: &Source, folder: &Path) -> bool {
        self.finished_key(source, folder).is_ok_and(|key| lock(&self.finished).get(&key).is_some())
    }

    /// The same as [`Sources::finished`] without a copy.
    fn finished_shared(&self, source: &Source, folder: &Path) -> Result<Arc<Clip>> {
        self.make(source, folder, LONGEST_HEARD)
    }

    /// The same for a sound that goes in the game. Refuses one that is far too
    /// long, before it is made where possible.
    pub(crate) fn for_pack(&self, source: &Source, folder: &Path) -> Result<Arc<Clip>> {
        let clip = self.make(source, folder, LONGEST)?;
        let seconds = clip.samples.len() as f32 / clip.rate.max(1) as f32;
        // A room makes a sound a little longer.
        ensure_short(seconds, LONGEST + 5.0)?;
        Ok(clip)
    }

    /// `longest` is in seconds.
    fn make(&self, source: &Source, folder: &Path, longest: f32) -> Result<Arc<Clip>> {
        let key = self.finished_key(source, folder)?;
        if let Some(clip) = lock(&self.finished).get(&key) {
            return Ok(clip);
        }
        let _alone = self.is_long(source, folder).then(|| lock(&self.long));
        let mut together = 0.0;
        let mut one = |id: &str, edit: &Edit| -> Result<Clip> {
            let clip = self.clip(id, folder)?;
            let seconds = edit.seconds(&clip);
            together += seconds;
            ensure_short(seconds, longest)
                .and_then(|()| ensure_short(together, LONGEST_HEARD))
                .and_then(|()| edit.apply(&clip))
                .with_context(|| name(id))
        };
        let clip = Arc::new(match source {
            Source::File(id) => one(id, &Edit::default())?,
            Source::Edited { file, edit } => one(file, edit)?,
            Source::Layered { layers, edit } => {
                ensure!(!layers.is_empty(), "a sound made of layers has none");
                ensure!(layers.len() <= MOST_LAYERS, "a sound can have at most {MOST_LAYERS} layers");
                let parts = layers.iter().map(|l| Ok((one(&l.file, &l.edit)?, l.at))).collect::<Result<Vec<_>>>()?;
                let mixed = sound_engine::mix(&parts)?;
                ensure_short(edit.seconds(&mixed), longest)?;
                edit.apply(&mixed)?
            }
        });
        lock(&self.finished).put(key, clip.clone(), clip.samples.len() * size_of::<f32>());
        Ok(clip)
    }

    /// Whether the files of a sound are longer than a sound for the game can be.
    fn is_long(&self, source: &Source, folder: &Path) -> bool {
        let files = source.ids().filter_map(|id| self.file(id, folder).ok().flatten());
        // One that does not say how long it is could be anything.
        files.map(|f| sound_engine::length(&f).unwrap_or(f64::MAX)).sum::<f64>() > LONGEST as f64
    }
}

fn ensure_short(seconds: f32, longest: f32) -> Result<()> {
    let long = |seconds: f32| {
        if seconds < 120.0 {
            format!("{seconds:.0} seconds")
        } else {
            format!("{:.0} minutes", seconds / 60.0)
        }
    };
    ensure!(
        seconds <= longest,
        "it is {} long, and the game only has room for a few seconds. Trim it to {} or less",
        long(seconds),
        long(LONGEST)
    );
    Ok(())
}

/// For messages: the last part of an id.
fn name(id: &str) -> String {
    if id.starts_with("forge:") {
        return "a sound made in the forge".into();
    }
    id.rsplit(['/', '\\']).next().unwrap_or(id).to_string()
}

/// Joins a path that must stay inside a folder.
pub(crate) fn inside(folder: &Path, path: &str) -> Result<PathBuf> {
    let parts: Vec<_> = Path::new(path).components().collect();
    let plain = parts.iter().all(|p| matches!(p, Component::Normal(_)));
    // A colon could name a drive, or a hidden part of a file.
    ensure!(plain && !parts.is_empty() && !path.contains(':'), "\"{path}\" is not a sound in your library");
    Ok(folder.join(path))
}

/// `guns/Name`, or `footsteps/Name/2` for the second take of a set.
fn builtin(id: &str) -> Result<Clip> {
    let find = |id: &str| {
        let (kind, name) = id.split_once('/')?;
        sound_forge::builtins().iter().find(|b| b.kind.key() == kind && b.name.eq_ignore_ascii_case(name))
    };
    let missing = || format!("there is no built-in sound called \"{id}\"");
    let (sound, take) = match find(id) {
        Some(sound) => (sound, 1),
        None => {
            let (set, take) = id.rsplit_once('/').with_context(missing)?;
            (find(set).with_context(missing)?, take.parse::<usize>().ok().with_context(missing)?)
        }
    };
    sound_forge::render(take.checked_sub(1).and_then(|i| sound.takes.get(i)).with_context(missing)?)
}

/// `resident/weapons/108FBF4A`.
fn game_id(id: &str) -> Option<SoundRef> {
    let (file, id) = id.rsplit_once('/')?;
    Some(SoundRef { file: file.to_lowercase(), id: u32::from_str_radix(id.trim_start_matches("0x"), 16).ok()? })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::Layer;
    use gta_audio::Sound;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("soundsmith-{name}-{}", std::process::id()));
            std::fs::create_dir_all(path.join("mine/guns")).unwrap();
            Folder(path)
        }
        fn wav(&self, path: &str, value: i16, samples: usize) {
            let sound = Sound { rate: 48_000, samples: vec![value; samples] };
            std::fs::write(self.0.join(path), sound.to_wav()).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn finds_files_and_notices_changes() {
        let f = Folder::new("source-files");
        f.wav("a.wav", 1000, 100);
        f.wav("mine/guns/b.wav", 2000, 200);
        let s = Sources::new(&f.0.join("mine"));
        assert_eq!(s.clip("a.wav", &f.0).unwrap().samples.len(), 100);
        assert_eq!(s.clip(&f.0.join("a.wav").to_string_lossy(), Path::new("nowhere")).unwrap().samples.len(), 100);
        assert_eq!(s.clip("my:guns/b.wav", Path::new("")).unwrap().samples.len(), 200);
        f.wav("a.wav", 1000, 300);
        assert_eq!(s.clip("a.wav", &f.0).unwrap().samples.len(), 300);
        assert!(s.clip("missing.wav", &f.0).is_err());
    }

    #[test]
    fn my_sounds_stay_in_their_folder() {
        let f = Folder::new("source-mine");
        f.wav("secret.wav", 1, 10);
        let s = Sources::new(&f.0.join("mine"));
        let whole = format!("my:{}", f.0.join("secret.wav").display());
        for id in [
            "my:../secret.wav",
            "my:guns/../../secret.wav",
            r"my:..\secret.wav",
            "my:/secret.wav",
            "my:",
            &whole,
            "my:guns/b.wav:hidden",
            r"my:\\server\share\a.wav",
            "my:./../secret.wav",
        ] {
            let e = s.clip(id, &f.0).unwrap_err().to_string();
            assert!(e.contains("not a sound in your library"), "{id}: {e}");
        }
    }

    #[test]
    fn hands_ids_to_the_app_and_loads_them_once() {
        static LOADED: AtomicUsize = AtomicUsize::new(0);
        let s = Sources::new(Path::new(""));
        assert!(s.clip("pack:7/1", Path::new("")).unwrap_err().to_string().contains("not open any more"));
        assert!(s.clip("ftp:a", Path::new("")).unwrap_err().to_string().contains("not a kind of sound"));
        assert!(s.clip("game:resident/weapons/1", Path::new("")).is_err());
        let serve = |level: f32| -> Extra {
            Box::new(move |id| {
                LOADED.fetch_add(1, Ordering::Relaxed);
                Ok(Clip { rate: 48_000, samples: vec![level; id.parse()?] })
            })
        };
        s.serve("pack:7/", serve(0.1));
        s.serve("pack:", serve(0.9));
        for _ in 0..3 {
            assert_eq!(s.clip("pack:7/5", Path::new("")).unwrap().samples, [0.1; 5]);
        }
        assert_eq!(LOADED.load(Ordering::Relaxed), 1);
        // A new one with the same prefix must not leave old sounds behind.
        s.serve("pack:7/", serve(0.2));
        assert_eq!(s.clip("pack:7/5", Path::new("")).unwrap().samples, [0.2; 5]);
    }

    #[test]
    fn mixes_layers_and_applies_both_edits() {
        let s = Sources::new(Path::new(""));
        s.serve("t:", Box::new(|v| Ok(Clip { rate: 1000, samples: vec![v.parse()?; 100] })));
        s.serve("test:", Box::new(|v| Ok(Clip { rate: 1000, samples: vec![v.parse()?; 100] })));
        let layer = |v: &str, at| Layer { file: format!("test:{v}"), edit: Edit::default(), at };
        let half = Edit { volume_db: -6.0206, ..Default::default() };
        let mut layers = vec![layer("0.2", 0.0), layer("0.4", 0.05)];
        layers[1].edit = half.clone();
        let clip = s.finished(&Source::Layered { layers, edit: half }, Path::new("")).unwrap();
        assert_eq!(clip.samples.len(), 150);
        for (i, want) in [(10, 0.1), (75, 0.2), (140, 0.1)] {
            assert!((clip.samples[i] - want).abs() < 1e-3, "{i}: {}", clip.samples[i]);
        }
        assert!(s.finished(&Source::Layered { layers: vec![], edit: Edit::default() }, Path::new("")).is_err());
    }

    #[test]
    fn sounds_far_too_long_for_the_game_are_refused() {
        let s = Sources::new(Path::new(""));
        s.serve("t:", Box::new(|v| Ok(Clip { rate: 1000, samples: vec![0.5; v.parse::<usize>()? * 1000] })));
        let refused = |source: &Source| format!("{:#}", s.for_pack(source, Path::new("")).unwrap_err());
        let whole = Source::File("t:90".into());
        let e = refused(&whole);
        assert!(e.contains("it is 90 seconds long") && e.contains("Trim it to 60 seconds or less"), "{e}");
        // It can still be heard in the app, and that does not let it in.
        assert_eq!(s.finished(&whole, Path::new("")).unwrap().samples.len(), 90_000);
        assert!(refused(&whole).contains("90 seconds"));
        let edited = |edit: Edit| Source::Edited { file: "t:90".into(), edit };
        s.for_pack(&edited(Edit { end: Some(2.0), ..Default::default() }), Path::new("")).unwrap();
        let slow = edited(Edit { end: Some(40.0), pitch: -12.0, ..Default::default() });
        assert!(refused(&slow).contains("80 seconds"));
        // A few long files on top of each other could fill the memory of any PC.
        let layer = Layer { file: "t:900".into(), edit: Edit::default(), at: 0.0 };
        let tall = Source::Layered { layers: vec![layer; 3], edit: Edit::default() };
        assert!(s.finished(&tall, Path::new("")).unwrap_err().to_string().contains("900"));
    }
}
