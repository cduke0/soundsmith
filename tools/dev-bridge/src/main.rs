//! Serves `studio` over HTTP on this PC, so the screens can run in a normal
//! browser while they are being made. Only for development: it is not part of
//! the app that people install.
//!
//! `cargo run -p dev-bridge -- --game D:/some/game/copy`

use anyhow::{anyhow, bail, ensure, Context, Result};
use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Arc;
use studio::{Problem, Reply, Studio};
use tiny_http::{Header, Method, Request, Response, Server};

const PORT: u16 = 7878;
/// Where Vite serves the screens.
const SCREENS: [&str; 2] = ["http://localhost:5173", "http://127.0.0.1:5173"];
/// Packs are small. Anything larger is a mistake.
const MOST_BODY: u64 = 64 << 20;

type Answer = Response<Box<dyn Read + Send>>;

fn main() -> Result<()> {
    let (mut game, mut port) = (None, PORT);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--game" => game = Some(PathBuf::from(args.next().context("--game needs a folder")?)),
            "--port" => port = args.next().and_then(|p| p.parse().ok()).context("--port needs a number")?,
            _ => bail!("unknown option {arg}. There are --game <folder> and --port <number>"),
        }
    }
    // The real data folder is only used when it is asked for by name.
    let data = std::env::var_os("SOUNDSMITH_DATA").map(PathBuf::from);
    let data = data.unwrap_or_else(|| std::env::temp_dir().join("Soundsmith-dev"));
    let studio = Arc::new(Studio::new(data, game));
    let server = Server::http(("127.0.0.1", port)).map_err(|e| anyhow!("could not listen on port {port}: {e}"))?;
    println!("Listening on http://127.0.0.1:{port}, with data in {}", studio.data_folder().display());
    for request in server.incoming_requests() {
        let studio = studio.clone();
        std::thread::spawn(move || serve(request, port, &studio));
    }
    Ok(())
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).unwrap_or_else(|_| Header::from_bytes("X-Note", "bad header").unwrap())
}

fn find(request: &Request, name: &str) -> Option<String> {
    request.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.to_string())
}

fn answer(status: u16, kind: &str, body: Vec<u8>) -> Answer {
    let len = body.len();
    let answer: Answer =
        Response::new(status.into(), vec![header("Content-Type", kind)], Box::new(Cursor::new(body)), Some(len), None);
    // In one piece: browsers can get stuck on models of several MB sent in chunks.
    answer.with_chunked_threshold(usize::MAX)
}

fn failed(e: &anyhow::Error) -> Answer {
    let text = serde_json::to_vec(&Problem::from(e)).unwrap_or_default();
    answer(400, "application/json", text)
}

fn serve(mut request: Request, port: u16, studio: &Studio) {
    let origin = find(&request, "Origin");
    let mut answer = match allowed(&request, port, origin.as_deref()) {
        Ok(()) => handle(&mut request, studio).unwrap_or_else(|e| failed(&e)),
        Err(e) => answer(403, "text/plain", e.to_string().into_bytes()),
    };
    if let Some(origin) = origin.filter(|o| SCREENS.contains(&o.as_str())) {
        answer.add_header(header("Access-Control-Allow-Origin", &origin));
        answer.add_header(header("Access-Control-Allow-Methods", "GET, POST, OPTIONS"));
        answer.add_header(header("Access-Control-Allow-Headers", "Content-Type, Range"));
        answer.add_header(header("Access-Control-Max-Age", "600"));
    }
    answer.add_header(header("Vary", "Origin"));
    answer.add_header(header("Cache-Control", "no-store"));
    // The browser may have stopped waiting, which is fine.
    let _ = request.respond(answer);
}

/// Other websites must not be able to reach the player's files through this.
fn allowed(request: &Request, port: u16, origin: Option<&str>) -> Result<()> {
    let host = find(request, "Host").unwrap_or_default();
    // A website can point its own name at this PC, so the name is checked too.
    ensure!(["127.0.0.1", "localhost"].iter().any(|name| host == format!("{name}:{port}")), "wrong host");
    ensure!(origin.is_none_or(|o| SCREENS.contains(&o)), "only the app's own screens may use this");
    Ok(())
}

