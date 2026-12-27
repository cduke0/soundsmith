//! Reading WAV, AIFF, MP3, OGG, FLAC, and the sound in MP4, MKV and WebM videos.

use crate::Clip;
use anyhow::{anyhow, bail, ensure, Context, Result};
use std::fs::File;
use std::io::Cursor;
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{self, CodecParameters, CodecType, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error;
use symphonia::core::formats::{FormatOptions, FormatReader, Track};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Longest recording accepted, so a wrong file cannot fill the memory.
const MAX_MINUTES: usize = 30;
/// The same for files with an unusually high sample rate.
const MAX_SAMPLES: usize = 48_000 * 60 * MAX_MINUTES;
/// About five minutes. Far longer than any sound for the game.
const SHORT: usize = 48_000 * 60 * 5;

/// Loads a file and mixes it to mono.
pub fn load(path: &Path) -> Result<Clip> {
    let too_long = || {
        format!(
            "it is longer than {MAX_MINUTES} minutes (15 at 96 kHz). Save the part you need as a file of its own, and open that one"
        )
    };
    read(path, MAX_SAMPLES).and_then(|c| c.with_context(too_long)).with_context(|| unreadable(path))
}

/// The same, but `None` for long recordings. For reading many files at once.
pub fn load_short(path: &Path) -> Result<Option<Clip>> {
    read(path, SHORT).with_context(|| unreadable(path))
}

/// Reads a sound that comes with the app.
pub fn load_bytes(bytes: &'static [u8]) -> Result<Clip> {
    let format = open(MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default()), &Hint::new())?;
    decode(format, bytes.len() as u64, SHORT)?.context("it is too long")
}

fn unreadable(path: &Path) -> String {
    format!("could not read {}", path.file_name().unwrap_or(path.as_os_str()).to_string_lossy())
}

/// How long a file says it is, in seconds. Only looks at its start, so it is
/// quick. `None` when the file does not say, or cannot be opened.
pub fn length(path: &Path) -> Option<f64> {
    let bytes = path.metadata().ok()?.len();
    seconds(&choose(probe(path).ok()?.tracks()).ok()?.1, bytes)
}

/// The length in the header of a file with this many bytes.
fn seconds(params: &CodecParameters, bytes: u64) -> Option<f64> {
    // All ones is how a header says that nobody knew.
    let frames = params.n_frames.filter(|n| *n > 0 && *n != u32::MAX as u64 && *n != u64::MAX)?;
    let plain =
        symphonia::default::get_codecs().get_codec(params.codec).is_some_and(|c| c.short_name.starts_with("pcm"));
    if plain {
        // A WAV that was written while it was recorded can claim to be as long
        // as a WAV can get.
        let bits = params.bits_per_coded_sample.or(params.bits_per_sample).unwrap_or(8) as u64;
        let channels = params.channels.map_or(1, |c| c.count() as u64);
        if frames.saturating_mul(bits / 8 * channels) > bytes {
            return None;
        }
    }
    Some(match params.time_base {
        Some(base) => {
            let time = base.calc_time(frames);
            time.seconds as f64 + time.frac
        }
        None => frames as f64 / params.sample_rate? as f64,
    })
}

fn probe(path: &Path) -> Result<Box<dyn FormatReader>> {
    let stream = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    open(stream, &hint)
}

fn open(stream: MediaSourceStream, hint: &Hint) -> Result<Box<dyn FormatReader>> {
    let options = FormatOptions { enable_gapless: true, ..Default::default() };
    let found = symphonia::default::get_probe()
        .format(hint, stream, &options, &MetadataOptions::default())
        // The library's own reason only makes sense to programmers.
        .map_err(|_| anyhow!("it is damaged, or not a sound or video the app can open"))?;
    Ok(found.format)
}

/// `None` when there are more samples than `most`.
fn read(path: &Path, most: usize) -> Result<Option<Clip>> {
    decode(probe(path)?, path.metadata()?.len(), most)
}

