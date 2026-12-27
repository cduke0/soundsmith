// The player's own hands and gun.

import {
  AnimationMixer, Box3, Group, LoopOnce, Matrix4, Object3D, Quaternion, Vector3,
  type AnimationAction, type AnimationClip, type Material, type Mesh, type SkinnedMesh,
} from 'three';
import type { GunLook, GunPart } from '../../../lib/api';
import type { ReloadTimes } from '../gunfire';
import type { Assets, Move } from './assets';
import type { Job } from './work';
import { clone } from 'three/addons/utils/SkeletonUtils.js';
import { ease, Spring } from './spring';
import { MOVER } from './wire';

/** Whose arms these are: long sleeves and gloves, so they fit anyone. */
const ARMS = 's_m_y_swat_01';
const ARM_BONES = /_[LR]_(Forearm|Hand|Finger)|(RB|MH)_[LR]_(Fore|Elbow|Hand)|(PH|IK)_[LR]_Hand/;

const FIRST_PERSON = 'weapons@first_person@aim_rng@generic@';

/**
 * Where a gun gets a movement that its own files lack. The game has a list for
 * this, but the one of the base game is not text and is not read.
 */
export function borrowed(hands: string[]): [name: string, dictionary: string][] {
  const family = hands.find((d) => d.includes(FIRST_PERSON))?.split(FIRST_PERSON)[1].split('@')[0];
  if (!family) return [];
  const out: [string, string][] = [family, 'assault_rifle'].map((f) => ['aim_med_loop', `${FIRST_PERSON}${f}@shared@core`]);
  // Some pistols only have the reload of the gun itself. The hands do the same as with this one.
  if (family === 'pistol') out.push(['reload_aim', `${FIRST_PERSON}pistol@pistol_str`]);
  return out;
}

/** Leaves only the arms of a person: the rest would be in front of the eyes. */
function armsOnly(person: Object3D) {
  person.traverse((o) => {
    const mesh = o as SkinnedMesh;
    if (!mesh.isSkinnedMesh) return;
    const { geometry: g, skeleton } = mesh;
    const arm = skeleton.bones.map((b) => ARM_BONES.test(b.name));
    const bones = g.getAttribute('skinIndex');
    const weights = g.getAttribute('skinWeight');
    const index = g.index!;
    const onArm = (v: number) => {
      let sum = 0;
      for (let k = 0; k < 4; k++) if (arm[bones.getComponent(v, k)]) sum += weights.getComponent(v, k);
      return sum > 0.6;
    };
    const kept: number[] = [];
    for (let i = 0; i < index.count; i += 3) {
      const three = [index.getX(i), index.getX(i + 1), index.getX(i + 2)];
      if (three.every(onArm)) kept.push(...three);
    }
    if (!kept.length) {
      mesh.visible = false;
      return;
    }
    mesh.geometry = g.clone();
    mesh.geometry.setIndex(kept);
    mesh.frustumCulled = false;
  });
}

/** Heights that a gun fills when it is cut lengthwise, a little beside its middle. From low to high. */
function filled(triangles: Vector3[][], beside: number): [number, number][] {
  const all: [number, number][] = [];
  for (const three of triangles) {
    const d = three.map((v) => v.z - beside);
    if (Math.min(...d) >= 0 || Math.max(...d) <= 0) continue;
    const heights: number[] = [];
    for (let i = 0; i < 3; i++) {
      const j = (i + 1) % 3;
      if (d[i] < 0 !== d[j] < 0) heights.push(three[i].y + ((three[j].y - three[i].y) * d[i]) / (d[i] - d[j]));
    }
    all.push([Math.min(...heights), Math.max(...heights)]);
  }
  all.sort((p, q) => p[0] - q[0]);
  const out: [number, number][] = [];
  for (const [low, high] of all) {
    const last = out.at(-1);
    if (last && low <= last[1] + 1e-5) last[1] = Math.max(last[1], high);
    else out.push([low, high]);
  }
  return out;
}

/**
 * Where the eye has to be to look along a gun's sights: x along the barrel, y
 * up. No name in the models tells, so it is measured from the shape. A hood
 * around the front sight leaves an opening that goes all the way through, and
 * its lower edge is the tip of the post. Without a hood the highest point of
 * the gun is the one to look over.
 */
