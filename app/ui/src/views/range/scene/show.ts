// Keeps the scene running: loads it once, draws it as often as is useful, and
// lets go of it when nobody has looked at it for a while.

import type { GunInfo, Place } from '../../../lib/api';
import { call } from '../../../lib/call';
import { audioTime } from '../../../lib/player';
import type { Shooter, Watcher } from '../gunfire';
import { stepsTo, type Loading } from '../loading';
import { feelOf, game } from './game';
import { RangeScene } from './scene';
import { quiet } from './programs';
import { BUNKER, DOCKS } from './settings';
import { Sharpness } from './sharpness';
import { CalledOff, Job } from './work';

/** Kept this long after the page was left, so coming back is instant. */
const KEEP = 90_000;
/** More pixels than this are not worth it. */
const MOST = 3200 * 1800;
/** Time between two pictures while nothing happens, in ms: 60 a second or a little more, always at the same distance. */
const CALM = 10.6;
/** Until the page has covered the last place, in ms. */
const COVER = 340;

const PLACES = { docks: DOCKS, bunker: BUNKER };
export const settingOf = (place: Place): keyof typeof PLACES => (place === 'indoor' ? 'bunker' : 'docks');

/** The loudest low, middle and high of a shot, made comparable: quiet guns get a visible wave too. */
function loudest(bands: Float32Array): [number, number, number] {
  const top: [number, number, number] = [0, 0, 0];
  for (let i = 0; i < Math.min(bands.length, 240); i++) top[i % 3] = Math.max(top[i % 3], bands[i]);
  const most = Math.max(...top, 0.08);
  return top.map((v) => Math.min(1.3, (v / most) * (0.55 + most * 0.6))) as [number, number, number];
}

export class Show implements Watcher {
  private readonly canvas: HTMLCanvasElement;
  /** The scene cannot be shown any more: the graphics card was taken away. */
  onLost = () => {};
  shooter: Shooter | null = null;
  private readonly scene: RangeScene;
  private host: HTMLElement | null = null;
  private frame = 0;
  private last = 0;
  private readonly sharpness = new Sharpness();
  private moved = 0;
  private place: string | null = null;
  private gun: string | null = null;
  /** What is being loaded, or was loaded last. */
  private work: { key: string; job: Job; done: Promise<void> } | null = null;
  private wanted: Place = 'close';
  /** The place that the loading bar is about. */
  private bar: string | null = null;
  /** From this moment on nobody sees the scene, so it need not be drawn. */
  private dark = 0;
  private readonly size = new ResizeObserver(() => this.fit());
  private leaving: ReturnType<typeof setTimeout> | undefined;
  private gone = false;

  constructor(context: WebGL2RenderingContext, private readonly loading: Loading) {
    this.canvas = context.canvas as HTMLCanvasElement;
    this.canvas.className = 'range-canvas';
    this.canvas.setAttribute('aria-hidden', 'true');
    this.scene = new RangeScene(context, game, audioTime);
    this.scene.calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
    this.scene.target.onDown = () => void this.shooter?.cue('ragdoll', 'Down');
    this.scene.target.onStep = (loud) => void this.shooter?.cue('footsteps', '', 0, loud * 0.5);
    if (import.meta.env.DEV) Object.assign(window, { range: this });
    this.canvas.addEventListener('webglcontextlost', () => {
      if (!this.gone) this.onLost();
    });
    // Until somebody comes to look.
    this.leaving = setTimeout(() => drop(this), KEEP);
  }

  // ---- On and off the page ----

  enter(host: HTMLElement) {
    clearTimeout(this.leaving);
    this.host = host;
    host.prepend(this.canvas);
    this.size.observe(host);
    this.fit();
    this.last = performance.now();
    this.frame ||= requestAnimationFrame(this.draw);
  }
  leave() {
    cancelAnimationFrame(this.frame);
    this.frame = 0;
    this.size.disconnect();
    this.canvas.remove();
    this.host = null;
    this.shooter = null;
    this.stop();
    this.scene.leave();
    this.scene.sights(false);
    this.leaving = setTimeout(() => drop(this), KEEP);
  }
  dispose() {
    if (this.gone) return;
    this.gone = true;
    cancelAnimationFrame(this.frame);
    this.size.disconnect();
    this.canvas.remove();
    this.scene.dispose();
  }

  private fit() {
    if (!this.host) return;
    const { clientWidth: w, clientHeight: h } = this.host;
    if (!w || !h) return;
    this.scene.stage.resize(w, h, Math.min((devicePixelRatio || 1) * this.sharpness.ratio, 2, Math.sqrt(MOST / (w * h))));
  }

  private readonly draw = (now: number) => {
    this.frame = requestAnimationFrame(this.draw);
    const since = now - this.last;
    const lively = this.scene.busy || now - this.moved < 1200;
    const gap = document.hidden ? 1e9 : !document.hasFocus() && !lively ? 200 : lively ? 0 : CALM;
    if (since < gap || performance.now() > this.dark) return;
    this.last = now;
    this.scene.frame(Math.min(since / 1000, 0.1));
    // A card that has little to do slows itself down, so its times say nothing then.
    if (since > 200 || !lively) return;
    const { time } = this.scene.stage;
    // Without a clock on the card, pictures that come late have to do.
    const took = time.works ? time.get() : since > 21 ? 15 : 5;
    if (took !== null && this.sharpness.told(took, Math.min(0.25, (now - this.asked) / 1000))) this.fit();
    if (took !== null) this.asked = now;
  };
  private asked = 0;
  took = 0;

