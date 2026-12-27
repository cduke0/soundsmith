//! Videos and long recordings to cut sounds out of.

use crate::error::{coded, Code};
use crate::files::{self, stem};
use crate::recent::lock;
use crate::Studio;
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sound_engine::Moment;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Folder of a download that is not done yet.
const UNFINISHED: &str = "unfinished-";
const LONGEST_LINK: usize = 2000;
const LONGEST_DOWNLOAD: Duration = Duration::from_secs(10 * 60);
/// How long the app stays to stop a download when it is closed.
const LONGEST_GOODBYE: Duration = Duration::from_secs(4);
/// The sound engine stops at half an hour too.
const MOST_SECONDS: u32 = 30 * 60;
const MOST_SIZE: &str = "500M";

/// The recording that is open. It can be very large, so there is only one.
pub struct OpenClip {
    file: PathBuf,
    sound: Arc<sound_engine::Clip>,
}

#[derive(Serialize)]
pub struct Clip {
    file: String,
    title: String,
    seconds: f32,
    moments: Vec<Moment>,
}

#[derive(Deserialize)]
pub struct ByFile {
    file: PathBuf,
}

#[derive(Deserialize)]
pub struct Fetch {
    url: String,
}

/// The downloads that are running, each as a switch that stops it.
#[derive(Default)]
pub struct Fetching(Mutex<Vec<Arc<AtomicBool>>>);

impl Fetching {
    /// Only the newest clip is kept, so an older download has no use any more.
    fn start(&self) -> Arc<AtomicBool> {
        self.stop();
        let switch = Arc::new(AtomicBool::new(false));
        lock(&self.0).push(switch.clone());
        switch
    }

    fn stop(&self) {
        lock(&self.0).iter().for_each(|switch| switch.store(true, Ordering::Relaxed));
    }

    fn end(&self, switch: &Arc<AtomicBool>) {
        lock(&self.0).retain(|other| !Arc::ptr_eq(other, switch));
    }
}

fn check_stopped(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::Relaxed) {
        bail!(coded(Code::Stopped, "the download was stopped"));
    }
    Ok(())
}

impl Studio {
    /// The file the screens may show as a video.
    pub fn open_clip_file(&self) -> Option<PathBuf> {
        lock(&self.recording).as_ref().map(|c| c.file.clone())
    }

    pub(crate) fn open_recording(&self, id: &str) -> Option<Arc<sound_engine::Clip>> {
        lock(&self.recording).as_ref().filter(|c| c.file == Path::new(id)).map(|c| c.sound.clone())
    }

    pub(crate) fn open_clip(&self, a: ByFile) -> Result<Clip> {
        ensure!(a.file.is_absolute(), "choose a video or recording first");
        // The last one stays open if this one cannot be read.
        let sound = Arc::new(sound_engine::load(&a.file)?);
        self.outlines.clear();
        let clip = Clip {
            file: a.file.to_string_lossy().into_owned(),
            title: stem(&a.file),
            seconds: sound.samples.len() as f32 / sound.rate as f32,
            moments: sound.moments(),
        };
        *lock(&self.recording) = Some(OpenClip { file: a.file, sound });
        Ok(clip)
    }

    pub(crate) fn can_fetch(&self) -> bool {
        downloader().is_some()
    }

    pub(crate) fn fetch_clip(&self, a: Fetch) -> Result<Clip> {
        let link = check_link(&a.url)?;
        let program = downloader().context(
            "links need the free program yt-dlp, which is not on this PC. Install it, or download the video yourself and open the file",
        )?;
        let stop = self.fetching.start();
        let clip = self.fetch(&program, link, &stop);
        self.fetching.end(&stop);
        clip
    }

    /// The waiting `fetch_clip` cleans up and fails. Nothing happens when
    /// there is no download.
    pub(crate) fn stop_fetch(&self) {
        self.fetching.stop();
    }