export function sightLine(gun: Object3D, without: (Object3D | null)[] = []): { front: Vector3; rear: Vector3; relief: number; handle: boolean } {
  const own = new Matrix4().copy(gun.matrixWorld).invert();
  const triangles: Vector3[][] = [];
  let [first, last, top] = [Infinity, -Infinity, -Infinity];
  const add = (o: Object3D) => {
    if (without.includes(o)) return;
    const mesh = o as SkinnedMesh;
    const p = mesh.geometry?.getAttribute('position');
    if (p && !(mesh.material as Material).transparent) {
      const { index } = mesh.geometry;
      const corners = Array.from({ length: p.count }, (_, i) => {
        const v = new Vector3().fromBufferAttribute(p, i);
        // Parts such as the slide hang on a bone of their own.
        return mesh.isSkinnedMesh ? v : v.applyMatrix4(mesh.matrixWorld).applyMatrix4(own);
      });
      for (const v of corners) {
        first = Math.min(first, v.x);
        last = Math.max(last, v.x);
        top = Math.max(top, v.y);
      }
      for (let i = 0; i < (index?.count ?? p.count); i += 3) triangles.push([0, 1, 2].map((k) => corners[index ? index.getX(i + k) : i + k]));
    }
    o.children.forEach(add);
  };
  add(gun);

  const opening = (cut: [number, number][]) => {
    const hood = cut.at(-1);
    const below = cut.at(-2);
    if (!hood || !below || hood[1] - hood[0] > 0.03) return null;
    const high = hood[0] - below[1];
    if (high < 0.0012) return null;
    // Red dots float a third of the way up in their window. Through a handle or a large frame one looks near its lower edge.
    return below[1] + (high < 0.009 ? 0 : high < 0.014 ? 0.35 * high : 0.012);
  };
  // Never exactly in the middle, where many triangles meet.
  let beside = 0.0003;
  const cut = filled(triangles, beside);
  let height = opening(cut) ?? cut.at(-1)?.[1] ?? 0.09;
  // An opening as wide as a hand is a carrying handle.
  const handle = height !== cut.at(-1)?.[1] && cut.length > 1 && cut.at(-1)![0] - cut.at(-2)![1] > 0.05;
  if (cut.length && top - cut.at(-1)![1] > 0.008) {
    // Launchers have their sights on the side: the widest opening there is to look through.
    const high = triangles.flat().filter((v) => v.y > top - 0.012);
    const from = Math.min(...high.map((v) => v.z));
    const to = Math.max(...high.map((v) => v.z));
    let run: { at: number; height: number }[] = [];
    let best = run;
    for (let at = from + 0.0003; at < to; at += 0.0015) {
      const through = opening(filled(triangles, at));
      if (through === null || through < top - 0.05) run = [];
      else run.push({ at, height: through });
      if (run.length > best.length) best = run;
    }
    if (best.length) ({ at: beside, height } = best[Math.floor(best.length / 2)]);
  }
  height += 0.0006;
  const rear = gun.getObjectByName('Gun_Sight_rear') ?? gun.getObjectByName('Gun_Sight_Rear');
  const back = rear ? rear.getWorldPosition(new Vector3()).applyMatrix4(own).x : first + (last - first) * 0.35;
  return { front: new Vector3(Math.max(back + 0.1, last), height, beside), rear: new Vector3(back, height, beside), relief: 0.17, handle };
}

const at = (o: Object3D, space: Object3D) => space.worldToLocal(o.getWorldPosition(new Vector3()));
/** Only what turns and moves bones: where the person stands, or the gun lies, does not matter here. */
const still = (clip: AnimationClip, person?: Object3D) => {
  const c = clip.clone();
  c.tracks = c.tracks.filter((t) => !t.name.startsWith(`${MOVER}.`) && (!person || !t.name.startsWith(`${person.name}.`)) && !person?.children.some((o) => t.name.startsWith(`${o.name}.`) && !o.name.startsWith('SKEL_')));
  return c;
};

