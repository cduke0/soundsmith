# How Soundsmith looks and speaks

## The idea

The app is a sampler: every gun is a pad, and the pack is a kit. The chassis is grey and quiet. **Colour belongs to sound**: orange is low, yellow is middle, blue is high, in every waveform, meter and scope. You can see that a shot is boomy or sharp before you hear it.

## Colour

- All colours come from `app/ui/src/styles/tokens.css`. No other hex values in components, except where a canvas needs the three band colours.
- `--lo`, `--mid`, `--hi` are for sound only. Never use them for buttons, text, borders or decoration.
- `--good`, `--warn`, `--bad` are for status only.
- The main action on a screen is `key` (off-white on dark, black on light). One per screen.
- Displays (`.screen`) stay dark in both themes. Waveforms only ever sit on a screen.
- Every screen has to work in the dark and the light theme.

## Type

One family, Archivo, with its width axis doing the work: headings are wide, everything else is normal. Sentence case everywhere. No capitals for labels, no letter-spaced labels, no monospace. Numbers are tabular.

## Shape and space

Panels (`.panel`) are modules on the chassis, 8 px apart, with 10 px corners. Controls have 7 px corners. No borders around panels, no shadows except on things that float (menus, dialogs, messages). No coloured edge stripes, no gradients, no glow.

## The scene in the Range

The one place with depth, light and glow, because it shows a place and not a control. The rule still holds there: the lamps are white and warm, and orange, yellow and blue belong to the sound that runs along the walls. The page around it stays quiet. Text over the scene is only what the player needs while shooting: rounds, one hint, and the scope as a strip along the bottom.

## Motion

Only to confirm an action or to keep the eye from losing something: a press, a menu opening, a toggle. Under 200 ms, `--out`. Nothing moves when a key is pressed. Playheads and meters follow the sound. `prefers-reduced-motion` is respected globally.

## Controls

Use what is in `app/ui/src/ui`: `Btn`, `Segmented`, `Chip`, `Switch`, `Slider`, `Knob`, `Fader`, `SearchField`, `Dialog`, `Menu`/`MenuButton`, `TrimScreen`, `Wave`, `ask`/`askText`. Tips are a `data-tip` attribute (`tip` on `Btn`). Everything works with the keyboard and has a name for screen readers. State lives in `lib/store.ts`; the backend is reached only through `call()` in `lib/call.ts`; errors go through `attempt()`.

## Words

Write for a player, not a programmer. Short, plain sentences. Say what happens, not how. "GTA's own sound", not "vanilla sample". "Silence", "Use", "Install". No file formats, hashes or archive names unless the player must act on them. Buttons say what they do. An error says what went wrong and what to do next. No exclamation marks, no emoji, no jokes in errors.
