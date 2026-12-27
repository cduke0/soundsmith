// The one who gets shot at. Walks up, gets hit where the shot lands, falls the
// way the game has people fall, and is followed by the next.

import { AnimationMixer, Group, LoopOnce, Quaternion, Ray, Vector3, type AnimationAction, type AnimationClip, type Bone, type Mesh, type MeshStandardMaterial, type Object3D } from 'three';
import type { Assets, Move } from './assets';
import { ease, Spring } from './spring';
import { MOVER } from './wire';
import type { Job } from './work';

const WHO = 'u_m_y_zombie_01';
const WALKING = 'anim@ingame@move_m@zombie@core';
const WALKS = ['idle', 'walk', 'run'];
const FALLING = 'dam_ko@shot';
const FALLS = ['ko_shot_head', 'ko_shot_leg', 'ko_shot_torso_r', 'ko_shot_torso_l', 'ko_shotbig_torso_f', 'ko_shot_torso_f'];
/** The walk covers this many metres a second. */
const PACE = 8.84 / 5.2;
const RUN = 9.88 / 2.4;
const FAR = 11;

export type Zone = 'head' | 'body' | 'limb';
export interface Hit {
  zone: Zone;
  point: Vector3;
  distance: number;
  bone: string;
}

/** Parts of the body as round bars between two bones. */
const BARS: [from: string, to: string, radius: number, zone: Zone][] = [
  ['SKEL_Head', 'SKEL_Head', 0.135, 'head'], ['SKEL_Spine1', 'SKEL_Neck_1', 0.17, 'body'], ['SKEL_Pelvis', 'SKEL_Spine1', 0.165, 'body'],
  ['SKEL_L_UpperArm', 'SKEL_L_Forearm', 0.065, 'limb'], ['SKEL_R_UpperArm', 'SKEL_R_Forearm', 0.065, 'limb'],
  ['SKEL_L_Forearm', 'SKEL_L_Hand', 0.055, 'limb'], ['SKEL_R_Forearm', 'SKEL_R_Hand', 0.055, 'limb'],
  ['SKEL_L_Thigh', 'SKEL_L_Calf', 0.1, 'limb'], ['SKEL_R_Thigh', 'SKEL_R_Calf', 0.1, 'limb'],
  ['SKEL_L_Calf', 'SKEL_L_Foot', 0.075, 'limb'], ['SKEL_R_Calf', 'SKEL_R_Foot', 0.075, 'limb'],
];

type State = 'none' | 'coming' | 'standing' | 'falling' | 'fading';

/** Makes a movement start where somebody is, whichever way they face. */
export function fromHere(clip: AnimationClip) {
  const place = clip.tracks.find((t) => t.name === `${MOVER}.position`);
  const turn = clip.tracks.find((t) => t.name === `${MOVER}.quaternion`);
  const back = turn ? new Quaternion().fromArray(turn.values).invert() : new Quaternion();
  if (place) {
    const first = new Vector3().fromArray(place.values);
    const v = new Vector3();
    for (let i = 0; i < place.values.length; i += 3) v.fromArray(place.values, i).sub(first).applyQuaternion(back).toArray(place.values, i);
  }
  if (turn) {
    const q = new Quaternion();
    for (let i = 0; i < turn.values.length; i += 4) q.fromArray(turn.values, i).premultiply(back).toArray(turn.values, i);
  }
}

export class Target {
  readonly root = new Group();
  /** 0 whole, 1 gone. */
  readonly gone = { value: 1 };
  state: State = 'none';
  /** Metres from the player. */
  distance = 7.5;
  /** A foot touches the ground: how loud, from 0 to 1. */
  onStep = (_loud: number) => {};
  /** The body hits the ground. */
  onDown = () => {};
  private readonly body = new Group();
  private mixer: AnimationMixer | null = null;
  private moves = new Map<string, Move>();
  private bones = new Map<string, Bone>();
  private playing: AnimationAction | null = null;
  private health = 1;
  private clock = 0;
  private landed = false;
  private lastStep = 0;
  private pace = PACE;
  private readonly pitch = new Spring(2.6, 0.45);
  private readonly yaw = new Spring(2.6, 0.45);
  private readonly head = new Spring(3.4, 0.4);

  constructor(private readonly assets: Assets) {
    this.root.add(this.body);
    // The game measures people from their hips.
    this.body.position.y = 1;
    this.root.visible = false;
    // People face away from the player when they are loaded.
    this.root.rotation.y = Math.PI;
  }

