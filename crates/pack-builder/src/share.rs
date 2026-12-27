//! Packs as single files: `.soundpack` for this app, and a zip of finished
//! game files for people without it.

use crate::source::{inside, Sources};
use crate::spec::{Change, PackFile, FORMAT};
use crate::{PackSpec, Report, PAIN};
use anyhow::{bail, ensure, Context, Result};
use sound_engine::Kind;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Sound files that go in as they are. Anything else the app can open, such as
/// a video, is turned into a WAV: it is smaller, and every PC can read it.
pub const SOUND_FILES: [&str; 7] = ["wav", "mp3", "ogg", "flac", "m4a", "aiff", "aif"];

const PACK: &str = "pack.json";
const SOUNDS: &str = "sounds/";
/// Limits for files from other people. A small zip can hold endless zeros.
const MOST_TEXT: u64 = 16 << 20;
const MOST_SOUND: u64 = 200 << 20;
const MOST_TOTAL: u64 = 1 << 30;
const MOST_SOUNDS: usize = 5000;

/// Writes the pack with every sound it uses inside. Built-in, forge and game
/// sounds are kept as ids, so no game audio is ever in the file.
pub fn export(spec: &PackSpec, sources: &Sources, out: &Path) -> Result<()> {
    let mut spec = spec.clone();
    let mut names = Names::default();
    let mut files = Vec::new();
    for change in &mut spec.changes {
        let kind = kind_of(change);
        for id in change.sounds.iter_mut().flat_map(|s| s.ids_mut()) {
            if is_recipe(id) {
                continue;
            }
            // Sounds only this app can get, like those of an open pack, are
            // stored as WAV, and so are videos.
            let found = sources.file(id, &spec.folder)?.filter(|p| is_sound_file(p));
            let key = found.clone().unwrap_or_else(|| PathBuf::from(&id));
            let (name, new) = names.get(key, kind, id, if found.is_some() { None } else { Some("wav") });
            if new {
                files.push((name.clone(), found, id.clone()));
            }
            *id = name;
        }
    }
    ensure!(files.len() <= MOST_SOUNDS, "the pack has more than {MOST_SOUNDS} sounds, which is too many for one file");
    let text = serde_json::to_string_pretty(&PackFile { format: FORMAT, name: spec.name, changes: spec.changes })?;
    write_zip(out, |zip| {
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file(PACK, options)?;
        zip.write_all(text.as_bytes())?;
        let mut total = 0;
        for (name, path, id) in &files {
            zip.start_file(name, options)?;
            total += match path {
                Some(path) => {
                    let mut file = File::open(path).with_context(|| format!("could not read {}", path.display()))?;
                    let size = file.metadata()?.len();
                    ensure!(size <= MOST_SOUND, "{} is too large to share. Use a shorter sound", path.display());
                    std::io::copy(&mut file, zip).with_context(|| format!("could not read {}", path.display()))?
                }
                None => {
                    let wav = sources.clip(id, &spec.folder)?.to_sound().to_wav();
                    ensure!(wav.len() as u64 <= MOST_SOUND, "{id} is too long to share. Use a shorter sound");
                    zip.write_all(&wav)?;
                    wav.len() as u64
                }
            };
            ensure!(total <= MOST_TOTAL, "the sounds of this pack are too large together to share as one file");
        }
        Ok(())
    })
}

/// Opens a `.soundpack` or a `pack.json`. `save` stores each sound in it, given
/// its path inside the file and its bytes, and gives back the new id.
pub fn import(path: &Path, save: &mut dyn FnMut(&str, &[u8]) -> Result<String>) -> Result<PackSpec> {
    let mut file = File::open(path).with_context(|| format!("could not open {}", path.display()))?;
    let mut start = [0; 2];
    let zipped = file.read_exact(&mut start).is_ok() && &start == b"PK";
    file.rewind()?;
    if zipped {
        import_zip(file, save)
    } else {
        import_text(file, path.parent().unwrap_or(Path::new("")), save)
    }
}

