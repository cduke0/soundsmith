# Contributing

Bug reports, sounds, game knowledge and code are all welcome.

## Set up

You need Windows 10 or 11, [Rust](https://rustup.rs) 1.97 or newer and [Node](https://nodejs.org) 22 or newer. To hear anything from the game you also need GTA V Legacy.

```powershell
cd app/ui
npm install
npm run tauri dev
```

To work on the screens in a normal browser, with its developer tools, run the backend by itself and open <http://localhost:5173>:

```powershell
cargo run -p dev-bridge -- --game "D:\copy of\Grand Theft Auto V"
```

```powershell
cd app/ui; npm run dev
```

**Use a copy of the game folder for this.** Installing a pack writes to the folder you give it. The copy only needs `GTA5.exe`, `x64w.rpf`, `update\` and `x64\audio\`. To see the scene in the Range, it also needs `x64a.rpf` to `x64v.rpf`.

## Before you open a pull request

```powershell
cargo fmt --all --check
```

```powershell
cargo clippy --workspace --all-targets -- -D warnings
```

```powershell
cargo test --workspace
```

```powershell
cd app/ui; npm run check; npm test
```

Tests that need the game are skipped unless `SOUNDSMITH_TEST_GAME` points to a game folder. Run them if you touch `gta-archive`, `gta-audio`, `gta-models`, `gun-map`, `pack-builder` or `studio`:

```powershell
$env:SOUNDSMITH_TEST_GAME = "D:\copy of\Grand Theft Auto V"; cargo test --workspace
```

The test `installs_and_restores` also needs an original `PAIN.rpf`. Point `SOUNDSMITH_TEST_PAIN` to the one in the copy, in `x64\audio\sfx`.

### Titles

A pull request becomes one commit on `main`, with its title as the message. The next version is worked out from those, so the title starts with the kind of change: `feat(range): add a tunnel`, `fix: keep the name of a pack`. The part in brackets may be left out.

| Kind | For | Starts a release |
|---|---|---|
| `feat` | something new for players | yes, 1.1.0 |
| `fix`, `perf`, `revert` | something that works again, is faster, or was taken back | yes, 1.0.1 |
| `refactor`, `docs`, `test`, `build`, `ci`, `style`, `chore` | what players do not notice | no |

If players will notice your change, tell them in `CHANGELOG.md`, under `## Next` at the top. Add that heading if it is not there. The app shows this text when it updates, so write it for a player. Leave the version numbers alone, they change by themselves. [docs/releasing.md](docs/releasing.md) has the rest.

[docs/architecture.md](docs/architecture.md) explains how the code is divided, [docs/design.md](docs/design.md) how the app should look and sound in words, and [docs/game-notes.md](docs/game-notes.md) what is known about the game.

## Rules that are not negotiable

- **Never commit game files, keys or sounds taken from the game.** This includes test data. Built-in sounds are made by code in `sound-forge`.
- **Sounds out of someone's pack only go in `crates/popular-sounds`,** with the maker credited in its [README](crates/popular-sounds/README.md), and only if they are fine with it.
- **A pack must never break the game.** Anything that writes game files keeps the size limits, checks the result, and can be undone.
- **Say what really happens.** If changing one gun changes another, or something could not be tested, the app says so.

## Sharing what you find in the game

If you learn something about how the game plays sounds, add it to `docs/game-notes.md` with how you found it, and whether you heard it in the game or only read it in the data.
