// How far the scene is on its way. The scene tells it, the loading screen shows it.

export interface Step {
  id: string;
  /** What is going on, for the player. */
  name: string;
  /** How much of the time it usually takes, next to the others. */
  share: number;
}

const FIRST_LOOK: Step = { id: 'game', name: 'Looking through your game', share: 6 };

/** What it takes to get from nothing to the first picture. */
export const stepsTo = (place: 'docks' | 'bunker', fresh: boolean): Step[] => [
  ...(fresh ? [{ id: 'start', name: 'Starting the range', share: 0.12 }] : []),
  { id: 'read', name: 'Reading your game', share: 0.2 },
  { id: 'build', name: place === 'docks' ? 'Building the docks' : 'Opening the bunker', share: 0.1 },
  { id: 'light', name: 'Lighting the place', share: 0.1 },
  { id: 'surfaces', name: 'Painting the walls', share: 0.6 },
  { id: 'fill', name: 'Bringing everything in', share: 0.2 },
  { id: 'gun', name: 'Getting the gun ready', share: 0.14 },
  { id: 'last', name: 'Switching the lights on', share: 0.14 },
];

export class Loading {
  private steps: Step[] = [];
  private readonly parts = new Map<string, number>();
  /** Whether the whole game is looked through, which only happens once. */
  firstLook = false;
  /** Hears when the name of the step or anything around it changes. */
  onChange = () => {};
  private last = '';
  /** Whether a bar is on the screen. */
  watched = false;
  /** How far the bar was drawn. Whoever leaves and comes back finds it there. */
  shown = 0;
  private waiting: (() => void)[] = [];

  /** Whether everything has to be made first. That always takes a while. */
  get fresh() {
    return this.busy && this.steps.some((s) => s.id === 'start');
  }
  /** Whether there is still something to do. */
  get busy() {
    return this.now !== undefined;
  }
  /** Waits until the bar on the screen has got to where this is. */
  async arrived() {
    if (this.watched && this.steps.length && !this.busy) await new Promise<void>((go) => this.waiting.push(go));
  }
  arrive() {
    for (const go of this.waiting.splice(0)) go();
  }

  begin(steps: Step[]) {
    this.steps = steps;
    this.parts.clear();
    this.firstLook = false;
    this.shown = 0;
    this.said();
  }
  /** Steps can go on side by side, but none of them goes back. */
  readonly told = (id: string, part: number) => {
    if (id === FIRST_LOOK.id && part < 1 && !this.firstLook) {
      this.firstLook = true;
      if (!this.steps.some((s) => s.id === id)) this.steps = [FIRST_LOOK, ...this.steps];
    }
    this.parts.set(id, Math.min(1, Math.max(part, this.parts.get(id) ?? 0)));
    this.said();
  };
  done() {
    for (const s of this.steps) this.parts.set(s.id, 1);
    this.said();
  }

  private part(s: Step) {
    return this.parts.get(s.id) ?? 0;
  }
  /** The first step that is not done yet. */
  private get now(): Step | undefined {
    return this.steps.find((s) => this.part(s) < 1);
  }
  get name() {
    return this.now?.name ?? this.steps.at(-1)?.name ?? '';
  }
  /** From 0 to 1. */
  get value() {
    const all = this.steps.reduce((sum, s) => sum + s.share, 0);
    return all && this.now ? this.steps.reduce((sum, s) => sum + s.share * this.part(s), 0) / all : all ? 1 : 0;
  }
  /** Where it will be when this step is done. */
  get next() {
    const all = this.steps.reduce((sum, s) => sum + s.share, 0);
    const { now, value } = this;
    return now ? value + (now.share * (1 - this.part(now))) / all : 1;
  }
  private said() {
    if (this.name === this.last) return;
    this.last = this.name;
    this.onChange();
  }
}

/**
 * Where the bar is shown a moment later. It runs after the true value, and
 * creeps on through a long step without ever getting to its end. It never goes
 * back, and gets to 1 only when all is done.
 */
export function glide(shown: number, { value, next }: { value: number; next: number }, seconds: number): number {
  if (value >= 1) return Math.min(1, shown + Math.max((1 - shown) * (1 - Math.exp(-seconds * 9)), seconds * 0.9));
  let to = shown + Math.max(0, value - shown) * (1 - Math.exp(-seconds * 7));
  const most = value + (next - value) * 0.75;
  if (most > to) to += (most - to) * (1 - Math.exp(-seconds * 0.3));
  return Math.min(0.99, to);
}
