// The Range as something to look at: a place, a gun in the hands, somebody to
// shoot at. Listens to the shooter, which decides what is heard and when.

import { Euler, Quaternion, Ray, Vector2, Vector3, type Object3D } from 'three';
import type { GunLook } from '../../../lib/api';
import type { Assets } from './assets';
import { Effects } from './effects';
import type { Setting } from './settings';
import { ease, Spring } from './spring';
import { sort } from './shade';
import { EYES, free, Stage } from './stage';
import { Target, type Hit, type Zone } from './target';
import { ViewModel } from './viewmodel';
import type { Job } from './work';

/** What a gun does to the picture. */
export interface Feel {
  /** 1 is a rifle. */
  kick: number;
  flash: number;
  /** The share of a life that a hit on the body takes. */
  power: number;
  /** Pellets in one shot. */
  pellets: number;
  /** Width of the case it throws out, in metres. 0: none. */
  brass: number;
}

const WIDE = 56;
const NARROW = 40;
/** Through a rifle scope. */
const SCOPED = 13;

export class RangeScene {
  readonly stage: Stage;
  readonly target: Target;
  readonly hands: ViewModel;
  readonly effects: Effects;
  /** Less movement for people who asked for it. */
  calm = false;
  private quiet = false;
  /** The shots come from somebody a long way off. */
  private far = false;
  private feel: Feel = { kick: 1, flash: 1, power: 0.24, pellets: 1, brass: 0.01 };
  /** Where the mouse is, from -1 to 1; null when it is elsewhere. */
  private pointer: Vector2 | null = null;
  /** Where the gun points, and where the eyes look: turned left and up, in radians. */
  private readonly aim = new Vector2(0, -0.03);
  private readonly view = new Vector2(0, -0.03);
  /** The way to what is aimed at, seen from the camera. */
  private readonly way = new Vector3(0, 0, -1);
  private lock: { part: 'head' | 'chest'; until: number } | null = null;
  private readonly shake = new Spring(7, 0.35);
  private readonly tilt = new Spring(5, 0.4);
  private readonly bob = new Spring(2.6, 0.6);
  private gun: Object3D | null = null;
  /** Whether the gun is ready to be seen. */
  private shown = false;
  private queue: { at: number; run: () => void }[] = [];
  private wave = 0;
  private time = 0;

  constructor(context: WebGL2RenderingContext, assets: Assets, private readonly clock: () => number) {
    this.stage = new Stage(context, assets);
    this.target = new Target(assets);
    this.hands = new ViewModel(assets);
    this.effects = new Effects(this.stage.world, this.stage.air);
    const { scene, camera, mirror } = this.stage;
    camera.add(this.hands.root);
    scene.add(this.target.root, this.effects.root);
    mirror.hidden = [this.hands.root];
    camera.position.copy(EYES);
    sort(this.effects.root);
  }

  /** Whether a place can be shown at once. */
  has(setting: Setting) {
    return this.stage.isDone(setting);
  }

  /** Shows a place, and builds it first if need be. Until `dark` the last one may still be seen. */
  async open(setting: Setting, job: Job, dark = 0) {
    const { stage, target } = this;
    if (!stage.isBuilt(setting) || !target.loaded) {
      await stage.start(job);
      await job.all([stage.build(setting, job), target.loaded ? null : this.someone(job)].map((p) => p ?? Promise.resolve()));
      await job.until(dark);
    }
    stage.enter(setting);
    this.effects.airLamp = stage.spareLamp;
    this.effects.clear();
    target.distance = setting.target;
    target.reset();
  }
  private async someone(job: Job) {
    const { stage, target } = this;
    await target.load(job);
    stage.lit(target.shape, { waves: 0.6 });
    sort(target.shape);
    await stage.programs.forObjects([target.shape], job);
  }

