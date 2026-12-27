# The film

`demo.mp4`, `demo.webp`, `poster.png` and `social.png` are drawn by the page in this folder. Every waveform is a real sound out of the app, with the change that its knobs show, and so is everything you hear.

To make them again you need Windows, Node 22 or newer, Chrome, ffmpeg, and the app's command line program:

```
npm install --prefix ../../../app/ui
cargo build --release --manifest-path ../../../cli/Cargo.toml
node render.mjs
```

It takes about four minutes with a graphics card. Some options for working on it:

| | |
| --- | --- |
| `--at 1.5,8.9,card` | Only these moments, as PNG files. `card` is the picture for `social.png` |
| `--sheet 0,15,0.25` | An overview: from, to, step |
| `--encode` | Only writes `demo.mp4` and `demo.webp` again, from the last pictures |
| `--play` | Shows the film in your browser instead, live and without sound |
| `--work <folder>` | Where pictures and sounds go in between, about 400 MB |
| `--out <folder>` | Where the finished files go |
| `--app`, `--chrome` | Where the programs are |

| File | What it does |
| --- | --- |
| `cues.js` | The name of the app, the times of everything, and the sounds that are used |
| `waves.mjs` | Writes `waves.json`, the shapes of those sounds. Run it after changing them: `node waves.mjs <program> <work folder>` |
| `sound.mjs` | Puts the sounds together |
| `film.js` | The camera, the hand and what happens when |
| `ui.js` | The app, drawn |
| `range.js`, `range.glsl.js` | The range |
| `gl.js`, `motion.js` | Drawing and movement |
| `render.mjs`, `webp.mjs` | Turn it into files |

The place, the rifle and the target are drawn here from scratch. Nothing in the film comes out of the game.
