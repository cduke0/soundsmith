//! Runs only when SOUNDSMITH_TEST_CLIPS points to a folder with `.ycd` files that
//! were extracted from the game.

use gta_models::{read_clips, Clip};
use std::path::PathBuf;

fn files() -> Vec<PathBuf> {
    let Ok(folder) = std::env::var("SOUNDSMITH_TEST_CLIPS") else { return Vec::new() };
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "ycd"))
        .collect();
    files.sort();
    files
}

fn check(clip: &Clip) {
    let name = &clip.name;
    assert!(!name.is_empty() && !name.contains(['/', '\\', ':']) && *name == name.to_lowercase(), "{name}");
    assert!(clip.frames > 0 && clip.seconds.is_finite() && clip.seconds >= 0.0, "{name}");
    for track in &clip.tracks {
        let at = format!("{name}, bone {}, kind {}", track.bone, track.kind);
        assert_eq!(track.values.len(), clip.frames * track.width, "{at}");
        assert!(track.values.iter().all(|v| v.is_finite()), "{at}");
        if track.width != 4 {
            continue;
        }
        let mut before: Option<&[f32; 4]> = None;
        for q in track.values.as_chunks().0 {
            let length: f32 = q.iter().map(|v| v * v).sum();
            assert!((length - 1.0).abs() < 1e-4, "{at}: length {length}");
            if let Some(before) = before {
                assert!(q.iter().zip(before).map(|(a, b)| a * b).sum::<f32>() > -1e-4, "{at}: the sign flips");
            }
            before = Some(q);
        }
    }
    for tag in &clip.tags {
        assert!(0.0 <= tag.start && tag.start <= tag.end && tag.end <= clip.seconds * 1.001, "{name}: {tag:?}");
    }
}

#[test]
fn reads_real_files() {
    for path in files() {
        let clips = read_clips(&std::fs::read(&path).unwrap()).unwrap_or_else(|e| panic!("{}: {e:#}", path.display()));
        clips.iter().for_each(check);
    }
}

#[test]
fn a_known_reload_is_as_expected() {
    let name = "weapons@first_person@aim_rng@generic@assault_rifle@carbine_rifle@str.ycd";
    let Some(path) = files().into_iter().find(|p| p.ends_with(name)) else { return };
    let clips = read_clips(&std::fs::read(path).unwrap()).unwrap();
    let names: Vec<_> = clips.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["reload_aim", "reload_aim_xl", "w_reload_aim", "w_reload_aim_xl"]);
    for clip in &clips {
        assert_eq!(clip.frames, 59);
        assert!((clip.seconds - 58.0 / 30.0).abs() < 1e-3);
    }
}

/// A damaged file may still read as something, but never brings the app down.
#[test]
fn survives_damage() {
    let mut files = files();
    // The smallest ones, where a change is most likely to hit something that matters.
    files.sort_by_key(|p| std::fs::metadata(p).unwrap().len());
    let mut random = 0x2545_F491_4F6C_DD1Du64;
    let mut next = |below: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % below as u64) as usize
    };
    for path in files.iter().take(12) {
        let data = std::fs::read(path).unwrap();
        for _ in 0..40 {
            let end = next(data.len() - 8);
            assert!(read_clips(&data[..end]).is_err(), "{} cut to {end}", path.display());
        }
        // In the packed file. Most of these do not even unpack.
        for _ in 0..200 {
            let mut bad = data.clone();
            bad[next(data.len())] ^= 1 << next(8);
            let _ = read_clips(&bad);
        }
        // In what is inside it.
        let mut inside = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::DeflateDecoder::new(&data[16..]), &mut inside).unwrap();
        for _ in 0..400 {
            let mut bad = inside.clone();
            for _ in 0..1 + next(4) {
                bad[next(inside.len())] = next(256) as u8;
            }
            let mut packed = flate2::write::DeflateEncoder::new(data[..16].to_vec(), flate2::Compression::none());
            std::io::Write::write_all(&mut packed, &bad).unwrap();
            let _ = read_clips(&packed.finish().unwrap());
        }
    }
}
