// Long work in short turns, so that the page stays quick while a place loads.

/** How long the work may go on before the page gets its turn, in ms. */
const TURN = 6;

let began = 0;
const waiting: (() => void)[] = [];
let line: MessageChannel | null = null;

/** Goes on after whatever else the page has to do. One at a time, or their turns would add up. */
function turn(): Promise<void> {
  if (!line) {
    line = new MessageChannel();
    line.port1.onmessage = () => {
      began = performance.now();
      waiting.shift()?.();
      if (waiting.length) line!.port2.postMessage(0);
    };
  }
  return new Promise((go) => {
    waiting.push(go);
    if (waiting.length === 1) line!.port2.postMessage(0);
  });
}

/** Something else was wanted before this was done. */
export class CalledOff extends Error {
  constructor() {
    super('Something else was chosen');
  }
}

/** Work that can stop to breathe. What it yields says how far it is, from 0 to 1. */
export type Steps<T> = Generator<number | void, T, void>;

/** One thing that is loaded, from its start until it is shown or called off. */
export class Job {
  private off = false;

  /** `told` hears how far each part of it is, from 0 to 1. */
  constructor(readonly told: (step: string, part: number) => void = () => {}) {}

  stop() {
    this.off = true;
  }
  get stopped() {
    return this.off;
  }
  /** Ends the work here when nobody wants it any more. */
  check() {
    if (this.off) throw new CalledOff();
  }
  /** Lets the page have its turn, if it is time for that. */
  async breathe() {
    if (performance.now() - began > TURN) await turn();
    this.check();
  }
  /** Waits for the next picture of the page. For work that keeps the graphics card busy. */
  async picture() {
    // A window that nobody sees draws no pictures, but the work goes on.
    await new Promise<void>((go) => {
      const late = setTimeout(go, 100);
      requestAnimationFrame(() => {
        clearTimeout(late);
        go();
      });
    });
    await turn();
    this.check();
  }
  async until(moment: number) {
    const left = moment - performance.now();
    if (left > 0) await new Promise((go) => setTimeout(go, left));
    this.check();
  }
  /** Parts that go on side by side. When one fails, the others end too, before this tells of it. */
  async all<T extends readonly unknown[]>(parts: { [K in keyof T]: Promise<T[K]> }): Promise<T> {
    let why: { error: unknown } | null = null;
    for (const p of parts) {
      p.catch((error: unknown) => {
        why ??= { error };
        this.off = true;
      });
    }
    await Promise.allSettled(parts);
    if (why) throw (why as { error: unknown }).error;
    return (await Promise.all(parts)) as unknown as T;
  }
  async run<T>(steps: Steps<T>, how: (part: number) => void = () => {}): Promise<T> {
    for (;;) {
      const step = steps.next();
      if (step.done) return step.value;
      if (typeof step.value === 'number') how(step.value);
      await this.breathe();
    }
  }
}

/** The same work in one go. */
export function atOnce<T>(steps: Steps<T>): T {
  for (;;) {
    const step = steps.next();
    if (step.done) return step.value;
  }
}