  /** The last things before the picture can be seen: all programs, all textures, and the first pictures, drawn in the dark. Tells how long one takes, in ms. */
  async finish(job: Job): Promise<number> {
    const { stage, hands, target } = this;
    const { programs } = stage;
    const { told } = job;
    await programs.forObjects([stage.scene], job);
    // Everything that can be in a picture has to be in this one.
    await stage.prepare(job, () => stage.reflect());
    // So soon after that it leaves the reflection as it is.
    await stage.prepare(job, () => this.frame(0.001));
    await programs.ready(job, (part) => told('surfaces', part));
    await programs.textures([stage.scene], job, (part) => told('fill', part));
    await programs.warm(() => this.frame(0), job, (part) => told('last', part * 0.7));
    await stage.look(job, [hands.root, target.root], (part) => told('last', 0.7 + part * 0.25));
    // The best of a few tries is how long it takes when nothing else is going on.
    const { time } = stage;
    let best = Infinity;
    for (let i = 0; i < 4; i++) {
      for (let n = 0; n < 4; n++) this.frame(1 / 60);
      time.ask();
      const began = performance.now();
      this.frame(1 / 60);
      await programs.settled(job);
      best = Math.min(best, time.works ? time.get() ?? Infinity : performance.now() - began);
    }
    told('last', 1);
    return best < Infinity ? best : 5;
  }

  /** One more picture in the dark, after its size has changed. */
  async rest(job: Job) {
    this.frame(1 / 60);
    await this.stage.programs.settled(job);
  }

  /** Puts a gun in the hands once everything of it is on the graphics card. The old one stays until then. */
  async take(look: GunLook, feel: Feel, job: Job) {
    const { stage, hands } = this;
    await stage.start(job);
    const held = await hands.load(look, job);
    const { gun, person } = held;
    const fresh = person.parent ? [gun] : [gun, person];
    job.told('gun', 0.4);
    try {
      for (const o of fresh) {
        stage.lit(o, {});
        sort(o);
      }
      await stage.programs.forObjects(fresh, job);
      await stage.programs.ready(job);
      job.told('gun', 0.7);
      await stage.programs.textures(fresh, job, (part) => job.told('gun', 0.7 + part * 0.3));
    } catch (e) {
      fresh.forEach(free);
      throw e;
    }
    const old = this.gun;
    this.gun = gun;
    hands.take(held);
    if (old) free(old);
    hands.hush(this.quiet);
    this.feel = feel;
    hands.kick = feel.kick;
    hands.rise();
    this.shown = true;
  }

  /** How the gun is fired here: with a suppressor, or by somebody far away. */
  how(quiet: boolean, far: boolean) {
    this.quiet = quiet;
    this.far = far;
    this.hands.hush(quiet);
    this.hands.away = far;
  }

  // ---- What the player does ----

  point(x: number, y: number) {
    (this.pointer ??= new Vector2()).set(x, y);
  }
  leave() {
    this.pointer = null;
  }
  sights(on: boolean) {
    this.hands.aiming = on;
  }
  /** Swings the gun to a part of the target, for shots from the keyboard. */
  aimAt(part: 'head' | 'chest', seconds: number) {
    this.lock = { part, until: this.time + seconds };
  }

  /** Something that is heard at a moment of the sound clock is seen at that moment too. */
  at(moment: number, run: () => void) {
    this.queue.push({ at: moment, run });
  }
  drop() {
    this.queue = [];
  }

  // ---- Shots ----

  private line(spread: number): Ray {
    const { camera } = this.stage;
    const ray = new Ray();
    camera.getWorldPosition(ray.origin);
    ray.direction.copy(this.way).applyQuaternion(camera.getWorldQuaternion(TURN));
    ray.direction.x += (Math.random() - 0.5) * spread;
    ray.direction.y += (Math.random() - 0.5) * spread;
    ray.direction.normalize();
    return ray;
  }

  /** Whether the target is the one being shot at, and not somebody far away. */
  get near() {
    return !this.far && this.target.state !== 'none';
  }

