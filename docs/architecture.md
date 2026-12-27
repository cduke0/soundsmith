# How Soundsmith is put together

```
crates/
  gta-archive    reads and writes the game's archives (.rpf), with the keys from the player's own GTA5.exe
  gta-audio      reads and writes sound containers (.awc)
  gta-models     reads the models, textures and animations that the Range shows
  gun-map        works out from the game's data which sounds each gun, reload and hit plays
  sound-engine   decodes files, applies edits, mixes layers, measures sounds
  sound-forge    makes sounds from scratch, and holds the built-in library
  popular-sounds sounds out of well-known packs, credited in its README
  pack-builder   turns a pack into finished game files, checks them, installs them, and opens other packs
  studio         everything the screens can ask for, with no window attached
app/
  src-tauri      the window. A thin shell around studio, which also updates the app
  ui             the screens, in React and TypeScript
tools/
  dev-bridge     serves studio over HTTP on this PC, so the screens can run in a browser while developing
cli/             the same pipeline from a terminal
```

`app/ui/src/lib/api.ts` lists every command between the screens and `studio`. Both sides follow it.

## Rules that must hold

- The app never ships game files or keys. Keys are read from the player's `GTA5.exe`. Built-in sounds are made by `sound-forge`. The sounds in `popular-sounds` come out of well-known packs, belong to their makers, and are credited in its README. None of them may be a sound of the game.
- Nothing is written to the game folder except by `pack_builder::install`, and only after a checked backup of the originals exists.
- The originals are kept per version of the game, which is named after its `GTA5.exe` (`pack_builder::backup` describes the folder). Those of another version are never installed or put back. An original that is replaced in the backup moves to `before-update`, where nothing is ever overwritten.
- A file the player could not get back is never replaced. When the app cannot tell a game update from a pack, it stops and lets the player choose (`backup::Unsure`). A file it could not test counts as neither an original nor a pack, and is left alone (`vanilla::NotTested`).
- Game files that a downloaded pack did not change are left out. So are the game's own files of another version, and then the player is told.
- Only one program changes the game at a time, the app or the command line (`install::alone`).
- Every finished archive is opened again and compared sound by sound with what was asked for. A failed check stops the install.
- The same Rust code makes the preview and the pack, so what you hear is what gets installed.
- The app goes online for two things: to look for a new version of itself (`app/src-tauri/src/update.rs`, which the player can turn off), and for a link the player pasted, with their own yt-dlp. It never sends anything about them.
- A new version of the app only goes in when it was signed with the update key, and never while files are being written ([how it updates](releasing.md#how-the-app-updates)).
- Source sounds are never changed. Edits are settings, applied when needed.
- Models, textures and animations are read from the player's game when the Range asks for them. Only a list of where they are is kept on disk, never the things themselves.

## The scene in the Range

`app/ui/src/views/range/gunfire.ts` decides what is heard and when, on the sound clock. It tells a `Watcher` a little before each moment, and the scene shows it. Automatic guns have two clocks while the trigger is held, one for the bullets and one for the sound, because the game has two (see [game notes](game-notes.md)). The sound never waits for the picture, and the Range works without one: no WebGL, or a game without the models, leaves the scope alone on the screen.

The scene is in `range/scene`, and is only loaded by those who open the Range:

- `show.ts` keeps it running: draws less when nothing happens, and lets go of it 90 seconds after the page was left. It loads one thing at a time: what was asked for last wins, and calls off the rest. `sharpness.ts` chooses how many pixels are drawn: more than the screen has on a quick graphics card, fewer on a slow one.
- `scene.ts` is the player: aiming, shots and what they hit. `viewmodel.ts` is the hands and the gun (where the sights are is measured from the shape of the gun, because no name in the models tells), `target.ts` the one who gets shot at, `effects.ts` flashes, sparks, smoke, cases and holes.
- `stage.ts` puts a place together from `settings.ts` where nobody sees it, keeps it, and draws it. `walls.ts` finds what a bullet hits. `light.ts` works out the light of all lamps once, in a grid in space, which then lights everything for the price of one look-up. It also draws the waves of sound.
- `game.ts` and `wire.ts` read what `gta-models` sends. `crates/gta-models/src/wire.rs` describes the format.

Loading must never hold up the page, so firing and the lists work meanwhile:

- `work.ts` cuts long work into turns of a few milliseconds. Whatever takes longer is written as a generator that yields.
- `programs.ts` has the graphics card build all its programs side by side before anything is drawn, sends the textures a few at a time, and draws the first pictures in the dark. A program that is only built when it is first drawn stops the page until it is done, and so does any question to a card that is busy. New materials and passes have to be part of the picture that `RangeScene.finish` prepares.
- `range/loading.ts` adds up how far each step is, and `Cover.tsx` shows it. The very first look through a game is told by the command `models_progress`. A change of guns has no cover: the old gun stays until the new one is ready.

## Words

- **Target**: what a change is for. A gun id (`WEAPON_PISTOL`), a class (`class:pistols` in the screens) or a slot.
- **Slot**: a named place for sounds that is not one gun: `headshot`, `ragdoll`, `footsteps`, `reload/<class>/<part>`, `others/<class>`, `effect/<name>`, a whole file such as `RESIDENT/explosions`, or `PAIN`.
- **Source**: one finished sound: a sound id, alone, with an edit, or several layers with an edit each.
- **Take**: one way the game may play an event, with its random choices made.

## When changes meet

Guns share sounds, so two changes can want the same one. The more specific change wins, in this order: gun shots, then `headshot`, `ragdoll` and `footsteps`, then reloads, then effects, then single sounds picked with `only`, then other players' guns (those picked with `only` before the whole class), then whole files. Among equals, the last one in the pack wins.