    /// For when the app closes. Stops a download and waits until it is gone,
    /// because yt-dlp is a program of its own and would go on without the app.
    pub fn close(&self) {
        self.stop_fetch();
        let started = Instant::now();
        while !lock(&self.fetching.0).is_empty() && started.elapsed() < LONGEST_GOODBYE {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Clears away downloads that never finished, such as after a power cut.
    /// Only for when no other copy of the app uses this data folder.
    pub fn tidy(&self) {
        let unfinished = |p: &PathBuf| p.is_dir() && files::file_name(p).starts_with(UNFINISHED);
        for folder in files::list(&self.places.clips()).iter().filter(|p| unfinished(p)) {
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    fn fetch(&self, program: &Path, link: &str, stop: &AtomicBool) -> Result<Clip> {
        let working = self.progress.start("Downloading");
        let folder = self.places.clips();
        self.tidy();
        // A folder of its own, so a failed download can be thrown away whole.
        let place = folder.join(format!("{UNFINISHED}{}", files::token(8)));
        std::fs::create_dir_all(&place).with_context(|| format!("could not make {}", place.display()))?;
        let result = download(program, link, &place, stop, &|part| working.say("Downloading", part * 0.9));
        let kept = result.and_then(|file| {
            check_stopped(stop)?;
            working.say("Listening for loud moments", 0.95);
            let name = files::safe_name(&stem(&file));
            let end = files::ending(&file);
            let name = files::free_name(&name, &|n| folder.join(format!("{n}.{end}")).exists());
            let to = folder.join(format!("{name}.{end}"));
            std::fs::rename(&file, &to).context("could not keep the download")?;
            self.open_clip(ByFile { file: to.clone() }).inspect_err(|_| _ = std::fs::remove_file(&to))
        });
        throw_away(&place);
        kept
    }
}

fn check_link(link: &str) -> Result<&str> {
    let link = link.trim();
    let lower = link.to_ascii_lowercase();
    let address = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"));
    let host = address.and_then(|a| a.split(['/', '?', '#']).next()).unwrap_or_default();
    ensure!(!host.is_empty(), "that is not a web link. Copy it from the address bar, with the https:// in front");
    ensure!(
        link.len() <= LONGEST_LINK && !link.contains(|c: char| c.is_whitespace() || c.is_control()),
        "that link has something in it that does not belong there"
    );
    Ok(link)
}

/// `yt-dlp.exe` in one of the folders Windows looks for programs in. The
/// current folder is left out on purpose.
fn downloader() -> Option<PathBuf> {
    let name = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
    let path = std::env::var_os("PATH")?;
    let found = std::env::split_paths(&path).filter(|p| p.is_absolute()).map(|p| p.join(name)).find(|p| p.is_file());
    found
}

/// Windows can hold on to the files of a stopped program for a moment.
fn throw_away(folder: &Path) {
    for _ in 0..10 {
        if std::fs::remove_dir_all(folder).is_ok() || !folder.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Tells yt-dlp what to do.
fn ask(program: &mut Command, link: &str, place: &Path) {
    program
        // The player's own settings could change the format or run programs.
        .args(["--ignore-config", "--no-warnings", "--no-mtime", "--no-part"])
        // Only the video itself when it is part of a list. For a link to a whole
        // list or channel, only the first one.
        .args(["--no-playlist", "--playlist-items", "1"])
        .args(["--max-filesize", MOST_SIZE, "--socket-timeout", "20", "--retries", "3"])
        .args(["--match-filters", &format!("!is_live & duration <=? {MOST_SECONDS}")])
        // What the app can open, the smallest useful download first.
        .args(["--format", "bestaudio[ext=m4a]/best[ext=mp4]/bestaudio[ext=mp3]/best[ext=m4a]/best"])
        .args(["--newline", "--progress", "--progress-template", "download:part %(progress._percent_str)s"])
        .args(["--encoding", "utf-8", "--output", "%(title).80B.%(ext)s", "--paths"])
        .arg(place)
        .arg("--")
        .arg(link);
}

fn download(program: &Path, link: &str, place: &Path, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Result<PathBuf> {
    let mut child = Command::new(program);
    crate::shell::no_window(&mut child);
    ask(&mut child, link, place);
    child.env("PYTHONUTF8", "1").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = child.spawn().context("could not start yt-dlp")?;
    let errors = child.stderr.take().context("could not listen to yt-dlp")?;
    let errors = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = errors.take(1 << 16).read_to_end(&mut text);
        String::from_utf8_lossy(&text).into_owned()
    });
    let lines = child.stdout.take().context("could not listen to yt-dlp")?;
    let (send, lines_in) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(lines).split(b'\n').map_while(Result::ok) {
            if send.send(String::from_utf8_lossy(&line).into_owned()).is_err() {
                break;
            }
        }
    });

    let started = Instant::now();
    let mut skipped = None;
    let ended = loop {
        // Ends when yt-dlp closes its output, and wakes up to check whether it
        // should stop.
        match lines_in.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => {
                if let Some(part) = percent(&line) {
                    progress(part);
                }
                skipped = skipped.or_else(|| why_skipped(&line));
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break child.wait().context("yt-dlp stopped")?,
        }
        if let Err(stopped) = check_stopped(stop) {
            kill(&mut child);
            return Err(stopped);
        }
        if started.elapsed() > LONGEST_DOWNLOAD {
            kill(&mut child);
            bail!("the download took longer than ten minutes, so it was stopped");
        }
    };
    let errors = errors.join().unwrap_or_default();
    if let Some(reason) = skipped {
        bail!(reason);
    }
    let file = files::list(place).into_iter().find(|p| p.is_file() && files::ending(p) != "part");
    match file {
        Some(file) if ended.success() => Ok(file),
        _ => bail!(explain(&errors)),
    }
}

/// yt-dlp starts a second process, which has to stop as well.
fn kill(child: &mut Child) {
    let mut all = Command::new("taskkill");
    crate::shell::no_window(&mut all);
    let _ = all.args(["/T", "/F", "/PID", &child.id().to_string()]).output();
    let _ = child.kill();
    let _ = child.wait();
}

/// `part  42.0%` is 0.42.
fn percent(line: &str) -> Option<f32> {
    let number = line.trim().strip_prefix("part")?.trim().strip_suffix('%')?;
    number.trim().parse::<f32>().ok().map(|p| p / 100.0)
}

/// yt-dlp does not count these as errors.
fn why_skipped(line: &str) -> Option<&'static str> {
    if line.contains("does not pass filter") {
        return Some("that is a live stream, or longer than half an hour");
    }
    line.contains("larger than max-filesize").then_some("that video is larger than 500 MB")
}

/// The usual reasons in plain words. Others are shown as yt-dlp says them.
fn explain(errors: &str) -> String {
    let lower = errors.to_lowercase();
    let known = [
        ("unsupported url", "that site does not work with yt-dlp"),
        ("private video", "that video is private"),
        ("sign in", "the site wants you to sign in for that video. Download it yourself and open the file"),
        ("video unavailable", "that video is not available"),
        ("404", "there is nothing at that link"),
        ("getaddrinfo", "could not reach the site. Check the link and your internet connection"),
        ("failed to resolve", "could not reach the site. Check the link and your internet connection"),
        ("timed out", "the site did not answer in time. Try again later"),
        ("requested format is not available", "that link has no sound the app can open"),
        ("403", "the site refused the download. Updating yt-dlp often helps"),
    ];
    if let Some((_, plain)) = known.iter().find(|(sign, _)| lower.contains(sign)) {
        return plain.to_string();
    }
    let last = errors.lines().rev().find_map(|l| l.trim().strip_prefix("ERROR:"));
    match last {
        Some(reason) => format!("the download failed: {}", reason.trim().chars().take(200).collect::<String>()),
        None => "the download failed".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{call, fails, wav, Temp};
    use serde_json::{json, Value};

    #[test]
    fn only_web_links() {
        for good in ["https://example.com/watch?v=1", " http://a.b/c.mp4 ", "HTTPS://EXAMPLE.COM"] {
            check_link(good).unwrap();
        }
        for bad in [
            "",
            "example.com",
            "file:///C:/x",
            "ytsearch:cats",
            "--exec calc",
            "https://",
            "https:///x",
            "https://a.b/c d",
            "https://a.b/\n--exec",
        ] {
            assert!(check_link(bad).is_err(), "{bad}");
        }
        assert!(check_link(&format!("https://a.b/{}", "x".repeat(3000))).is_err());
    }

    #[test]
    fn progress_and_reasons() {
        assert_eq!(percent("part  42.0%"), Some(0.42));
        assert_eq!(percent("[download] Destination: x"), None);
        assert_eq!(explain("ERROR: [generic] Unsupported URL: https://x"), "that site does not work with yt-dlp");
        assert_eq!(explain("WARNING: a\nERROR: odd thing\n"), "the download failed: odd thing");
        assert_eq!(explain(""), "the download failed");
    }

    #[test]
    fn only_the_newest_download_goes_on() {
        let all = Fetching::default();
        let (first, second) = (all.start(), all.start());
        let e = check_stopped(&first).unwrap_err();
        assert_eq!(crate::Problem::from(&e).code, Some(Code::Stopped));
        check_stopped(&second).unwrap();
        // The first one ending must not take the switch of the second away.
        all.end(&first);
        assert!(lock(&all.0).len() == 1);
        all.end(&second);
        assert!(lock(&all.0).is_empty());
        // Nothing is running, which is fine.
        assert_eq!(call(&Temp::new().studio(), "stop_fetch", json!({})), Value::Null);
    }

    #[test]
    fn a_list_gives_only_one_video() {
        let mut program = Command::new("yt-dlp");
        ask(&mut program, "--exec=calc", Path::new("place"));
        let all: Vec<_> = program.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert!(all.windows(2).any(|a| a == ["--playlist-items", "1"]), "{all:?}");
        // Whatever the link is, it cannot be taken for an option.
        assert_eq!(all[all.len() - 2..], ["--", "--exec=calc"]);
    }

    /// A stand-in for yt-dlp that never ends, with a second process like the
    /// real one has.
    #[cfg(windows)]
    #[test]
    fn closing_the_app_stops_the_download() {
        let t = Temp::new();
        let program = t.other_folder("bin").join("yt-dlp.cmd");
        let mark = t.path("mark");
        let text = format!(
            "@echo off\r\n:again\r\necho x>>\"{}\"\r\nping -n 2 127.0.0.1 >nul\r\ngoto again\r\n",
            mark.display()
        );
        std::fs::write(&program, text).unwrap();
        t.write("clips/unfinished-old/half.m4a", b"half");
        t.write("clips/Kept.m4a", b"whole");
        let s = t.studio();
        s.tidy();
        let clips = || files::list(&t.path("clips")).iter().map(|p| files::file_name(p)).collect::<Vec<_>>();
        assert_eq!(clips(), ["Kept.m4a"]);
        let stop = s.fetching.start();
        std::thread::scope(|scope| {
            let work = scope.spawn(|| {
                let done = s.fetch(&program, "https://a.b/c", &stop);
                s.fetching.end(&stop);
                done
            });
            while !mark.exists() {
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(clips().len(), 2);
            s.close();
            // By now everything is gone, so the app can close.
            assert!(lock(&s.fetching.0).is_empty());
            assert_eq!(clips(), ["Kept.m4a"]);
            let e = work.join().unwrap().err().unwrap();
            assert_eq!(crate::Problem::from(&e).code, Some(Code::Stopped));
        });
        let size = || mark.metadata().unwrap().len();
        let before = size();
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(size(), before, "it is still running");
    }

    #[test]
    fn a_recording_is_served_from_memory() {
        let t = Temp::new();
        let file = t.other_folder("in").join("Clip.wav");
        std::fs::write(&file, wav(2.0)).unwrap();
        let s = t.studio();
        let clip = call(&s, "open_clip", json!({ "file": file }));
        assert_eq!((clip["title"].as_str(), clip["file"].as_str()), (Some("Clip"), file.to_str()));
        assert!((clip["seconds"].as_f64().unwrap() - 2.0).abs() < 0.01);
        assert!(clip["moments"].as_array().unwrap().iter().all(|m| m["kind"].is_string()));
        assert_eq!(s.open_clip_file().as_ref(), Some(&file));

        std::fs::remove_file(&file).unwrap();
        let part = json!({ "source": { "file": file, "edit": { "start": 1.5 } }, "slices": 10 });
        assert!((call(&s, "outline", part)["seconds"].as_f64().unwrap() - 0.5).abs() < 0.01);
        // A clip that cannot be opened does not take the open one away.
        let gone = file.with_file_name("Gone.wav");
        assert!(fails(&s, "open_clip", json!({ "file": gone })).contains("Gone.wav"));
        assert_eq!(s.open_clip_file(), Some(file));
    }
}