fn import_zip(file: File, save: &mut dyn FnMut(&str, &[u8]) -> Result<String>) -> Result<PackSpec> {
    let mut zip = ZipArchive::new(BufReader::new(file)).context("the file is damaged or not complete")?;
    if zip.index_for_name(PACK).is_none() {
        ensure!(
            !zip.file_names().flatten().any(|n| n.to_lowercase().ends_with(".rpf")),
            "this has finished game files in it, so open it as a finished pack instead"
        );
        bail!("this is not a pack made with Soundsmith");
    }
    let text = read(&mut zip, PACK, MOST_TEXT)?;
    let mut spec = PackSpec::parse(std::str::from_utf8(&text)?, Path::new(""))?;
    let mut room = MOST_TOTAL;
    replace(&mut spec, &mut |_, id| {
        // The name goes on to the app, which makes a file from it.
        let safe = id.starts_with(SOUNDS) && !id.contains('\\') && inside(Path::new(""), id).is_ok();
        ensure!(safe && zip.index_for_name(id).is_some(), "the pack uses \"{id}\", which is not in the file");
        let data = read(&mut zip, id, MOST_SOUND.min(room))?;
        room -= data.len() as u64;
        save(id, &data)
    })?;
    Ok(spec)
}

/// A pack file with its sounds next to it, or anywhere on this PC.
fn import_text(file: File, folder: &Path, save: &mut dyn FnMut(&str, &[u8]) -> Result<String>) -> Result<PackSpec> {
    let mut text = String::new();
    let size = file.take(MOST_TEXT + 1).read_to_string(&mut text).context("this is not a pack made with Soundsmith")?;
    ensure!(size as u64 <= MOST_TEXT, "this pack file is too large");
    let mut spec = PackSpec::parse(&text, Path::new(""))?;
    let mut names = Names::default();
    replace(&mut spec, &mut |kind, id| {
        // A pack from this PC can use its own library.
        if id.starts_with("my:") {
            return Ok(id.to_string());
        }
        // Opening a file on another PC sends it the player's Windows login.
        let slashes = id.replace('/', "\\");
        ensure!(!slashes.starts_with("\\\\") && !id.contains('?'), "\"{id}\" is not on this PC");
        let path = folder.join(id);
        if path.is_file() && !is_sound_file(&path) {
            let wav = sound_engine::load(&path)?.to_sound().to_wav();
            return save(&names.get(path, kind, id, Some("wav")).0, &wav);
        }
        let name = names.get(path.clone(), kind, id, None).0;
        let file = File::open(&path).with_context(|| format!("could not read {}", path.display()))?;
        let mut data = Vec::new();
        file.take(MOST_SOUND + 1)
            .read_to_end(&mut data)
            .with_context(|| format!("could not read {}", path.display()))?;
        ensure!(data.len() as u64 <= MOST_SOUND, "{} is too large. Use a shorter sound", path.display());
        save(&name, &data)
    })?;
    Ok(spec)
}

/// Gives every sound that is a file a new id. Each file is only asked for once.
fn replace(spec: &mut PackSpec, new_id: &mut dyn FnMut(Kind, &str) -> Result<String>) -> Result<()> {
    let mut done: HashMap<String, String> = HashMap::new();
    for change in &mut spec.changes {
        let kind = kind_of(change);
        for id in change.sounds.iter_mut().flat_map(|s| s.ids_mut()).filter(|id| !is_recipe(id)) {
            if let Some(new) = done.get(id) {
                *id = new.clone();
                continue;
            }
            ensure!(done.len() < MOST_SOUNDS, "the pack has more than {MOST_SOUNDS} sounds");
            let new = new_id(kind, id)?;
            done.insert(std::mem::replace(id, new.clone()), new);
        }
    }
    Ok(())
}

/// Reads one file out of a zip, whatever size the zip says it has.
fn read(zip: &mut ZipArchive<BufReader<File>>, name: &str, most: u64) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    let file = zip.by_name(name).with_context(|| format!("{name} cannot be read"))?;
    file.take(most + 1).read_to_end(&mut data).with_context(|| format!("{name} is damaged"))?;
    ensure!(data.len() as u64 <= most, "{name} is too large");
    Ok(data)
}

fn is_sound_file(path: &Path) -> bool {
    path.extension().is_some_and(|e| SOUND_FILES.iter().any(|s| e.eq_ignore_ascii_case(s)))
}

/// Ids that mean the same on every PC.
fn is_recipe(id: &str) -> bool {
    ["builtin:", "popular:", "forge:", "game:"].iter().any(|p| id.starts_with(p))
}

/// The folder a change's sounds belong in.
fn kind_of(change: &Change) -> Kind {
    let slot = change.slot.as_deref().unwrap_or("guns").to_lowercase();
    match slot.split('/').next().unwrap_or_default() {
        "guns" => Kind::Guns,
        "headshot" => Kind::Headshots,
        "ragdoll" => Kind::Ragdoll,
        "footsteps" => Kind::Footsteps,
        "reload" => Kind::Reloads,
        "effect" => Kind::Hits,
        _ => Kind::Other,
    }
}

/// Picks names for the sounds inside a file.
#[derive(Default)]
struct Names {
    given: HashMap<PathBuf, String>,
    taken: HashSet<String>,
}