fn decode(mut format: Box<dyn FormatReader>, bytes: u64, most: usize) -> Result<Option<Clip>> {
    let (id, params) = choose(format.tracks())?;
    // Finding out by decoding half an hour of it takes far longer.
    let long = |seconds: f64| {
        seconds > 60.0 * MAX_MINUTES as f64 || params.sample_rate.is_some_and(|r| seconds * r as f64 > most as f64)
    };
    if seconds(&params, bytes).is_some_and(long) {
        return Ok(None);
    }
    let mut decoder = symphonia::default::get_codecs()
        .make(&params, &DecoderOptions::default())
        .map_err(|_| anyhow!("its sound is damaged, or saved in an unusual way the app cannot open"))?;

    let mut rate = 0;
    let mut samples = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            // A recording that was cut off is still good up to there.
            Err(_) if !samples.is_empty() => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != id {
            continue;
        }
        let audio = match decoder.decode(&packet) {
            Ok(a) => a,
            // One damaged packet is skipped, as players do.
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(e.into()),
        };
        let spec = *audio.spec();
        if rate == 0 {
            rate = spec.rate;
            ensure!((4000..=384_000).contains(&rate), "unsupported sample rate {rate} Hz");
        } else if rate != spec.rate {
            bail!("the sample rate changes part-way through");
        }
        let mut buffer = SampleBuffer::<f32>::new(audio.capacity() as u64, spec);
        buffer.copy_interleaved_ref(audio);
        let channels = spec.channels.count();
        // A broken float WAV can have values in it that are no numbers, and one
        // of them would spoil every sample an effect touches after it.
        let number = |v: f32| if v.is_finite() { v } else { 0.0 };
        let mono = |all: &[f32]| number(all.iter().map(|v| number(*v)).sum::<f32>() / channels as f32);
        samples.extend(buffer.samples().chunks_exact(channels).map(mono));
        if samples.len() > most.min(rate as usize * 60 * MAX_MINUTES) {
            return Ok(None);
        }
    }
    ensure!(!samples.is_empty(), "there is no sound in it");
    Ok(Some(Clip { rate, samples }))
}

/// The first sound track that can be opened. Screen recorders often save
/// several, such as the game and the microphone.
fn choose(tracks: &[Track]) -> Result<(u32, CodecParameters)> {
    let sounds =
        || tracks.iter().filter(|t| t.codec_params.codec != CODEC_TYPE_NULL || t.codec_params.sample_rate.is_some());
    let known = |t: &&Track| symphonia::default::get_codecs().get_codec(t.codec_params.codec).is_some();
    if let Some(track) = sounds().find(known) {
        return Ok((track.id, track.codec_params.clone()));
    }
    let track = sounds().next().context("there is no sound in it, or none that the app can open")?;
    let kind = match name(track.codec_params.codec) {
        Some(name) => format!("saved as {name}, which"),
        None => "in a format".into(),
    };
    bail!("its sound is {kind} the app cannot open. Save it again as MP4 with AAC sound, or as MP3 or WAV")
}