/**
 * When the magazine is where, in seconds into a reload: gone from the gun, in
 * the left hand, and in the gun again. The game lets the old one fall, puts it
 * back at once, and hides it in between; `gone` is that jump.
 */
export function magazineTimes(hands: Move, gun: Move | undefined): { gone: number; held: number; home: number } | null {
  const when = (name: string) => [...hands.tags, ...(gun?.tags ?? [])].find((t) => t.name === name)?.at;
  const held = when('CreateAmmoClipInLeftHand');
  const home = when('CreateAmmoClip');
  if (held === undefined || home === undefined || home <= held) return null;
  const track = gun?.clip.tracks.find((t) => t.name === 'WAPClip.position');
  let gone = held;
  let most = 0.04;
  for (let i = 1; track && i < track.times.length && track.times[i - 1] < home; i++) {
    const v = track.values;
    const far = Math.hypot(v[i * 3] - v[i * 3 - 3], v[i * 3 + 1] - v[i * 3 - 2], v[i * 3 + 2] - v[i * 3 - 1]);
    if (far <= most) continue;
    most = far;
    gone = track.times[i - 1];
  }
  return { gone, held, home };
}

/** Puts a part on a gun, bone on bone. */
function join(gun: Object3D, bone: string, part: Object3D, own: string) {
  part.updateMatrixWorld(true);
  const from = part.getObjectByName(own);
  if (from) new Matrix4().copy(from.matrixWorld).invert().decompose(part.position, part.quaternion, part.scale);
  (gun.getObjectByName(bone) ?? gun).add(part);
}

/** The movements that are used. Those that start with `w_` move the parts of the gun. */
const HOLD = 'aim_med_loop';
const MOVES = [HOLD, 'reload_aim', 'reload_aim_empty'].flatMap((m) => [m, `w_${m}`]);

/** A gun that is loaded and can be taken in the hands. */
export interface Held {
  gun: Group;
  person: Group;
  moves: Map<string, Move>;
  magazine: { inGun: Object3D; own: string } | null;
  suppressor: Object3D | null;
  scoped: boolean;
}

export class ViewModel {
  /** Goes on the camera. Turns around the eye. */
  readonly root = new Group();
  /** The end of the barrel. */
  readonly muzzle = new Object3D();
  /** Where spent cases come out. */
  readonly port = new Object3D();
  private readonly pose = new Group();
  private person: Group | null = null;
  private mixer: AnimationMixer | null = null;
  private gunMixer: AnimationMixer | null = null;
  private gun: Group | null = null;
  private bolt: { bone: Object3D; home: Vector3 } | null = null;
  private moves = new Map<string, Move>();
  private playing: AnimationAction | null = null;
  private readonly eye = new Vector3();
  private readonly hip = { p: new Vector3(), q: new Quaternion() };
  private readonly sights = { p: new Vector3(), q: new Quaternion() };
  /** 0 from the hip, 1 along the sights. */
  aim = 0;
  aiming = false;
  private readonly back = new Spring(5.5, 0.62);
  private readonly up = new Spring(4.6, 0.55);
  private readonly roll = new Spring(5, 0.4);
  private readonly side = new Spring(4.2, 0.5);
  private readonly slide = new Spring(16, 0.9);
  private readonly lagX = new Spring(2.4, 0.75);
  private readonly lagY = new Spring(2.4, 0.75);
  /** A new gun comes up from below. */
  private readonly raise = new Spring(1.9, 0.85);
  private time = 0;
  private suppressor: Object3D | null = null;
  private quietEnd: Object3D | null = null;
  /** The magazine in the gun, and the one that the left hand brings. */
  private magazine: { inGun: Object3D; inHand: Object3D } | null = null;
  private times: ReturnType<typeof magazineTimes> = null;
  /** Lowers the gun out of sight. */
  away = false;
  /** Whether it has a scope to look through. */
  scoped = false;
  /** How hard this gun kicks: 1 is a rifle. */
  kick = 1;

  constructor(private readonly assets: Assets) {
    this.root.add(this.pose);
  }

