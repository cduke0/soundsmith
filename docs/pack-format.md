# The pack file

A pack is a JSON file with a name and a list of changes. The app saves its packs this way, `soundsmith build` reads them, and a shared `.soundpack` file is a zip with one of these (`pack.json`) and its sounds in a folder called `sounds`, used as `sounds/shot.wav`.

```json
{
  "format": 1,
  "name": "My pack",
  "changes": [
    { "gun": "Combat Pistol", "sounds": ["shot.wav"], "clean_shot": true },
    { "class": "rifles", "sounds": ["builtin:guns/Battle Worn"], "clean_shot": true },
    { "slot": "headshot", "sounds": [{ "file": "dink.wav", "edit": { "volume_db": -2, "pitch": 1.5 } }] },
    { "slot": "footsteps", "gain_db": 6 },
    { "slot": "others/pistols", "gain_db": -4 },
    { "slot": "ragdoll", "mute": true }
  ]
}
```

| Key | Value |
|---|---|
| `format` | The version of this format, a whole number. It is 1, and `.soundpack` files always say so. Without it, or with 0, the file is read as version 1. A file with a higher number is from a newer version of the app and is refused |
| `name` | What the pack is called. Needed |
| `changes` | The list of changes. The order only matters when two of them are for the same thing: the later one wins |

A key that is not on this page is refused, with its name, so a spelling mistake cannot go unnoticed. The file is UTF-8 text, with or without a byte order mark.

## What to change

Each change has exactly one of these:

| Key | Value |
|---|---|
| `gun` | A name such as `Combat Pistol`, or an id such as `WEAPON_COMBATPISTOL`. `soundsmith guns` lists them |
| `class` | `pistols`, `smgs`, `rifles`, `shotguns`, `snipers`, `machine_guns` or `heavy` |
| `slot` | One of the slots below |

| Slot | What it is |
|---|---|
| `headshot`, `ragdoll`, `footsteps` | A bullet hitting a head, a body landing, steps on every surface |
| `reload/<class>/<part>` | `mag_out`, `mag_in` or `action` (slide, bolt or pump) |
| `effect/<name>` | Other groups the app finds in the game, such as body hits. The app lists them |
| `others/<class>` | Other players' guns. Volume only |
| `PAIN` | Every scream and groan, in `PAIN.rpf`. Volume only. A changed `PAIN.rpf` has not been tried in FiveM yet |
| `RESIDENT/<file>`, `WEAPONS_PLAYER/<file>` | A whole sound file of the game |

`only` limits a slot to some of its sounds, by name or by id: `"only": ["BREAK_4", "0x108FBF4A"]`. It works for every slot but `PAIN`. For `others/<class>` and whole files, it wins over a change without `only`.

When two changes want the same sound, the more specific one wins. [architecture.md](architecture.md) has the order.

## What to do with it

Exactly one of these:

| Key | Meaning |
|---|---|
| `sounds` | New sounds. With more than one, the game picks between them |
| `mute` | `true` for silence |
| `gain_db` | The game's own sound, louder or quieter, from -60 to 24. Slots only |

`"clean_shot": true` on a gun also silences the extra layers GTA plays under its shot. Nearly every gun shares those layers, so other guns lose them too.

## Sounds

A sound is a sound id, or `{ "file": <id>, "edit": {…} }`, or several layers:

```json
{
  "layers": [
    { "file": "crack.wav" },
    { "file": "boom.wav", "at": 0.02, "edit": { "volume_db": -6, "low_cut": 60 } }
  ],
  "edit": { "punch": 0.3 }
}
```

`at` is how many seconds the layer waits, from 0 to 10. A sound can have up to 24 layers. The outer `edit` applies to the finished mix.

| Sound id | What it is |
|---|---|
| `shot.wav`, `C:/sounds/shot.mp3` | A file, relative to the pack file or complete. WAV, MP3, OGG, FLAC, M4A, or a video |
| `builtin:guns/Battle Worn` | A built-in sound. `builtin:footsteps/<name>/2` is one step of a set |
| `popular:guns/Bone Dry Carbine Rifle/2` | The same for a sound out of a well-known pack |
| `forge:{…}` | A recipe for a sound made by the Forge |
| `my:headshots/Coin.wav` | A file in the library of the person who made the pack |
| `game:resident/weapons/108FBF4A` | A sound out of the player's own game. Nothing is copied into the pack |

## Edits

Everything is optional. A value outside its range is refused. Settings are applied in this order:

| Key | Meaning | Range |
|---|---|---|
| `start`, `end` | The part to use, in seconds. Where it cuts into the sound, the edge gets a tiny fade (1 ms in, 5 ms out) so that it does not click | |
| `clean` | Removes steady background noise | 0 to 1 |
| `reverse` | Plays it backwards | `true` or `false` |
| `pitch` | Semitones. Higher is also shorter, like a tape | -24 to 24 |
| `low_cut`, `high_cut` | Removes everything below or above this many Hz. 0 is off | 0 to 24000 |
| `bass_db`, `mid_db`, `treble_db` | Tone | -24 to 24 |
| `punch` | Below 0 softens the attack, above 0 sharpens it | -1 to 1 |
| `drive` | Saturation | 0 to 1 |
| `room` | Adds the sound of a room | 0 to 1 |
| `fade_in`, `fade_out` | Seconds | 0 to 600 |
| `loudness_db` | Brings the loudest moment to this level, in dB below full scale. It never turns a sound up by more than 36 dB, and leaves silence alone | -120 to 12 |
| `volume_db` | Volume, last | -120 to 60 |

A limiter runs at the end, so nothing clips.

## Limits

A pack over one of these is refused, with a message that says why.

| What | Limit |
|---|---|
| A sound or video file | 30 minutes, or 15 at 96 kHz |
| A finished sound, after its edits | 60 seconds |
| All new sounds of a pack together | 30 minutes at 48 kHz. The same sound used twice counts once |
| `pack.json` in a `.soundpack`, or opened in the app | 16 MB |
| One sound in a `.soundpack` | 200 MB |
| All sounds in a `.soundpack` | 1 GB, and 5000 files |

The game has far less room than that. Each of its sound files has to stay about as large as it was, so new sounds are stored at a lower quality or cut shorter where they do not fit. `soundsmith build` and the app say when that happens.