  /** Fires now. Says what was hit, for the sounds. With `aim` it lands there, and only the head ends it. */
  fire(bands: [low: number, mid: number, high: number], aim: 'head' | 'chest' | null = null): { zone: Zone | null; down: boolean } {
    const { hands, effects, feel, target, stage } = this;
    if (this.far) {
      AT.set(-1.7, 1.5, -38);
      effects.distant(AT, 2.6 * feel.flash);
      this.ring(AT, bands);
      return { zone: null, down: false };
    }
    hands.muzzle.getWorldPosition(FROM);
    const middle = this.line(0);
    const power = aim === 'chest' ? 0.12 / feel.pellets : feel.power;
    if (aim && target.up && target.find(aim, AT)) middle.direction.copy(AT).sub(middle.origin).normalize();
    effects.shot(FROM, middle.direction, feel.flash, this.quiet);
    this.ring(FROM, bands);
    let best: Zone | null = null;
    let down = false;
    for (let i = 0; i < feel.pellets; i++) {
      const ray = aim && !i ? middle : i || feel.pellets > 1 ? this.line(0.05) : this.line(hands.aiming ? 0.002 : 0.012);
      const hit: Hit | null = target.test(ray);
      const wall = stage.walls?.hit(ray, hit ? hit.distance : 150);
      if (wall) {
        effects.wall(wall.point, wall.normal, feel.kick);
        effects.tracer(FROM, wall.point);
      } else if (hit) {
        effects.flesh(hit.point, ray.direction, hit.zone === 'head');
        effects.tracer(FROM, hit.point);
        if (hit.zone === 'head' || !best) best = hit.zone;
        // Stray pellets of an aimed shot do not end it early.
        down = target.hit(aim === 'chest' && hit.zone === 'head' ? { ...hit, zone: 'body' } : hit, power) || down;
      }
    }
    hands.fire();
    this.shake.kick(0.5 * feel.kick);
    this.tilt.kick((Math.random() - 0.5) * 1.1 * feel.kick);
    if (feel.brass) {
      hands.port.getWorldPosition(AT);
      effects.eject(AT, SIDE.set(1, 0, 0).applyQuaternion(stage.camera.getWorldQuaternion(TURN)), feel.brass);
    }
    return { zone: best, down };
  }

  /** Somebody down there fires at the player and misses. */
  theirs() {
    AT.set(Math.random() < 0.5 ? -1.9 : 1.8, 1.4, -24 - Math.random() * 4);
    this.effects.distant(AT, 1);
    this.effects.tracer(AT, SIDE.set(Math.random() < 0.5 ? -0.5 : 0.45, 1.7, 0.6));
    this.shake.kick(0.35);
  }
  /** A hit without a shot. */
  hurt() {
    if (!this.target.up || !this.target.find('chest', AT)) return;
    AT.z += 0.16;
    AT.x += (Math.random() - 0.5) * 0.2;
    this.effects.flesh(AT, AHEAD, false);
    this.target.hit({ zone: 'body', point: AT.clone(), distance: 1, bone: 'SKEL_Spine3' }, 0.2);
  }
  /** The player takes a step. */
  step() {
    this.bob.kick(-0.55);
  }

  /** Lets the sound of a shot run along the walls. */
  ring(from: Vector3, [low, mid, high]: [number, number, number]) {
    const { waves, waveFrom } = this.stage.world;
    waves.value[this.wave++ % waves.value.length].set(0, low, mid, high);
    waveFrom.value.copy(from);
  }

  /** Whether anything moves that is worth a smooth picture. */
  get busy() {
    return this.effects.busy || this.queue.length > 0 || this.target.state === 'falling' || this.stage.world.waves.value.some((w) => w.x < 1.4);
  }
  dispose() {
    this.queue = [];
    this.effects.dispose();
    this.stage.dispose();
  }

  // ---- Every picture ----