  /** Reads another gun from the game. The one in the hands stays there until `take`. */
  async load(look: GunLook, job: Job): Promise<Held> {
    const some = async (p: GunPart | null) => p && { ...p, model: await this.assets.model(p.model, job, look.tint).catch(() => null) };
    const both = Promise.all([this.person ?? this.assets.model(ARMS, job), this.assets.model(look.model, job, look.tint)]);
    const ofGun = (clip: string) => clip.startsWith('w_');
    const whose = both.then(([person, gun]) => (clip: string) => (ofGun(clip) ? gun : person));
    const book = (dictionary: string) => this.assets.clips(dictionary, MOVES, whose, job).catch(() => new Map<string, Move>());
    const [[person, gun], parts, end, books] = await job.all([both, Promise.all(look.parts.map(some)), some(look.suppressor), Promise.all(look.hands.map(book))]);
    if (!this.person) armsOnly(person);
    const moves = new Map<string, Move>();
    const learn = (book: Map<string, Move>) => {
      for (const [name, move] of book) if (!moves.has(name)) moves.set(name, { ...move, clip: still(move.clip, ofGun(name) ? undefined : person) });
    };
    books.forEach(learn);
    for (const [name, from] of borrowed(look.hands)) {
      if (!moves.has(name)) learn(await book(from));
    }
    for (const p of parts) if (p?.model) join(gun, p.bone, p.model, p.own_bone);
    if (end?.model) join(gun, end.bone, end.model, end.own_bone);
    gun.traverse((o) => {
      o.frustumCulled = false;
      if ((o as Mesh).isMesh) o.castShadow = false;
    });
    job.check();
    const mag = parts.find((p) => p?.bone === 'WAPClip' && p.model);
    return {
      gun, person, moves, magazine: mag ? { inGun: mag.model!, own: mag.own_bone } : null, suppressor: end?.model ?? null,
      scoped: look.parts.some((p) => p.model.startsWith('w_at_scope')),
    };
  }

  /** Puts a gun in the hands. */
  take({ gun, person, moves, magazine, suppressor, scoped }: Held) {
    if (!this.person) {
      this.person = person;
      this.pose.add(person);
      this.mixer = new AnimationMixer(person);
    }
    this.gun?.removeFromParent();
    this.scoped = scoped;
    this.mixer!.stopAllAction();
    for (const { clip } of this.moves.values()) this.mixer!.uncacheClip(clip);
    // Nothing to blend from: the new gun is held right away, which is also what gets measured.
    this.playing = null;
    this.moves = moves;

    this.gun = gun;
    this.gunMixer = new AnimationMixer(gun);
    this.magazine?.inHand.removeFromParent();
    this.magazine?.inHand.traverse((o) => (o as SkinnedMesh).skeleton?.dispose());
    this.magazine = null;
    const palm = person.getObjectByName('PH_L_Hand');
    if (magazine && palm) {
      const inHand = clone(magazine.inGun);
      inHand.position.set(0, 0, 0);
      inHand.quaternion.identity();
      inHand.visible = false;
      inHand.traverse((o) => (o.frustumCulled = false));
      join(palm, 'PH_L_Hand', inHand, magazine.own);
      this.magazine = { inGun: magazine.inGun, inHand };
    }
    const before = this.suppressor?.visible ?? false;
    this.suppressor = suppressor;
    if (suppressor) suppressor.visible = before;
    // The gun lies in the hand by its grip.
    gun.updateMatrixWorld(true);
    const grip = gun.getObjectByName('Gun_GripR');
    const inHand = grip ? new Matrix4().copy(gun.matrixWorld).invert().multiply(grip.matrixWorld).invert() : new Matrix4();
    inHand.decompose(gun.position, gun.quaternion, gun.scale);
    (person.getObjectByName('PH_R_Hand') ?? person).add(gun);

    const barrel = gun.getObjectByName('Gun_Muzzle');
    this.quietEnd = this.suppressor?.getObjectByName('Gun_Muzzle') ?? null;
    (barrel ?? gun).add(this.muzzle);
    this.muzzle.position.set(0, 0, 0);
    if (!barrel) {
      const box = new Box3().setFromObject(gun);
      this.muzzle.position.set(box.max.distanceTo(box.min) / 2, 0, 0);
    }
    (gun.getObjectByName('Gun_VFX_Eject') ?? gun).add(this.port);
    const cock = gun.getObjectByName('Gun_Cock1') ?? gun.getObjectByName('Gun_Cock');
    this.bolt = cock ? { bone: cock, home: cock.position.clone() } : null;

    this.play(HOLD, 0);
    this.mixer!.update(0);
    this.measure();
    this.slide.rest();
  }
  /** Comes up from below. */
  rise() {
    this.raise.value = 1;
    this.raise.speed = 0;
  }