  // ---- What is shown ----

  /** Whether a place can be shown without building it first. */
  has(place: Place) {
    return this.scene.has(PLACES[settingOf(place)]);
  }

  /** Shows a place and a gun. What was asked for last wins, and calls off what is still loading. */
  async show(place: Place, gun: GunInfo) {
    this.wanted = place;
    const setting = settingOf(place);
    const key = `${setting}|${gun.id}`;
    // Whoever comes back while it loads waits for the same thing.
    if (this.work?.key !== key || this.work.job.stopped) {
      this.work?.job.stop();
      const before = this.work?.done.catch(() => {});
      const job = new Job(this.has(place) ? undefined : this.loading.told);
      // One after the other: the last one first has to put away what it had begun.
      const done = (async () => {
        await before;
        job.check();
        try {
          await this.change(job, setting, gun);
        } catch (e) {
          job.stop();
          // The page shows something else now, unless another job has taken over.
          if (!(e instanceof CalledOff)) this.dark = 0;
          throw e;
        }
      })();
      this.work = { key, job, done };
    }
    await this.work.done;
    this.how();
  }
  private how() {
    this.scene.how(this.wanted === 'suppressed', this.wanted === 'far');
  }
  private async change(job: Job, setting: keyof typeof PLACES, gun: GunInfo) {
    const { scene, loading } = this;
    const place = PLACES[setting];
    const fresh = !scene.has(place);
    if (fresh) {
      if (this.bar !== setting) loading.begin(stepsTo(setting, this.place === null));
      this.bar = setting;
      loading.told('start', 1);
      if (this.gun === gun.id) loading.told('gun', 1);
      if (this.dark === Infinity) this.dark = performance.now() + COVER;
    }
    const other = this.gun !== gun.id;
    const look = other ? await this.first(job, gun) : null;
    job.told('read', 0.4);
    await job.all([
      this.place === setting ? Promise.resolve() : scene.open(place, job, this.dark).then(() => void (this.place = setting)),
      look ? scene.take(look, feelOf(gun), job).then(() => void (this.gun = gun.id)) : Promise.resolve(),
    ]);
    this.how();
    if (fresh && this.sharpness.start(this.took = await scene.finish(job))) {
      this.fit();
      await scene.rest(job);
    }
    this.dark = Infinity;
    this.last = performance.now();
    if (!fresh) return;
    this.bar = null;
    loading.done();
  }
  /** The first question about a game can take long: all of it is looked through once. Tells how far that is. */
  private async first(job: Job, gun: GunInfo) {
    let open = true;
    const answer = call('gun_look', { gun: gun.id }).finally(() => (open = false));
    answer.catch(() => {});
    void (async () => {
      for (;;) {
        await new Promise((r) => setTimeout(r, 200));
        if (!open) break;
        const { text, done } = await call('models_progress').catch(() => ({ text: null, done: 0 }));
        if (open && text !== null) job.told('game', Math.min(0.99, done));
      }
      if (this.loading.firstLook) job.told('game', 1);
    })();
    const look = await answer;
    job.check();
    return look;
  }

  // ---- The player ----

  /** From -1 to 1, right and up. */
  point(x: number, y: number) {
    this.moved = performance.now();
    this.scene.point(x, y);
  }
  away() {
    this.scene.leave();
  }
  sights(on: boolean) {
    this.moved = performance.now();
    this.scene.sights(on);
  }
  hurt() {
    this.scene.hurt();
  }
  /** Whether somebody was there to fall. The sound comes when they land. */
  fall() {
    return this.scene.target.fall();
  }
  step() {
    this.scene.step();
  }

  // ---- The shooter ----

  shot(at: number, bands: Float32Array, aim: 'head' | 'chest' | null) {
    this.moved = performance.now();
    if (aim) this.scene.aimAt(aim, Math.max(0.3, at - audioTime() + 0.25));
    this.scene.at(at, () => {
      const { zone } = this.scene.fire(loudest(bands), aim);
      if (zone && !aim) this.shooter?.struck(zone);
    });
  }
  reload(at: number, empty: boolean) {
    this.moved = performance.now();
    this.scene.at(at, () => this.scene.hands.reload(empty));
    return this.scene.hands.reloadTimes(empty);
  }
  theirs(at: number) {
    this.scene.at(at, () => this.scene.theirs());
  }
  comes(at: number, seconds: number) {
    if (!this.scene.near) return false;
    this.scene.at(at, () => this.scene.target.rush(seconds));
    return true;
  }
  stop() {
    this.scene.drop();
  }
}

let kept: Promise<Show> | null = null;
/** The one scene there is. */
export const showing = (loading: Loading) => (kept ??= start(loading).catch((e: unknown) => {
  kept = null;
  throw e;
}));
/** Whether there is one, or it has to be made. */
export const isKept = () => kept !== null;
export function drop(show: Show) {
  show.dispose();
  kept = null;
}
async function start(loading: Loading): Promise<Show> {
  const job = new Job();
  // The page and its bar first, then this.
  const soon = performance.now() + 300;
  while (!loading.watched && performance.now() < soon) await job.picture();
  for (let i = 0; i < 3; i++) await job.picture();
  const gl = document.createElement('canvas').getContext('webgl2', { antialias: false, stencil: false, depth: false, powerPreference: 'high-performance' });
  if (!gl) throw new Error('This computer cannot draw the scene');
  await quiet(gl, job);
  return new Show(gl, loading);
}