  frame(dt: number) {
    this.time += dt;
    const now = this.clock();
    for (let i = 0; i < this.queue.length;) {
      if (this.queue[i].at <= now) this.queue.splice(i, 1)[0].run();
      else i++;
    }

    const { stage, hands, target, effects, aim, view, calm } = this;
    const { camera } = stage;
    for (const w of stage.world.waves.value) w.x += dt;

    // From the hip the view follows the mouse a little and the gun all the way.
    // Along the sights the view turns with the gun, so they stay in the middle.
    const beforeX = view.x;
    const beforeY = view.y;
    if (this.lock && this.lock.until < this.time) this.lock = null;
    const lean = calm ? 0.4 : 1;
    const mouse = this.lock ? null : this.pointer;
    HIP.set(-(mouse?.x ?? 0) * 0.2 * lean, (mouse?.y ?? 0) * 0.1 * lean - 0.035);
    const wide = Math.tan((WIDE * Math.PI) / 360);
    if (mouse) GOAL.set(HIP.x - Math.atan(mouse.x * wide * camera.aspect), HIP.y + Math.atan(mouse.y * wide));
    else if (target.find(this.lock?.part ?? 'chest', AT)) {
      AT.sub(camera.position);
      GOAL.set(Math.atan2(-AT.x, -AT.z), Math.atan2(AT.y, Math.hypot(AT.x, AT.z)));
    } else GOAL.copy(HIP);
    const quick = this.lock ? 26 : 20;
    aim.x = ease(aim.x, GOAL.x, quick, dt);
    aim.y = ease(aim.y, GOAL.y, quick, dt);
    const along = hands.aim * hands.aim * (3 - 2 * hands.aim);
    view.x = ease(view.x, HIP.x, 7, dt) * (1 - along) + aim.x * along;
    view.y = ease(view.y, HIP.y, 7, dt) * (1 - along) + aim.y * along;

    // A scope is all there is to see once the eye is at it.
    const scope = hands.scoped ? Math.min(1, Math.max(0, (hands.aim - 0.75) / 0.2)) : 0;
    stage.grade.scope = scope;
    hands.root.visible = this.shown && scope < 0.5;
    const near = WIDE + (NARROW - WIDE) * hands.aim;
    const fov = near + (SCOPED - near) * scope;
    if (Math.abs(camera.fov - fov) > 0.01) {
      camera.fov = fov;
      camera.updateProjectionMatrix();
    }
    const shake = this.shake.step(dt) * (calm ? 0.2 : 1);
    const tilt = this.tilt.step(dt) * (calm ? 0 : 1);
    camera.rotation.set(view.y + hands.climb + shake * 0.012, view.x, tilt * 0.012, 'YXZ');
    const bob = this.bob.step(dt) * (calm ? 0.2 : 1);
    camera.position.set(0, EYES.y + bob * 0.5 + Math.sin(this.time * 1.1) * (calm ? 0 : 0.004), shake * 0.02);

    // The gun points at what is under the mouse.
    this.way.set(0, 0, -1).applyEuler(LOOK.set(aim.y, aim.x, 0)).applyEuler(LOOK.set(0, -view.x, 0)).applyEuler(LOOK.set(-view.y, 0, 0));
    // From the hip it stays in its corner and only leans that way; the shot still lands under the mouse.
    hands.root.quaternion.setFromUnitVectors(AHEAD, this.way);
    hands.root.quaternion.slerp(NONE, 0.68 * (1 - along));
    hands.step(dt, (view.x - beforeX) / Math.max(dt, 0.001), (view.y - beforeY) / Math.max(dt, 0.001), calm);
    target.step(dt);
    hands.muzzle.getWorldPosition(FROM);
    effects.follow(FROM);
    effects.step(dt);
    stage.render(dt, this.time);
  }
}

const HIP = new Vector2();
const LOOK = new Euler(0, 0, 0, 'YXZ');
const GOAL = new Vector2();
const FROM = new Vector3();
const AT = new Vector3();
const SIDE = new Vector3();
const AHEAD = new Vector3(0, 0, -1);
const TURN = new Quaternion();
const NONE = new Quaternion();
