//! The same pipeline as the app, from a terminal.

mod game;
mod packs;
mod sounds;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};
use game::Game;
use pack_builder::backup::ensure_own_folder;
use sound_engine::Kind;
use std::path::PathBuf;
use studio::Problem;

/// Build and install sound packs for FiveM and GTA V.
#[derive(Parser)]
#[command(name = "soundsmith", version)]
struct Cli {
    #[command(flatten)]
    paths: Paths,
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct Paths {
    /// GTA V folder, the one with GTA5.exe [default: found automatically]
    #[arg(long, global = true)]
    game: Option<PathBuf>,
    /// Where the original game files are kept, outside the game [default: backup in the app's data folder]
    #[arg(long, global = true)]
    backup: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// Build a pack from a pack.json. Does not touch the game
    Build {
        pack: PathBuf,
        /// Where the finished files go [default: a folder for this pack in finished, in the app's data folder, which keeps the last three]
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Copy a built pack into the game
    Install {
        /// A folder or a zip with the finished files [default: the last pack that was built]
        pack: Option<PathBuf>,
    },
    /// Put the original game files back
    Restore,
    /// Show whether the game has original or modified sounds
    Status {
        /// Folder with the finished files to compare with [default: the pack that was installed last]
        pack: Option<PathBuf>,
    },
    /// Show what someone's finished pack changes
    Open {
        /// A zip, a folder, or one .rpf
        pack: PathBuf,
        /// Also save its new sounds as WAV files in this folder
        #[arg(long, value_name = "FOLDER")]
        save: Option<PathBuf>,
        /// Also write it as a pack.json that can be edited, with its sounds in a folder beside it
        #[arg(long, value_name = "PACK.JSON")]
        to: Option<PathBuf>,
    },
    /// Write a pack to one file to share
    Export {
        /// A pack.json
        pack: PathBuf,
        /// A name ending in .soundpack for people with the app, or in .zip for finished game files
        out: PathBuf,
    },
    /// List the popular and built-in sounds
    Sounds {
        /// Only this kind: guns, headshots, hits, ragdoll, footsteps, reloads or other
        #[arg(long, value_parser = sounds::kind)]
        kind: Option<Kind>,
    },
    /// Save a sound as a WAV file, with its edits and layers
    Render {
        /// A path, an id such as builtin:guns/Name, or a source as JSON
        sound: String,
        /// The new WAV file
        out: PathBuf,
    },
    /// Make a new sound from nothing
    Forge {
        /// The kind of sound to make. A wrong name lists them all
        model: String,
        /// The new WAV file
        out: PathBuf,
        /// Another number gives another variation
        #[arg(long, default_value_t = 1)]
        seed: u32,
        /// Moves a slider, from 0 to 1. Can be used many times
        #[arg(long = "set", value_name = "KEY=VALUE", value_parser = sounds::setting)]
        settings: Vec<(String, f32)>,
    },
    /// List the copies of GTA V on this PC
    Find,
    /// List the guns, whether they can be changed, and which share a sound
    Guns {
        /// Print everything as JSON
        #[arg(long)]
        json: bool,
    },
    /// List the sound files in an archive
    Inspect {
        /// An .rpf with sounds, under its own name
        archive: PathBuf,
    },
    /// Check that every original sound file survives reading and writing
    Selftest,
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("{}", Problem::from(&e).message);
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    let data = studio::default_folder();
    if let Some(folder) = &cli.paths.backup {
        ensure_own_folder(folder)?;
    }
    let backup = cli.paths.backup.unwrap_or_else(|| data.join("backup"));
    let game = || Game::find(cli.paths.game.as_deref(), &backup, &data);
    match cli.command {
        Command::Build { pack, out } => packs::build(&game()?, &pack, out),
        Command::Install { pack } => packs::install(&game()?, pack),
        Command::Restore => packs::restore(&game()?),
        Command::Status { pack } => packs::status(&game()?, pack),
        Command::Open { pack, save, to } => packs::open(&game()?, &pack, save.as_deref(), to.as_deref()),
        Command::Export { pack, out } => packs::export(&game, &data, &pack, &out),
        Command::Sounds { kind } => sounds::list(kind),
        Command::Render { sound, out } => sounds::render(&game, &data, &sound, &out),
        Command::Forge { model, out, seed, settings } => sounds::forge(model, seed, settings, &out),
        Command::Find => game::list(),
        Command::Guns { json } => game::guns(&game()?, json),
        Command::Inspect { archive } => game::inspect(&game()?, &archive),
        Command::Selftest => game::selftest(&game()?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn options_make_sense() {
        Cli::command().debug_assert();
    }

    #[test]
    fn old_and_new_commands_are_understood() {
        for line in [
            "build pack.json --out x --game D:/GTAV --backup b",
            "install",
            "install out",
            "restore",
            "status",
            "open a.zip --save x --to y/pack.json",
            "export pack.json a.soundpack",
            "sounds --kind guns",
            "render builtin:guns/Deep a.wav",
            "forge rifle a.wav --seed 7 --set body=0.5 --set tail=1",
            "find",
            "guns --json",
            "inspect RESIDENT.rpf",
            "selftest",
        ] {
            let words = std::iter::once("soundsmith").chain(line.split(' '));
            assert!(Cli::try_parse_from(words).is_ok(), "{line}");
        }
        assert!(Cli::try_parse_from(["soundsmith", "forge", "rifle", "a.wav", "--set", "body"]).is_err());
        assert!(Cli::try_parse_from(["soundsmith", "sounds", "--kind", "cars"]).is_err());
    }
}
