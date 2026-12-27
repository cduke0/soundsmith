// How many pixels the scene gets. A quick graphics card draws more of them than
// the screen has, which gives clean edges and thin lines. A slow one draws
// fewer pixels, not fewer pictures.

/** What the graphics card may take for one picture, in ms. The rest of the page needs it too. */
const BUDGET = 11;
/** More pixels than the screen has are only for a card that hardly notices. */
const SPARE = 6;
const LEVELS = [1.5, 1.25, 1, 0.86, 0.74, 0.64, 0.55];
/** So long it has to be too slow, or quick enough, before anything changes, in seconds. */
const SLOW = 0.8;
const QUICK = 6;

const most = (level: number) => (LEVELS[level] > 1 ? SPARE : BUDGET);

export class Sharpness {
  private level = LEVELS.indexOf(1);
  private mean = 0;
  private slow = 0;
  private quick = 0;

  /** How many pixels it gets along one side, for each that the screen has. */
  get ratio() {
    return LEVELS[this.level];
  }
  /** Chooses where to start, from what one picture took. Says whether the ratio is another one now. */
  start(ms: number): boolean {
    this.mean = ms;
    const fits = this.first(0);
    return fits !== this.level && this.go(fits);
  }
  /** Hears what a picture took and how much later it came than the one before. Says whether the ratio is another one now. */
  told(ms: number, seconds: number): boolean {
    // One picture that took long says nothing.
    this.mean = this.mean ? this.mean + (Math.min(ms, BUDGET * 4) - this.mean) * Math.min(1, seconds * 5) : ms;
    this.slow = this.mean > most(this.level) ? this.slow + seconds : 0;
    this.quick = this.level > 0 && this.at(this.level - 1) < most(this.level - 1) * 0.6 ? this.quick + seconds : 0;
    // In one step to where it fits: every change can be seen.
    if (this.slow > SLOW && this.level < LEVELS.length - 1) return this.go(this.first(this.level + 1));
    return this.quick > QUICK && this.go(this.level - 1);
  }
  /** What a picture would take on another level. */
  private at(level: number) {
    return this.mean * (LEVELS[level] / this.ratio) ** 2;
  }
  /** The sharpest one that is quick enough, not counting those before `from`. */
  private first(from: number) {
    const fits = LEVELS.findIndex((_, i) => i >= from && this.at(i) < most(i) * 0.85);
    return fits < 0 ? LEVELS.length - 1 : fits;
  }
  private go(level: number) {
    this.mean = this.at(level);
    this.level = level;
    this.slow = this.quick = 0;
    return true;
  }
}
