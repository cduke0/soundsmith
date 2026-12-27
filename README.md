<div align="center">

<img src="docs/media/logo.svg" width="84" height="84" alt="Soundsmith logo: five bars of a gunshot, orange, yellow and blue" />

# Soundsmith

**Sound packs for FiveM and GTA V, made in minutes.**

Pick a sound for a gun, shape it, hear it the way the game will play it, and install it with one click.<br />The original sounds come back just as easily.

[![Check](https://github.com/cduke0/soundsmith/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/cduke0/soundsmith/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/cduke0/soundsmith?label=release&color=ff5c38)](https://github.com/cduke0/soundsmith/releases)
[![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-ffc04a)](#install)
[![MIT licence](https://img.shields.io/badge/licence-MIT-86dcf2)](#licence)

[Download](https://github.com/cduke0/soundsmith/releases/latest) · [How it works](#how-it-works) · [What it does](#what-it-does) · [Good to know](#good-to-know) · [Contributing](CONTRIBUTING.md)

<br />

<a href="docs/media/demo.mp4"><img src="docs/media/demo.webp" width="100%" alt="A gunshot is picked from the Popular tab, dropped on the Carbine Rifle, given more bass and a shorter tail, fired in the Range and installed." /></a>

<sub><a href="docs/media/demo.mp4">Watch it with sound</a></sub>

</div>

<br />

## Why Soundsmith

- **Sounds people already love.** The **Popular** tab has 167 sounds out of six well-known packs, next to 334 the app makes itself. Put one on a gun, or take a whole pack in one click.
- **You hear it before you play it.** Fire any gun in the 3D **Range**, at its real speed, close, far, indoors or suppressed. What you hear is what goes in the game.
- **Easy to undo.** The app keeps a checked copy of your original files, tests every pack before it goes in, and puts everything back with one button.
- **It's free, and stays free.** No account, no licence key, no ads. The code is right here.

## Install

1. Download `Soundsmith-<version>-setup.exe` from the [latest release](https://github.com/cduke0/soundsmith/releases/latest) and run it.
2. Open Soundsmith. It finds your game and makes a copy of the original sounds.
3. Make a pack and press **Install**. Close GTA V and FiveM first.

You need Windows 10 or 11 and GTA V Legacy. FiveM uses the same files.

The installer isn't code-signed, so Windows may say "Windows protected your PC". Choose **More info**, then **Run anyway**. Every release lists the installer's SHA-256 in `SHA256SUMS.txt` if you want to check it first.

Soundsmith keeps itself up to date from this repository's releases. A new version downloads in the background, is checked against the project's signature, and goes in when you restart the app. You can turn that off in **Settings**.

> [!TIP]
> Are your game's sounds changed by another pack already? Verify the game files in Steam, Epic or the Rockstar launcher first, or point the app to a copy of the originals.

## How it works

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/how-it-works-dark.svg" />
  <img src="docs/media/how-it-works-light.svg" width="100%" alt="Pick a sound from popular packs, the built-in library, your own files or a video. Shape it with trim, tone, punch, layers and room. Hear it in the Range at the gun's real speed. Install it with one click, and restore the original with another." />
</picture>

## What it does

![The workbench with a whole pack on: every gun with its sound, and the Popular tab beside it](docs/images/workbench.webp)

- **Every sound that matters.** All seven gun classes, headshots, body hits, falling bodies, reloads, footsteps and other players' guns. The app reads your own game to find out which sounds each gun really plays, and tells you when two guns share one.
- **A real sound editor.** Trim and fade on a waveform, then use volume, punch, drive, pitch, low cut, bass, middle, treble, high cut, room and noise removal. Stack sounds, and give a gun several versions so that shots don't all sound alike.
- **Colours you can read.** Orange is low, yellow is middle, blue is high. You can see that a shot is boomy or sharp before you play it.
- **The Forge.** Make a gunshot, headshot, reload or footstep from nothing with a handful of controls.
- **Sounds from clips.** Drop in a video. The app finds the shots and cuts them out for you. Links work too if you have [yt-dlp](https://github.com/yt-dlp/yt-dlp).
- **Other packs.** Open a finished pack from a folder, a zip or the game files, listen to what it changes, and keep the parts you like.

### The Range

![The Range: a carbine firing at the docks at night in the rain, with every shot and hit drawn as a waveform below](docs/images/range.webp)

Stand in a bunker or on the docks at night, with the gun in your hands and somebody walking up to you. Hold the mouse button to fire at the gun's real speed. Hits, headshots, falls, steps and reloads sound the moment you see them, and every shot runs along the walls in the colours of its sound. Compare your pack with the original, or play a whole fight. The guns, people and places come out of your own game.

## Good to know

- **Server rules come first.** Some servers don't allow loud footsteps or changed sounds, and servers in the strictest pure mode refuse changed game files. Check before you join.
- **Some guns can't be changed.** Most guns from later updates keep their shots in other game files. The app shows them and says why. [How GTA V plays guns](docs/game-notes.md) has the details.
- **Footsteps change for everyone you hear.** The game has no separate sounds for your own steps.
- **After a game update,** install your pack again.
- **Dropping files doesn't work as administrator.** Windows blocks it. Use the **Add sounds** button, or start the app normally.
- **Before you uninstall,** press **Restore original**, or your pack stays in the game.

## Privacy

Soundsmith has no account and no tracking, and sends nothing about you or your PC. It goes online for two things: to look for a new version on GitHub, which you can turn off, and to fetch a video when you paste a link.

Your packs, sounds and the copy of the original files are in `%USERPROFILE%\Soundsmith`. The originals take up to 160 MB for each version of the game. Uninstalling leaves that folder alone.

Found a security problem? See [SECURITY.md](SECURITY.md).

## Command line

`soundsmith` does the same from a terminal. It is in `soundsmith-command-line-<version>.zip` with every release.

```powershell
soundsmith guns                     # which guns can change, and which share a sound
soundsmith sounds                   # every popular and built-in sound
soundsmith build my-pack.json       # make the game files without touching the game
soundsmith install                  # put them in the game
soundsmith restore                  # bring the original sounds back
```

[The pack format](docs/pack-format.md) explains the file.

## Build it yourself

You need Windows 10 or 11, [Rust](https://rustup.rs) 1.97 or newer and [Node](https://nodejs.org) 22 or newer.

```powershell
cd app/ui
npm install
npm run tauri dev                  # the app, with changes showing as you make them
npm run tauri build                # the installer
```

| Path | What it is |
|---|---|
| `app/ui` | The screens, in React and TypeScript, with the Range in three.js |
| `app/src-tauri` | The window and the updater |
| `crates/studio` | Everything the screens can ask for |
| `crates/pack-builder` | Turns a pack into finished game files, checks and installs them |
| `crates/sound-engine` | Reads, edits, mixes and measures sounds |
| `crates/sound-forge` | Makes sounds from nothing, and the built-in library |
| `crates/popular-sounds` | The sounds behind the Popular tab |
| `crates/gta-*`, `crates/gun-map` | Read the game's archives, sounds and models |
| `cli` | The command line tool |
| `docs` | [How it fits together](docs/architecture.md), [the look](docs/design.md), [the game](docs/game-notes.md), [releasing](docs/releasing.md) |

## Contributing

Bugs, sounds, code and knowledge about the game are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

The code is [MIT](LICENSE). The app is built with [other open-source software](THIRD-PARTY.md).

The built-in sounds are free to use in any pack, with no credit needed. The **Popular** sounds belong to the people who made those packs, and are [listed with their names](crates/popular-sounds/README.md). If one is yours and you want it credited differently or taken out, [open an issue](https://github.com/cduke0/soundsmith/issues/new/choose).

Soundsmith is a fan project. It is not made, approved or supported by Rockstar Games, Take-Two or Cfx.re, and it contains none of their files.