fn handle(request: &mut Request, studio: &Studio) -> Result<Answer> {
    let url = request.url().to_string();
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));
    match (request.method().clone(), path) {
        (Method::Options, _) => Ok(answer(204, "text/plain", vec![])),
        (Method::Post, _) if path.starts_with("/call/") => {
            let mut body = String::new();
            request.as_reader().take(MOST_BODY).read_to_string(&mut body)?;
            let args = if body.trim().is_empty() { serde_json::Value::Null } else { serde_json::from_str(&body)? };
            Ok(match studio.call(&path["/call/".len()..], args)? {
                Reply::Json(v) => answer(200, "application/json", serde_json::to_vec(&v)?),
                Reply::Bytes(b) => answer(200, "audio/wav", b),
            })
        }
        (Method::Get, "/file") => {
            let wanted = query.split('&').find_map(|p| p.strip_prefix("path=")).context("which file?")?;
            let wanted = PathBuf::from(decode(wanted)?);
            let open = studio.open_clip_file().filter(|f| *f == wanted).context("only the open clip can be read")?;
            send_file(File::open(&open)?, &open, find(request, "Range").as_deref())
        }
        _ => Ok(answer(404, "text/plain", b"nothing here".to_vec())),
    }
}

/// `%20` becomes a space, and so on.
fn decode(text: &str) -> Result<String> {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'%' => {
                let digits = [bytes.next().context("bad address")?, bytes.next().context("bad address")?];
                u8::from_str_radix(std::str::from_utf8(&digits)?, 16)?
            }
            b'+' => b' ',
            other => other,
        });
    }
    Ok(String::from_utf8(out)?)
}

/// The first and last byte asked for, like `bytes=100-199`, `bytes=100-` or `bytes=-100`.
fn range(text: &str, size: u64) -> Option<(u64, u64)> {
    let (from, to) = text.strip_prefix("bytes=")?.split_once('-')?;
    let last = size.checked_sub(1)?;
    let (from, to) = match (from, to) {
        ("", n) => (size.saturating_sub(n.parse().ok()?), last),
        (n, "") => (n.parse().ok()?, last),
        (n, m) => (n.parse().ok()?, m.parse::<u64>().ok()?.min(last)),
    };
    (from <= to).then_some((from, to))
}

/// Videos can only be moved around in when parts of them can be asked for.
fn send_file(mut file: File, path: &std::path::Path, asked: Option<&str>) -> Result<Answer> {
    let size = file.metadata()?.len();
    let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let kind = match ending.as_str() {
        "mp4" | "m4a" | "mov" => "video/mp4",
        "mkv" | "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        _ => "application/octet-stream",
    };
    let mut headers = vec![header("Content-Type", kind), header("Accept-Ranges", "bytes")];
    let (status, from, to) = match asked {
        None => (200, 0, size),
        Some(text) => {
            let Some((from, last)) = range(text, size) else {
                headers.push(header("Content-Range", &format!("bytes */{size}")));
                return Ok(Response::new(416.into(), headers, Box::new(Cursor::new(vec![])), Some(0), None));
            };
            headers.push(header("Content-Range", &format!("bytes {from}-{last}/{size}")));
            (206, from, last + 1)
        }
    };
    file.seek(SeekFrom::Start(from))?;
    Ok(Response::new(status.into(), headers, Box::new(file.take(to - from)), Some((to - from) as usize), None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        for (text, want) in [
            ("bytes=0-", Some((0, 99))),
            ("bytes=10-19", Some((10, 19))),
            ("bytes=90-500", Some((90, 99))),
            ("bytes=-5", Some((95, 99))),
            ("bytes=100-", None),
            ("bytes=9-3", None),
            ("lines=1-2", None),
        ] {
            assert_eq!(range(text, 100), want, "{text}");
        }
        assert_eq!(range("bytes=0-", 0), None);
    }

    #[test]
    fn addresses_are_decoded() {
        assert_eq!(decode("C%3A%5CMy+clip%20%C3%A9.mp4").unwrap(), "C:\\My clip é.mp4");
        assert!(decode("%4").is_err());
    }
}