  async load(job: Job) {
    const model = this.assets.model(WHO, job);
    const whose = model.then((m) => () => m);
    const [person, walk, fall] = await job.all([model, this.assets.clips(WALKING, WALKS, whose, job), this.assets.clips(FALLING, FALLS, whose, job)]);
    // A fall carries the whole body along. Walking is done by `step`.
    person.name = MOVER;
    for (const { clip } of walk.values()) clip.tracks = clip.tracks.filter((t) => !t.name.startsWith(`${MOVER}.`));
    for (const { clip } of fall.values()) fromHere(clip);
    this.body.add(person);
    this.mixer = new AnimationMixer(person);
    this.moves = new Map([...walk, ...fall]);
    person.traverse((o) => {
      if ((o as Bone).isBone || BARS.some((b) => b.includes(o.name))) this.bones.set(o.name, o as Bone);
      const mesh = o as Mesh;
      if (!mesh.isMesh) return;
      mesh.castShadow = mesh.receiveShadow = true;
      mesh.frustumCulled = false;
      this.dissolves(mesh.material as MeshStandardMaterial);
    });
  }
  get loaded() {
    return this.mixer !== null;
  }

  /** Lets a material crumble away. Works on top of the lighting. */
  private dissolves(m: MeshStandardMaterial) {
    const { gone } = this;
    const before = m.onBeforeCompile.bind(m);
    const name = m.customProgramCacheKey.bind(m);
    m.onBeforeCompile = (shader, gl) => {
      before(shader, gl);
      shader.uniforms.gone = gone;
      shader.vertexShader = shader.vertexShader.replace('#include <common>', '#include <common>\nvarying vec3 vOwn;').replace('#include <begin_vertex>', '#include <begin_vertex>\nvOwn = position;');
      shader.fragmentShader = shader.fragmentShader
        .replace('#include <common>', `#include <common>
varying vec3 vOwn;
uniform float gone;
float crumbHash(vec3 p) { p = fract(p * 0.3183099 + 0.1); p *= 17.0; return fract(p.x * p.y * p.z * (p.x + p.y + p.z)); }
float crumb(vec3 x) {
  vec3 i = floor(x), f = fract(x); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(mix(crumbHash(i), crumbHash(i + vec3(1,0,0)), f.x), mix(crumbHash(i + vec3(0,1,0)), crumbHash(i + vec3(1,1,0)), f.x), f.y),
    mix(mix(crumbHash(i + vec3(0,0,1)), crumbHash(i + vec3(1,0,1)), f.x), mix(crumbHash(i + vec3(0,1,1)), crumbHash(i + vec3(1,1,1)), f.x), f.y), f.z);
}`)
        .replace('#include <opaque_fragment>', `if (gone > 0.001) {
  float left = crumb(vOwn * 16.0) * 0.6 + crumb(vOwn * 41.0) * 0.4 - gone * 1.15 + 0.06;
  if (left < 0.0) discard;
  outgoingLight += vec3(1.5, 1.35, 1.2) * smoothstep(0.07, 0.0, left);
}
#include <opaque_fragment>`);
    };
    m.customProgramCacheKey = () => `crumb ${name()}`;
  }

  private play(name: string, fade = 0.25, once = false, from = 0) {
    const move = this.moves.get(name);
    if (!move || !this.mixer) return null;
    const action = this.mixer.clipAction(move.clip);
    action.reset();
    action.time = from;
    if (once) {
      action.setLoop(LoopOnce, 1);
      action.clampWhenFinished = true;
    }
    action.play();
    if (this.playing && this.playing !== action) {
      if (fade > 0) this.playing.crossFadeTo(action, fade, false);
      else this.playing.stop();
    }
    this.playing = action;
    return action;
  }

  private stand() {
    this.state = 'standing';
    this.health = 1;
    this.gone.value = 0;
    this.root.visible = true;
    this.root.position.set(0, 0, -this.distance);
    this.play('idle', 0, false, Math.random() * 8);
  }
  /** The next one walks up out of the dark. */
  private come() {
    this.state = 'coming';
    this.pace = PACE;
    this.health = 1;
    this.clock = 0;
    this.root.visible = true;
    this.root.position.set((Math.random() - 0.5) * 1.2, 0, -this.distance - FAR);
    this.mixer?.stopAllAction();
    this.playing = null;
    [this.pitch, this.yaw, this.head].forEach((s) => s.rest());
    this.play('walk', 0, false, Math.random() * 5);
  }
  /** Somebody runs up and is there after some seconds. */
  rush(seconds: number) {
    if (this.state === 'none') return;
    this.come();
    this.pace = RUN;
    this.root.position.set(-0.6, 0, -this.distance - RUN * seconds * 0.93);
    this.play('run', 0, false, 0.3);
  }
  /** Falls without having been shot. */
  fall() {
    if (!this.up || !this.find('chest', A)) return false;
    return this.hit({ zone: 'body', point: A.clone(), distance: 0, bone: 'SKEL_Spine3' }, 2);
  }
  /** Starts with someone who is standing there. */
  reset() {
    if (!this.loaded) return;
    this.mixer?.stopAllAction();
    this.playing = null;
    this.stand();
  }
  get up() {
    return this.state === 'standing' || this.state === 'coming';
  }

