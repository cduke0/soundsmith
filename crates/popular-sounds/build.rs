//! Puts every sound file inside the program.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

fn main() -> io::Result<()> {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("sounds");
    println!("cargo::rerun-if-changed=sounds");
    let mut code = String::from("&[\n");
    for pack in inside(&root)?.iter().filter(|p| p.is_dir()) {
        println!("cargo::rerun-if-changed={}", pack.display());
        for file in inside(pack)?.iter().filter(|f| f.extension().is_some_and(|e| e == "flac")) {
            let name = format!("{}/{}", last(pack), last(file));
            writeln!(code, "({name:?}, include_bytes!({:?})),", file.display().to_string()).unwrap();
        }
    }
    code.push(']');
    fs::write(PathBuf::from(env::var("OUT_DIR").unwrap()).join("files.rs"), code)
}

/// In the same order on every PC, so that the same code makes the same program.
fn inside(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut all = fs::read_dir(folder)?.map(|f| Ok(f?.path())).collect::<io::Result<Vec<_>>>()?;
    all.sort();
    Ok(all)
}

fn last(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}
