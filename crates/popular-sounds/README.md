# Popular sounds

The sounds behind the **Popular** tab. They come out of six sound packs that people already use for FiveM and GTA V. In the app each pack has a name that says how it sounds. This is where they really come from:

| In the app | Made from | Folder |
|---|---|---|
| Live Fire | Realistic Gun Sounds | `sounds/live-fire` |
| Headliner | FEIN by JHITTX | `sounds/headliner` |
| Quick Draw | Okay Lad | `sounds/quick-draw` |
| Clean Slate | Gallum Soundpack | `sounds/clean-slate` |
| Bone Dry | Smurk New Soundpack | `sounds/bone-dry` |
| Heavyweight | Tyrell | `sounds/heavyweight` |

**These sounds are not covered by the project's MIT licence.** They belong to the people who made them. The code in this folder is MIT, like the rest.

Did you make one of these, and want your sounds credited differently or taken out? Open an issue and it will be done.

## What is in here

- `sounds/list.json` says what every sound is for, and what goes on which gun when somebody puts the whole pack on. A sound that is in several packs is listed once, under the oldest.
- The `.flac` files are lossless copies. Sounds that turned out to be the game's own, or an older version of them, were left out.

To take a pack out, delete its folder and its part of `list.json`. The tests say if anything still uses it.