  /** Where a part of the body is now. */
  find(part: 'head' | 'chest', to: Vector3): Vector3 | null {
    const bone = this.bones.get(part === 'head' ? 'SKEL_Head' : 'SKEL_Spine3');
    if (!bone || !this.root.visible) return null;
    bone.getWorldPosition(to);
    if (part === 'head') to.y += 0.05;
    return to;
  }

  /** What a shot along a line hits first. */
  test(ray: Ray): Hit | null {
    if (!this.up) return null;
    let best: Hit | null = null;
    for (const [from, to, radius, zone] of BARS) {
      const a = this.bones.get(from);
      const b = this.bones.get(to);
      if (!a || !b) continue;
      a.getWorldPosition(A);
      if (a === b) B.copy(A.setY(A.y + 0.055));
      else b.getWorldPosition(B);
      if (a === b) B.y += 0.001;
      const near = ray.distanceSqToSegment(A, B, ON_RAY);
      if (near > radius * radius) continue;
      const depth = Math.sqrt(radius * radius - near);
      const distance = Math.max(0, ON_RAY.distanceTo(ray.origin) - depth);
      if (!best || distance < best.distance) best = { zone, distance, bone: from, point: ray.at(distance, new Vector3()) };
    }
    return best;
  }

  /** Takes a hit. `power` 1 fells anyone. Gives back whether it was the last one. */
  hit(hit: Hit, power: number): boolean {
    if (!this.up) return false;
    this.health -= hit.zone === 'head' ? 9 : hit.zone === 'body' ? power : power * 0.5;
    const side = hit.point.x - this.root.position.x;
    this.yaw.kick(-side * 26 * Math.min(1, 0.4 + power));
    if (hit.zone === 'head') this.head.kick(-9);
    else this.pitch.kick((hit.zone === 'body' ? -3.4 : 1.6) * Math.min(1.3, 0.5 + power));
    if (this.health > 0) return false;
    this.state = 'falling';
    this.clock = 0;
    this.landed = false;
    const name = hit.zone === 'head' ? 'ko_shot_head' : /Thigh|Calf/.test(hit.bone) ? 'ko_shot_leg' : side < -0.09 ? 'ko_shot_torso_r' : side > 0.09 ? 'ko_shot_torso_l' : power >= 1 ? 'ko_shotbig_torso_f' : 'ko_shot_torso_f';
    this.play(name, 0.07, true);
    return true;
  }

  step(dt: number) {
    if (this.state === 'none') return;
    this.clock += dt;
    this.mixer?.update(dt);
    if (this.state === 'coming') {
      this.gone.value = Math.max(0, 1 - this.clock * 1.6);
      const left = -this.distance - this.root.position.z;
      const slow = Math.min(1, 0.25 + left * (this.pace > PACE ? 1.6 : 0.8));
      this.root.position.z += Math.min(left, this.pace * dt * slow);
      this.root.position.x = ease(this.root.position.x, 0, 0.5, dt);
      this.feet(slow);
      if (left < 0.12) {
        this.state = 'standing';
        this.play('idle', 0.7, false, Math.random() * 8);
      }
    } else if (this.state === 'falling') {
      if (!this.landed && this.bones.get('SKEL_Pelvis')!.getWorldPosition(A).y < 0.42) {
        this.landed = true;
        this.onDown();
      }
      if (this.clock > 3.1) {
        this.state = 'fading';
        this.clock = 0;
      }
    } else if (this.state === 'fading') {
      this.gone.value = Math.min(1, this.clock / 0.9);
      if (this.clock > 1.3) this.come();
    }
    // Hits push the upper body around, on top of whatever it is doing.
    const p = this.pitch.step(dt);
    const y = this.yaw.step(dt);
    const h = this.head.step(dt);
    if (Math.abs(p) + Math.abs(y) + Math.abs(h) > 0.0005) {
      for (const [name, share] of [['SKEL_Spine1', 0.35], ['SKEL_Spine2', 0.35], ['SKEL_Spine3', 0.3]] as const) {
        const bone = this.bones.get(name);
        bone?.rotateZ(p * share * 0.6);
        bone?.rotateX(y * share * 0.6);
      }
      this.bones.get('SKEL_Head')?.rotateZ(h * 0.35 + p * 0.2);
    }
  }

  /** The game marks the moments in a walk when a foot touches the ground. */
  private feet(slow: number) {
    const tags = this.moves.get(this.pace > PACE ? 'run' : 'walk')?.tags.filter((t) => t.name === 'Foot') ?? [];
    const now = this.playing?.time ?? 0;
    if (tags.some((t) => (this.lastStep <= now ? t.at > this.lastStep && t.at <= now : t.at > this.lastStep || t.at <= now))) this.onStep(Math.min(1, 3.4 / -this.root.position.z) * (0.4 + slow * 0.6));
    this.lastStep = now;
  }

  /** Everything that is drawn, for the lighting. */
  get shape(): Object3D {
    return this.root;
  }
}

const A = new Vector3();
const B = new Vector3();
const ON_RAY = new Vector3();