  /** With or without a suppressor. */
  hush(on: boolean) {
    if (this.suppressor) this.suppressor.visible = on;
    const end = (on && this.quietEnd) || this.gun?.getObjectByName('Gun_Muzzle');
    if (end) end.add(this.muzzle);
  }

  /** Works out where the gun has to be for the eye to look along its sights. */
  private measure() {
    const { pose, person, gun, eye, hip, sights } = this;
    if (!person || !gun) return;
    pose.position.set(0, 0, 0);
    pose.quaternion.identity();
    this.root.updateMatrixWorld(true);
    const head = person.getObjectByName('SKEL_Head');
    if (head) eye.copy(at(head, pose));
    hip.p.copy(eye).negate().add(HIP);
    hip.q.identity();
    // Short guns and those held low would be out of sight.
    const end = gun.getObjectByName('Gun_Muzzle');
    if (end) {
      const { y, z } = at(end, pose).add(hip.p);
      hip.p.y += Math.min(0.14, Math.max(0, z * LOWEST - y));
    }

    // The eye looks straight along the barrel, at the height of the sights.
    const line = sightLine(gun, [this.suppressor, this.magazine?.inGun ?? null]);
    if (line.handle) {
      // Nothing to look along: it only comes a little closer.
      sights.p.copy(hip.p).add(CLOSER);
      sights.q.identity();
      return;
    }
    const from = pose.worldToLocal(gun.localToWorld(line.rear.clone()));
    const along = pose.worldToLocal(gun.localToWorld(line.front.clone())).sub(from).normalize();
    const top = pose.worldToLocal(gun.localToWorld(line.rear.clone().add(Y))).sub(from).normalize();
    const m = new Matrix4().lookAt(new Vector3(), along, top);
    sights.q.setFromRotationMatrix(m).invert();
    sights.p.copy(from).applyQuaternion(sights.q).negate().add(new Vector3(0, 0, -line.relief));
  }

  private play(name: string, fade = 0.12, once = false): AnimationAction | null {
    const move = this.moves.get(name);
    if (!move || !this.mixer) return null;
    const action = this.mixer.clipAction(move.clip);
    action.reset();
    if (once) {
      action.setLoop(LoopOnce, 1);
      action.clampWhenFinished = true;
    }
    action.play();
    if (this.playing && this.playing !== action) this.playing.crossFadeTo(action, fade, false);
    this.playing = action;
    return action;
  }

  /** How long this gun takes to reload, and when the game plays its sounds. Null when the game has no movement for it. */
  reloadTimes(empty: boolean): ReloadTimes | null {
    const { hands, gun } = this.reloading(empty);
    if (!hands) return null;
    const tags = [...hands.tags, ...(gun?.tags ?? [])];
    const when = (name: string) => tags.filter((t) => t.name.startsWith(name)).at(-1)?.at;
    return { length: hands.clip.duration, mag_out: when('clipout'), mag_in: when('clipin'), action: when('chamber') };
  }

  /** An empty gun also has to be cocked, for which some have a movement of its own. */
  private reloading(empty: boolean) {
    const name = empty && this.moves.has('reload_aim_empty') ? 'reload_aim_empty' : 'reload_aim';
    return { name, hands: this.moves.get(name), gun: this.moves.get(`w_${name}`) };
  }

  reload(empty: boolean) {
    const { name, hands, gun } = this.reloading(empty);
    if (!hands || !this.play(name, 0.14, true)) return;
    this.times = magazineTimes(hands, gun);
    if (gun && this.gunMixer) {
      this.gunMixer.stopAllAction();
      const action = this.gunMixer.clipAction(gun.clip);
      action.reset();
      action.setLoop(LoopOnce, 1);
      action.play();
    }
  }

