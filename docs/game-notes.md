# How GTA V plays guns, and what a pack can change

Everything here was found by reading the game's own files and by testing packs in the game, on GTA V Legacy build 3889 in December 2026. Points that were heard in the game are marked **heard**. The rest comes from the game's data.

## The files

A pack is two archives in `GTAV\x64\audio\sfx`:

| File | Holds |
|---|---|
| `WEAPONS_PLAYER.rpf` | 22 sound files with 122 sounds: the main layer of **your own** gunshots |
| `RESIDENT.rpf` | 16 sound files with 3,458 sounds: reloads, echoes, other players' guns, hits, headshots, footsteps |

The parts of `RESIDENT.rpf` that matter here:

| Sound file | Sounds | Used for |
|---|---|---|
| `weapons` | 516 | Reloads, echoes, tails, suppressed shots, other people's guns |
| `collision` | 787 | Headshots, body hits, falling bodies, objects, vehicles |
| `feet_materials` | 518 | Footsteps, one group per surface |
| `feet_resident` | 52 | Extra footstep layers |

FiveM reads both archives from the GTA V folder, so a pack goes there and not into FiveM's own folder. **heard**

The packs heard in FiveM were built before version 1.0.0. They changed pistols, a carbine, an SMG, headshots, footsteps, reloads and falling bodies. Built again with 1.0.0 from the same pack files, with stand-in sounds, the ones without edited or shortened sounds came out the same to the last byte. In the others only the audio of such sounds differed.

`RPF7` archives here use the game's NG encryption. The key depends on the archive's **name and exact size**, so encryption comes last, and a finished archive that is renamed no longer opens. The keys are read from the player's own `GTA5.exe`. This project contains no keys and no game files.

Sound files (`.awc`) have their own encryption on top. Files we change are written without it, which the game accepts **heard**. Files we do not touch keep their original bytes.

## Size limits

These were found the hard way: a test pack where `RESIDENT/weapons` had grown by 95 KB made every changed gun silent. **heard**

- A sound file inside `RESIDENT.rpf` must not be larger than the original.
- A sound file inside `WEAPONS_PLAYER.rpf` must not be larger than the largest original one, 383,588 bytes.

The builder makes room in this order: silenced sounds become very short; sounds that nothing in the game uses are silenced; the file's largest untouched sounds are stored at 32 kHz. Only then does it lower the quality of new sounds, then their length, and it says so.

## From gun to sound

`weapons.meta` names an audio item, the item in `game.dat151` lists sounds by role, and each of those is a tree in `sounds.dat54` that ends in sounds in an `.awc`.

**A shot is several layers at once:** the main shot, a mechanical layer, an echo and a far-off report. Left and right are often separate sounds, with one half in `WEAPONS_PLAYER` and its partner in `RESIDENT/weapons`.

**Automatic guns have different sounds for the first shot, every later shot and the end of a burst.** Each of those plays two to four sounds. Putting a full gunshot in every slot would stack them and fire a phantom shot when the trigger is released. The gun map picks slots so that a new shot plays once per start in each ear, and the builder silences the rest. A sound is never silenced if a gun you did not change needs it. About a dozen guns use their shot sound at the end of a burst as well, so the game may play it once more. A pack cannot avoid that.

**The sound of automatic fire has a speed of its own.** Its item in `sounds.dat54` (type 9) says how many milliseconds lie between two starts, and the game keeps starting it for as long as the trigger is held, whatever the bullets do. Each start rings out over the next, which makes the roar. The times have nothing to do with `TimeBetweenShots`:

| Gun | Bullets | Sound |
| --- | --- | --- |
| Assault Rifle | 158 ms | 77 ms |
| Carbine Rifle | 135 ms | 86 ms |
| Advanced Rifle | 120 ms | 86 ms |
| Micro SMG | 100 ms | 55 ms |
| Combat MG | 108 ms | 107 ms |

Suppressed fire has times of its own. A sound in a pack follows them too: on the Assault Rifle it starts about twice for every bullet. The echo is an item of the same type with a limit of 5 starts, so a burst has one echo that is longer than that of a single shot. The Range plays it all this way. Two things are not in the data and are a guess: that the echo starts when the trigger is let go, and that a quick tap is one start.

**Guns share sounds.** Pistol, Pistol Mk II and Machine Pistol use one identical main sound, so no pack can give them different ones. The app shows such guns as one group. Other guns share only a layer, and the app says which.

**The vanilla layers under a shot are shared by almost every gun.** One pistol echo is used by 60. "Clean shot" removes those layers, and therefore changes other guns too.

**Some guns cannot be changed.** The main shot of most DLC guns, such as Heavy Revolver and Military Rifle, is in a DLC archive outside these two files. The app lists them as fixed and says why.

## Everything else

**Headshots.** Every kind of clothing leads to one set of bullet sounds, with a `head` entry. It plays one of three sounds, `BREAK_4`, `BREAK_8` or `BREAK_11`, over some flesh layers. The other eight `BREAK` sounds are bones breaking in fights. Many packs fill all eleven, which wastes space. All guns use the same `head` entry, so snipers cannot have a headshot of their own.

**Falling bodies.** `BODY_5` to `BODY_13` play when a body lands. They share a size limit with headshots, so a long ragdoll sound leaves less room for headshots.

**Body hits.** `torso`, `arms` and `legs` share eight variants in `collision`. They play on nearly every hit, so a loud one gets tiring. The game also plays them under every headshot.

**Reloads.** Every gun has named steps: magazine out, magazine in, shells, and the slide, bolt or pump. Classes share them widely, so the app sets them per class. Pump and bolt sounds also play after firing. The pump of your own shotguns is part of their shot, so the shotgun `action` slot mostly changes what you hear from others. Hand sounds are shared by every gun and are left alone.

**Footsteps.** 16 kinds of shoe and 441 surfaces point into `feet_materials`. Nothing in the data sets the player apart, so a footstep change applies to everyone you hear. The same sounds are used for climbing and by some animals and objects. The game's own steps only reach about -8 dB however far they are turned up; louder steps need denser recordings.

**Other players' guns.** These are built from about 160 layers in `RESIDENT/weapons`, shared between classes and with the layers under your own shots. That is why the app offers a volume per class and no sounds of your own.

**Echo, distance and rooms.** Three small groups of sounds in `RESIDENT/weapons` are added to the shots of nearly every gun: 3 echoes, 6 far-off reports that are also the tail of your own shots, and 6 room sounds. Suppressed shots are built from 9 more, which some rifles play 10 to 15 semitones higher.

**Bullets.** 167 surfaces name the sounds a bullet makes on them. Grass, sand, gravel and soil use a dull thud that is also heard when things fall, so the app leaves it alone. Bullets that miss you have a set of their own with 27 sounds. Empty shells bounce with 28.

**Kill sounds.** The game has no separate sound for a kill that we could find, so a pack cannot tell a kill from a hit.

## What was not found

- What one of the listener categories means. It is only known by number.
- Which weapon entry the game uses for other online players: the one for characters it controls, or a copy of yours. Previews go through both.
- The shot sounds of Up-n-Atomizer, Widowmaker and Unholy Hellbringer.
- A way to change DLC guns without a third file.
