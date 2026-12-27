// When things happen, and with which sounds. The picture and the sound both read this, so they cannot drift apart.

/** What the app is called. Everything else that shows or needs the name takes it from here. */
export const NAME = 'Soundsmith';

/** One step is 8 frames at 60 fps. A carbine firing every step does 450 rounds a minute. */
export const STEP = 8 / 60;
export const STEPS = 112;
export const LENGTH = STEPS * STEP;
const at = (step) => step * STEP;

/** What is typed into the search field. */
export const SEARCH = 'assault';

export const CUES = {
  shot: at(2),
  land: { title: at(10), rack: at(11), library: at(12), knobs: at(13), bottom: at(14) },
  search: at(18.5),
  /** One for each letter of what is typed. */
  letters: Array.from(SEARCH, (_, i) => at(19.3 + i * 0.32)),
  rows: at(21.3),
  grab: at(25),
  drop: at(31),
  bass: { from: at(37), to: at(41), play: at(42) },
  punch: { from: at(45), to: at(47.5), play: at(48.5) },
  trim: { from: at(51), to: at(53), play: at(54) },
  dive: at(54.5),
  lamps: [at(57.5), at(58.25), at(59)],
  draw: at(59),
  charge: at(60),
  burst: Array.from({ length: 12 }, (_, i) => at(62 + i)),
  back: at(76),
  install: at(83),
  steps: [at(84), at(84.75), at(85.5), at(86.25)],
  done: at(87),
  outro: at(91.5),
  logo: at(94.5),
  settle: [at(94.5), at(95.25), at(96), at(96.75), at(97.5)],
  close: at(108),
};

/** The sounds that are shown and heard, as the app writes them. */
export const OLD = 'Desert Bark';
export const PICK = 'Heavyweight Assault Rifle';
const pick = (edit) => ({ file: `popular:guns/${PICK}`, edit });
export const TAKES = {
  old: `builtin:guns/${OLD}`,
  new: `popular:guns/${PICK}`,
  bass: pick({ bass_db: 12 }),
  punch: pick({ bass_db: 12, punch: 0.6 }),
  trim: pick({ bass_db: 12, punch: 0.6, end: 0.42, fade_out: 0.12 }),
};
/** On the way from the first to the second, for the picture. */
export const BETWEEN = {
  bass: [3, 6, 9].map((bass_db) => pick({ bass_db })),
  punch: [0.2, 0.4].map((punch) => pick({ bass_db: 12, punch })),
};
/** The top of the Popular tab with a rifle chosen, and what is left of it after the search. A line with # is a heading. */
export const POPULAR = ['# Rifles', 'Live Fire Carbine Rifle', 'Live Fire Assault Rifle', 'Live Fire Advanced Rifle', 'Live Fire Special Carbine', 'Live Fire Compact Rifle', 'Live Fire Carbine Rifle Mk II', 'Live Fire rifle layer'];
export const FOUND = ['# Rifles', 'Live Fire Assault Rifle', 'Quick Draw Assault Rifle', 'Bone Dry Assault Rifle', PICK, '# SMGs', 'Live Fire Assault SMG', 'Bone Dry Assault SMG'];
/** The guns of the pack that is open, and the built-in sound on each. */
export const GUNS = [
  ['Assault SMG', 'Zipper'], ['Combat PDW', 'Compact Rip'], ['SMG', 'Soft Serve'],
  ['Advanced Rifle', 'Red Dot'], ['Assault Rifle', 'Battle Worn'], ['Carbine Rifle', OLD], ['Compact Rifle', 'Short Fuse'], ['Special Carbine', 'Fieldman'],
  ['Assault Shotgun', 'Riot Call'], ['Pump Shotgun', 'Kickback'],
];