impl Names {
    /// Like `sounds/headshots/Coin.wav`, and whether the sound is a new one.
    fn get(&mut self, key: PathBuf, kind: Kind, id: &str, ending: Option<&str>) -> (String, bool) {
        if let Some(name) = self.given.get(&key) {
            return (name.clone(), false);
        }
        // Library ids start with a kind. Takes of a set are `footsteps/Boots/1.wav`.
        let id = id.split_once(':').filter(|(prefix, _)| prefix.len() > 1).map_or(id, |(_, rest)| rest);
        let own = id.split_once('/').and_then(|(k, rest)| Some((Kind::ALL.into_iter().find(|a| a.key() == k)?, rest)));
        let (kind, name) = match own {
            Some((kind, rest)) => (kind, rest.replace('/', " ")),
            None => (kind, id.rsplit(['/', '\\']).next().unwrap_or(id).to_string()),
        };
        let (stem, old) = name.rsplit_once('.').unwrap_or((&name, "wav"));
        let (stem, ending) = (clean(stem), ending.unwrap_or(old));
        let numbered = std::iter::once(String::new()).chain((2..).map(|n| format!(" {n}")));
        let mut names = numbered.map(|n| format!("{SOUNDS}{}/{stem}{n}.{ending}", kind.key()));
        let name = names.find(|n| self.taken.insert(n.to_lowercase())).unwrap_or_default();
        self.given.insert(key, name.clone());
        (name, true)
    }
}

/// Makes a name safe for a file.
fn clean(name: &str) -> String {
    let safe: String =
        name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let safe = safe.trim().trim_end_matches('.');
    if safe.is_empty() {
        "sound".into()
    } else {
        safe.into()
    }
}

/// Writes a zip with the finished game files and how to install them by hand.
pub fn export_files(name: &str, report: &Report, out: &Path) -> Result<()> {
    ensure!(!report.archives.is_empty(), "this pack does not change anything yet");
    write_zip(out, |zip| {
        let options =
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).compression_level(Some(1));
        zip.start_file("README.txt", options)?;
        zip.write_all(readme(name, report).replace('\n', "\r\n").as_bytes())?;
        for (file, data) in &report.archives {
            zip.start_file(file, options)?;
            zip.write_all(data)?;
        }
        Ok(())
    })
}

fn readme(name: &str, report: &Report) -> String {
    let files: Vec<_> = report.archives.iter().map(|a| a.0.as_str()).collect();
    let list = files.iter().map(|f| format!("   {f}\n")).collect::<String>();
    let pain = if files.contains(&PAIN) {
        format!("\n{PAIN} holds the screams. Changing it has not been tried in FiveM yet. If the\ngame does not start, put your own {PAIN} back.\n")
    } else {
        String::new()
    };
    format!(
        "{name}
A sound pack for GTA V and FiveM, made with Soundsmith.

To install it:

1. Close GTA V and FiveM.
2. Open your GTA V folder, and in it the folder x64\\audio\\sfx
   In Steam: right-click the game, then Manage, then Browse local files.
3. Copy these files from there to a safe place. This is your backup:
{list}4. Copy the files from this zip into that folder, and replace the old ones.

To get the game's own sounds back, copy your backup into the same folder. If you
have no backup, let Steam, Epic Games or the Rockstar launcher verify the game
files.

Only install this if your GTA V is up to date. After a game update, the old
files can stop the game from starting, so put your backup back and ask for a new
version of the pack.
{pain}
Some FiveM servers do not allow changed sounds.
"
    )
}