  /** Shows the magazine where it is at this moment of a reload. */
  private swap() {
    const { magazine: m, times, playing } = this;
    if (!m) return;
    const t = playing?.loop === LoopOnce && times ? playing.time : null;
    m.inGun.visible = t === null || t < times!.gone || t >= times!.home;
    m.inHand.visible = t !== null && t >= times!.held && t < times!.home;
  }

  fire() {
    const k = this.kick * (this.aiming ? 0.62 : 1);
    this.back.kick(1.5 * k);
    this.up.kick(2.1 * k);
    this.side.kick((Math.random() - 0.5) * 1.3 * k);
    this.roll.kick((Math.random() - 0.5) * 3.4 * k);
    this.slide.value = 1;
    this.slide.speed = 0;
  }

  /** `turnX` and `turnY`: how fast the view turns, for the gun to trail behind. */
  step(dt: number, turnX: number, turnY: number, calm: boolean) {
    this.time += dt;
    if (this.playing && this.playing.loop === LoopOnce && this.playing.time >= this.playing.getClip().duration - 0.16) this.play(HOLD, 0.16);
    this.mixer?.update(dt);
    this.gunMixer?.update(dt);
    this.swap();
    this.aim = ease(this.aim, this.aiming && this.playing?.loop !== LoopOnce ? 1 : 0, 13, dt);
    const a = this.aim * this.aim * (3 - 2 * this.aim);
    const { pose, hip, sights, time } = this;
    pose.position.lerpVectors(hip.p, sights.p, a);
    pose.quaternion.slerpQuaternions(hip.q, sights.q, a);

    const free = calm ? 0 : 1 - a * 0.85;
    this.lagX.goal = Math.max(-1, Math.min(1, turnX * 0.35)) * free;
    this.lagY.goal = Math.max(-1, Math.min(1, turnY * 0.35)) * free;
    const lx = this.lagX.step(dt);
    const ly = this.lagY.step(dt);
    const back = this.back.step(dt);
    const up = this.up.step(dt);
    const side = this.side.step(dt);
    const roll = this.roll.step(dt);
    this.raise.goal = this.away ? 1.3 : 0;
    const raise = this.raise.step(dt);
    const shake = calm ? 0.35 : 1;
    // Breath: a slow figure of eight.
    const bx = Math.sin(time * 0.9) * 0.0035 * free;
    const by = Math.sin(time * 1.8) * 0.0024 * free;
    pose.position.x += bx - lx * 0.03 + side * 0.012 * shake;
    pose.position.y += by - ly * 0.02 - raise * 0.34 + up * 0.008 * shake;
    pose.position.z += back * 0.07 * shake;
    TURN.set(up * 0.075 * shake - raise * 0.7 + ly * 0.05 + by * 2, side * 0.05 * shake - lx * 0.07 + bx, roll * 0.045 * shake - lx * 0.06);
    pose.quaternion.premultiply(new Quaternion().setFromAxisAngle(X, TURN.x).multiply(new Quaternion().setFromAxisAngle(Y, TURN.y)).multiply(new Quaternion().setFromAxisAngle(Z, TURN.z)));
    if (this.bolt && this.playing?.loop !== LoopOnce) this.bolt.bone.position.copy(this.bolt.home).addScaledVector(X, -Math.max(0, this.slide.step(dt)) * 0.055);
  }

  /** How far the view itself is thrown up by the shots, in radians. */
  get climb() {
    return this.up.value * 0.02;
  }
}

/** Moves the gun from where the game holds it further into the lower right corner, out of the way of the view. */
const HIP = new Vector3(0.05, -0.05, -0.03);
const CLOSER = new Vector3(-0.05, 0.015, 0.02);
/** How far below the middle a muzzle may be, for every metre away. */
const LOWEST = 0.16;
const X = new Vector3(1, 0, 0);
const Y = new Vector3(0, 1, 0);
const Z = new Vector3(0, 0, 1);
const TURN = new Vector3();