/// What people call the formats that cannot be opened.
fn name(codec: CodecType) -> Option<&'static str> {
    Some(match codec {
        codecs::CODEC_TYPE_OPUS => "Opus",
        codecs::CODEC_TYPE_EAC3 | codecs::CODEC_TYPE_AC4 => "Dolby Digital",
        codecs::CODEC_TYPE_DCA => "DTS",
        codecs::CODEC_TYPE_ALAC => "Apple Lossless",
        codecs::CODEC_TYPE_WMA => "Windows Media Audio",
        codecs::CODEC_TYPE_MP2 => "MP2",
        codecs::CODEC_TYPE_SPEEX => "Speex",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_sound_is_named_and_another_track_is_used() {
        let track =
            |id, codec| Track::new(id, CodecParameters { codec, sample_rate: Some(48000), ..Default::default() });
        let (video, opus, aac) = (
            Track::new(0, CodecParameters::default()),
            track(1, codecs::CODEC_TYPE_OPUS),
            track(2, codecs::CODEC_TYPE_AAC),
        );
        let e = choose(&[video.clone(), opus.clone()]).unwrap_err().to_string();
        assert!(e.contains("saved as Opus, which the app cannot open"), "{e}");
        assert_eq!(choose(&[video.clone(), opus, aac]).unwrap().0, 2);
        assert!(choose(&[video.clone(), track(1, CODEC_TYPE_NULL)]).unwrap_err().to_string().contains("in a format"));
        assert!(choose(&[video]).unwrap_err().to_string().contains("no sound"));
    }

    #[test]
    fn loads_aiff() {
        // 8 kHz, one channel, 16 bits, 100 samples.
        let mut b = Vec::new();
        b.extend(b"FORM");
        b.extend((4 + 26 + 16 + 200u32).to_be_bytes());
        b.extend(b"AIFFCOMM");
        b.extend(18u32.to_be_bytes());
        b.extend([0, 1, 0, 0, 0, 100, 0, 16]);
        b.extend([0x40, 0x0B, 0xFA, 0, 0, 0, 0, 0, 0, 0]);
        b.extend(b"SSND");
        b.extend((8 + 200u32).to_be_bytes());
        b.extend([0; 8]);
        b.extend([0x40, 0x00].repeat(100));
        let path = std::env::temp_dir().join(format!("soundsmith-{}.aiff", std::process::id()));
        std::fs::write(&path, b).unwrap();
        let clip = load(&path);
        std::fs::remove_file(&path).unwrap();
        let clip = clip.unwrap();
        assert_eq!((clip.rate, clip.samples), (8000, vec![0.5; 100]));
    }

    /// A file that is gone after the test.
    struct Temp(std::path::PathBuf);

    impl Temp {
        fn new(name: &str, data: &[u8]) -> Self {
            let path = std::env::temp_dir().join(format!("soundsmith-decode-{}-{name}", std::process::id()));
            std::fs::write(&path, data).unwrap();
            Temp(path)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// A mono WAV. `format` is 1 for whole numbers and 3 for floats, and
    /// `claimed` is how many bytes of sound the header says there are.
    fn wav(format: u16, rate: u32, bits: u16, sound: &[u8], claimed: u32) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend(b"RIFF");
        b.extend(claimed.saturating_add(36).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(format.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend((rate * bits as u32 / 8).to_le_bytes());
        b.extend((bits / 8).to_le_bytes());
        b.extend(bits.to_le_bytes());
        b.extend(b"data");
        b.extend(claimed.to_le_bytes());
        b.extend(sound);
        b
    }

    #[test]
    fn long_files_are_noticed_before_they_fill_the_memory() {
        let clip = Clip { rate: 8000, samples: vec![0.1; 8000] };
        let file = Temp::new("long.wav", &clip.to_sound().to_wav());
        assert!(read(&file.0, 4000).unwrap().is_none());
        assert_eq!(load_short(&file.0).unwrap().unwrap().samples.len(), 8000);
    }

    #[test]
    fn a_long_recording_says_what_to_do_without_reading_all_of_it() {
        // 31 minutes of silence. The file has holes instead of zeros, so it is quick to make.
        let bytes = 4000 * 2 * 60 * 31;
        let file = Temp::new("hour.wav", &wav(1, 4000, 16, &[], bytes));
        std::fs::File::options().write(true).open(&file.0).unwrap().set_len(44 + bytes as u64).unwrap();
        assert_eq!(length(&file.0).unwrap().round(), 60.0 * 31.0);
        let e = format!("{:#}", load(&file.0).unwrap_err());
        assert!(e.contains("longer than 30 minutes") && e.contains("Save the part you need"), "{e}");
        // One that was never finished says it is hours long, which is not so.
        let file = Temp::new("live.wav", &wav(1, 8000, 16, &[0, 64].repeat(8000), u32::MAX));
        assert_eq!(length(&file.0), None);
        assert_eq!(load(&file.0).unwrap().samples.len(), 8000);
        assert_eq!(length(Path::new("gone.wav")), None);
    }

    #[test]
    fn values_that_are_no_numbers_become_silence() {
        let sound = [0.25, f32::NAN, 0.5, f32::INFINITY, f32::NEG_INFINITY, -0.5];
        let bytes: Vec<u8> = sound.iter().flat_map(|v| v.to_le_bytes()).collect();
        let file = Temp::new("float.wav", &wav(3, 8000, 32, &bytes, bytes.len() as u32));
        assert_eq!(load(&file.0).unwrap().samples, [0.25, 0.0, 0.5, 0.0, 0.0, -0.5]);
    }
}