/// Writes next to the final place first, so a half-written file never has its name.
fn write_zip(out: &Path, fill: impl FnOnce(&mut ZipWriter<BufWriter<File>>) -> Result<()>) -> Result<()> {
    let mut temp = out.as_os_str().to_owned();
    temp.push(".part");
    let temp = PathBuf::from(temp);
    let write = || -> Result<()> {
        let file = File::create(&temp).with_context(|| format!("could not write {}", out.display()))?;
        let mut zip = ZipWriter::new(BufWriter::with_capacity(1 << 20, file));
        fill(&mut zip)?;
        zip.finish()?.flush()?;
        std::fs::rename(&temp, out).with_context(|| format!("could not write {}", out.display()))
    };
    write().inspect_err(|_| _ = std::fs::remove_file(&temp))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::Source;
    use gta_audio::Sound;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("soundsmith-share-{name}-{}", std::process::id()));
            std::fs::create_dir_all(path.join("mine/footsteps/Boots")).unwrap();
            Folder(path)
        }
        fn wav(&self, path: &str, value: i16) {
            std::fs::write(self.0.join(path), Sound { rate: 48_000, samples: vec![value; 50] }.to_wav()).unwrap();
        }
        fn zip(&self, files: &[(&str, &[u8])]) -> PathBuf {
            let path = self.0.join("test.soundpack");
            write_zip(&path, |zip| {
                for (name, data) in files {
                    zip.start_file(*name, SimpleFileOptions::default())?;
                    zip.write_all(data)?;
                }
                Ok(())
            })
            .unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn ids(spec: &PackSpec) -> Vec<&str> {
        spec.changes.iter().flat_map(|c| &c.sounds).flat_map(Source::ids).collect()
    }

    #[test]
    fn a_shared_pack_comes_back_with_its_sounds() {
        let f = Folder::new("round");
        f.wav("shot.wav", 1);
        f.wav("mine/footsteps/Boots/1.wav", 2);
        f.wav("mine/footsteps/Boots/2.wav", 3);
        std::fs::create_dir_all(f.0.join("more")).unwrap();
        f.wav("more/Shot.wav", 4);
        let text = r#"{"name": "Mine", "changes": [
            {"gun": "Pistol", "sounds": ["shot.wav", {"file": "shot.wav", "edit": {"pitch": 2}}], "clean_shot": true},
            {"gun": "Combat Pistol", "sounds": [{"layers": [{"file": "more/Shot.wav", "at": 0.1}, {"file": "builtin:guns/Punch"}]}]},
            {"slot": "footsteps", "sounds": ["my:footsteps/Boots/1.wav", "my:footsteps/Boots/2.wav"]},
            {"slot": "headshot", "sounds": ["game:resident/weapons/108FBF4A", "pack:abc/1"]},
            {"slot": "ragdoll", "mute": true}
        ]}"#;
        let spec = PackSpec::parse(text, &f.0).unwrap();
        let sources = Sources::new(&f.0.join("mine"));
        sources.serve("pack:", Box::new(|_| Ok(sound_engine::Clip { rate: 48_000, samples: vec![0.5; 9] })));
        let out = f.0.join("Mine.soundpack");
        export(&spec, &sources, &out).unwrap();

        let mut saved = Vec::new();
        let back = import(&out, &mut |name, data| {
            saved.push((name.to_string(), data.to_vec()));
            Ok(format!("my:{name}"))
        })
        .unwrap();
        let names: Vec<_> = saved.iter().map(|s| s.0.as_str()).collect();
        assert_eq!(
            names,
            [
                "sounds/guns/shot.wav",
                "sounds/guns/Shot 2.wav",
                "sounds/footsteps/Boots 1.wav",
                "sounds/footsteps/Boots 2.wav",
                "sounds/headshots/1.wav"
            ]
        );
        assert_eq!(saved[0].1, std::fs::read(f.0.join("shot.wav")).unwrap());
        assert_eq!(saved[2].1, std::fs::read(f.0.join("mine/footsteps/Boots/1.wav")).unwrap());
        assert_eq!(back.name, "Mine");
        assert_eq!(
            ids(&back)[..4],
            ["my:sounds/guns/shot.wav", "my:sounds/guns/shot.wav", "my:sounds/guns/Shot 2.wav", "builtin:guns/Punch"]
        );
        assert_eq!(ids(&back)[6], "game:resident/weapons/108FBF4A");
        // Everything else is as it was.
        let mut same = back.clone();
        for (new, old) in same.changes.iter_mut().zip(&spec.changes) {
            new.sounds.clone_from(&old.sounds);
        }
        assert_eq!(same.changes, spec.changes);

        // The same pack file with its sounds next to it.
        std::fs::write(f.0.join("pack.json"), text.replace(", \"pack:abc/1\"", "")).unwrap();
        let mut count = 0;
        let back = import(&f.0.join("pack.json"), &mut |name, _| {
            count += 1;
            Ok(name.to_string())
        })
        .unwrap();
        assert_eq!(count, 2);
        assert_eq!(ids(&back)[..3], ["sounds/guns/shot.wav", "sounds/guns/shot.wav", "sounds/guns/Shot 2.wav"]);
    }

    #[test]
    fn videos_are_shared_as_sounds() {
        let f = Folder::new("video");
        // The app goes by what is in a file, not by its name.
        f.wav("Clip.MP4", 8000);
        f.wav("shot.wav", 1);
        let text = r#"{"name": "x", "changes": [{"slot": "headshot", "sounds": ["Clip.MP4", "shot.wav", {"file": "Clip.MP4", "edit": {"pitch": 2}}]}]}"#;
        let spec = PackSpec::parse(text, &f.0).unwrap();
        let out = f.0.join("x.soundpack");
        export(&spec, &Sources::new(&f.0), &out).unwrap();
        std::fs::write(f.0.join("pack.json"), text).unwrap();
        for path in [out, f.0.join("pack.json")] {
            let mut saved = Vec::new();
            let back = import(&path, &mut |name, data| {
                saved.push((name.to_string(), data.to_vec()));
                Ok(name.to_string())
            })
            .unwrap();
            assert_eq!(saved.len(), 2);
            assert_eq!(
                ids(&back),
                ["sounds/headshots/Clip.wav", "sounds/headshots/shot.wav", "sounds/headshots/Clip.wav"]
            );
            let wav = f.0.join("back.wav");
            std::fs::write(&wav, &saved[0].1).unwrap();
            assert_eq!(sound_engine::load(&wav).unwrap().samples.len(), 50);
        }
    }

    #[test]
    fn bad_files_are_refused() {
        let f = Folder::new("bad");
        f.wav("secret.wav", 1);
        let mut save = |name: &str, _: &[u8]| -> Result<String> { panic!("{name} was saved") };
        let mut refused = |files: &[(&str, &[u8])]| format!("{:#}", import(&f.zip(files), &mut save).unwrap_err());
        let pack = |id: &str| {
            format!(r#"{{"format": 1, "name": "x", "changes": [{{"slot": "headshot", "sounds": ["{id}"]}}]}}"#)
        };
        for id in [
            "sounds/../../x.wav",
            "../x.wav",
            "/x.wav",
            "C:/x.wav",
            "sounds/a.wav:b",
            "my:guns/x.wav",
            "sounds\\\\x.wav",
            "sounds/missing.wav",
        ] {
            let (text, name) = (pack(id), id.replace("\\\\", "\\"));
            let files: [(&str, &[u8]); 2] = [("pack.json", text.as_bytes()), (&name, b"data")];
            let used = if id.contains("missing") { &files[..1] } else { &files[..] };
            assert!(refused(used).contains("not in the file"), "{id}");
        }
        assert!(refused(&[("pack.json", br#"{"format": 2, "name": "x", "news": true}"#)]).contains("newer version"));
        assert!(refused(&[("RESIDENT.rpf", b"")]).contains("finished"));
        assert!(refused(&[("readme.txt", b"")]).contains("not a pack"));
        std::fs::write(f.0.join("cut.soundpack"), b"PK\x03\x04 and then nothing").unwrap();
        assert!(import(&f.0.join("cut.soundpack"), &mut save).is_err());
        for id in ["//pc/share/x.wav", "\\\\\\\\pc\\\\share\\\\x.wav", "\\\\??\\\\UNC\\\\pc\\\\x.wav"] {
            std::fs::write(f.0.join("far.json"), pack(id)).unwrap();
            let e = format!("{:#}", import(&f.0.join("far.json"), &mut save).unwrap_err());
            assert!(e.contains("not on this PC"), "{id}: {e}");
        }
    }

    #[test]
    fn a_zip_that_unpacks_to_too_much_is_stopped() {
        let f = Folder::new("bomb");
        let path = f.zip(&[("a", &[0; 5000])]);
        let mut zip = ZipArchive::new(BufReader::new(File::open(path).unwrap())).unwrap();
        assert!(read(&mut zip, "a", 4999).unwrap_err().to_string().contains("too large"));
        assert_eq!(read(&mut zip, "a", 5000).unwrap().len(), 5000);
    }

    #[test]
    fn finished_files_come_with_instructions() {
        let f = Folder::new("files");
        let archives = vec![("RESIDENT.rpf".to_string(), vec![7; 1000])];
        let report = Report { changed: vec![], files: vec![], notes: vec![], archives };
        let out = f.0.join("pack.zip");
        export_files("My pack", &report, &out).unwrap();
        let mut zip = ZipArchive::new(BufReader::new(File::open(&out).unwrap())).unwrap();
        assert_eq!(read(&mut zip, "RESIDENT.rpf", 5000).unwrap(), vec![7; 1000]);
        let text = String::from_utf8(read(&mut zip, "README.txt", 5000).unwrap()).unwrap();
        assert!(text.starts_with("My pack\r\n") && text.contains(r"x64\audio\sfx") && text.contains("RESIDENT.rpf"));
        assert!(!text.contains("PAIN"));
        assert!(!f.0.join("pack.zip.part").exists());
        assert!(export_files("x", &Report { archives: vec![], ..report }, &out).is_err());
    }
}
