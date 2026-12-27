// Flash, smoke, sparks, dust, holes in the wall and spent cases. Everything is
// kept in fixed pools, so a long burst costs no more than a short one.

import {
  AdditiveBlending, CanvasTexture, CylinderGeometry, DoubleSide, DynamicDrawUsage, Euler, Group, InstancedBufferAttribute, InstancedBufferGeometry, InstancedMesh, Matrix4, Mesh, MeshStandardMaterial,
  NormalBlending, PlaneGeometry, PointLight, Quaternion, ShaderMaterial, SpotLight, SRGBColorSpace, Vector3, type Vector4,
} from 'three';
import type { Air } from './air';
import { litBy, PARS, type World } from './light';

/** Pictures for the particles, painted here: 4 by 4. */
function sheet(): CanvasTexture {
  const size = 128;
  const c = document.createElement('canvas');
  c.width = c.height = size * 4;
  const g = c.getContext('2d')!;
  let seed = 7;
  const r = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const cell = (n: number, paint: () => void) => {
    g.save();
    g.beginPath();
    g.rect((n % 4) * size, Math.floor(n / 4) * size, size, size);
    g.clip();
    g.translate(((n % 4) + 0.5) * size, (Math.floor(n / 4) + 0.5) * size);
    paint();
    g.restore();
  };
  const ball = (x: number, y: number, radius: number, a: number, mid = 0.4) => {
    const f = g.createRadialGradient(x, y, 0, x, y, radius);
    f.addColorStop(0, `rgba(255,255,255,${a})`);
    f.addColorStop(mid, `rgba(255,255,255,${a * 0.45})`);
    f.addColorStop(1, 'rgba(255,255,255,0)');
    g.fillStyle = f;
    g.beginPath();
    g.arc(x, y, radius, 0, 7);
    g.fill();
  };
  // Four flashes: a hot middle with tongues of fire.
  for (let n = 0; n < 4; n++) cell(n, () => {
    g.globalCompositeOperation = 'lighter';
    const arms = 4 + Math.floor(r() * 3);
    const turn = r() * 6;
    for (let i = 0; i < arms; i++) {
      const angle = turn + (i / arms) * Math.PI * 2 + (r() - 0.5) * 0.5;
      const long = 32 + r() * 27;
      g.save();
      g.rotate(angle);
      for (let k = 0; k < 9; k++) ball(6 + (k / 9) * (long - 10), (r() - 0.5) * 5, 13 * (1 - k / 10) + 2, 0.3);
      g.restore();
    }
    ball(0, 0, 36, 0.9, 0.3);
  });
  // Four puffs of smoke.
  for (let n = 4; n < 8; n++) cell(n, () => {
    for (let i = 0; i < 46; i++) {
      const a = r() * 7;
      const d = Math.sqrt(r()) * 30;
      ball(Math.cos(a) * d, Math.sin(a) * d, 12 + r() * 18, 0.085, 0.5);
    }
  });
  cell(8, () => {
    // A spark: a thin line, bright in front.
    const f = g.createLinearGradient(-60, 0, 60, 0);
    f.addColorStop(0, 'rgba(255,255,255,0)');
    f.addColorStop(0.8, 'rgba(255,255,255,1)');
    f.addColorStop(1, 'rgba(255,255,255,0)');
    g.fillStyle = f;
    g.beginPath();
    g.ellipse(0, 0, 60, 9, 0, 0, 7);
    g.fill();
  });
  cell(9, () => ball(0, 0, 60, 1, 0.25));
  // Three splashes.
  for (let n = 10; n < 13; n++) cell(n, () => {
    for (let i = 0; i < 60; i++) {
      const a = r() * 7;
      const d = r() ** 1.6 * 54;
      ball(Math.cos(a) * d, Math.sin(a) * d, 2 + (1 - d / 60) * 13 * r(), 0.9, 0.7);
    }
  });
  // Chips of stone.
  cell(13, () => {
    g.fillStyle = '#fff';
    g.beginPath();
    for (let i = 0; i < 7; i++) g.lineTo(Math.cos((i / 7) * 6.283) * (20 + r() * 22), Math.sin((i / 7) * 6.283) * (20 + r() * 22));
    g.fill();
  });
  const t = new CanvasTexture(c);
  t.colorSpace = SRGBColorSpace;
  return t;
}

/** A bullet hole: dark in the middle, chipped around it. */
function hole(): CanvasTexture {
  const c = document.createElement('canvas');
  c.width = c.height = 128;
  const g = c.getContext('2d')!;
  let seed = 41;
  const r = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  g.translate(64, 64);
  const ring = (radius: number, rough: number, fill: string) => {
    g.fillStyle = fill;
    g.beginPath();
    for (let i = 0; i < 26; i++) {
      const d = radius * (1 - rough / 2 + r() * rough);
      g.lineTo(Math.cos((i / 26) * 6.283) * d, Math.sin((i / 26) * 6.283) * d);
    }
    g.fill();
  };
  const soot = g.createRadialGradient(0, 0, 8, 0, 0, 60);
  soot.addColorStop(0, 'rgba(12,11,10,.75)');
  soot.addColorStop(1, 'rgba(12,11,10,0)');
  g.fillStyle = soot;
  g.fillRect(-64, -64, 128, 128);
  ring(31, 0.55, 'rgba(150,143,134,.85)');
  ring(24, 0.4, 'rgba(96,90,84,.95)');
  ring(15, 0.3, 'rgba(20,18,17,1)');
  ring(10, 0.2, 'rgba(2,2,2,1)');
  const t = new CanvasTexture(c);
  t.colorSpace = SRGBColorSpace;
  t.anisotropy = 4;
  return t;
}

const MOST = 320;

interface Bit {
  p: Vector3;
  v: Vector3;
  born: number;
  life: number;
  size: number;
  grow: number;
  turn: number;
  spin: number;
  drag: number;
  fall: number;
  colour: [number, number, number];
  a: number;
  picture: number;
  /** Drawn out along its way, this many seconds long. */
  streak: number;
  bounce: boolean;
}

/** One kind of particles, drawn in one go. */
class Cloud {
  readonly mesh: Mesh;
  private readonly bits: Bit[] = [];
  private readonly place = new InstancedBufferAttribute(new Float32Array(MOST * 4), 4).setUsage(DynamicDrawUsage) as InstancedBufferAttribute;
  private readonly look = new InstancedBufferAttribute(new Float32Array(MOST * 4), 4).setUsage(DynamicDrawUsage) as InstancedBufferAttribute;
  private readonly along = new InstancedBufferAttribute(new Float32Array(MOST * 4), 4).setUsage(DynamicDrawUsage) as InstancedBufferAttribute;
  private readonly geometry = new InstancedBufferGeometry();

  constructor(world: World, picture: CanvasTexture, glows: boolean) {
    const plane = new PlaneGeometry(1, 1);
    this.geometry.index = plane.index;
    this.geometry.setAttribute('position', plane.getAttribute('position'));
    this.geometry.setAttribute('uv', plane.getAttribute('uv'));
    this.geometry.setAttribute('place', this.place);
    this.geometry.setAttribute('look', this.look);
    this.geometry.setAttribute('along', this.along);
    this.geometry.instanceCount = 0;
    const material = new ShaderMaterial({
      transparent: true,
      depthWrite: false,
      side: DoubleSide,
      blending: glows ? AdditiveBlending : NormalBlending,
      uniforms: { ...world, picture: { value: picture } },
      vertexShader: `
        attribute vec4 place, look, along;
        varying vec2 vUv; varying vec4 vLook; varying vec3 vMid;
        void main() {
          vLook = look; vMid = place.xyz;
          float cell = floor(along.w + 0.001), turn = fract(along.w + 0.001) * 6.2832;
          vUv = (vec2(mod(cell, 4.0), 3.0 - floor(cell / 4.0)) + uv) / 4.0;
          vec4 mid = viewMatrix * vec4(place.xyz, 1.0);
          vec2 q = position.xy;
          float far = length(along.xyz);
          if (far > 0.0) {
            vec3 a = (viewMatrix * vec4(place.xyz - along.xyz * 0.5, 1.0)).xyz, b = (viewMatrix * vec4(place.xyz + along.xyz * 0.5, 1.0)).xyz;
            vec3 ab = b - a; vec3 side = normalize(cross(ab, mid.xyz) + vec3(1e-6));
            mid.xyz += ab * q.x + side * q.y * place.w;
          } else {
            float c = cos(turn), s = sin(turn);
            mid.xy += mat2(c, s, -s, c) * q * place.w;
          }
          gl_Position = projectionMatrix * mid;
        }`,
      fragmentShader: `
        ${PARS}
        uniform sampler2D picture;
        varying vec2 vUv; varying vec4 vLook; varying vec3 vMid;
        void main() {
          float a = texture2D(picture, vUv).a * vLook.a;
          if (a < 0.003) discard;
          ${glows ? 'gl_FragColor = vec4(vLook.rgb * a, a);' : `
          vec3 to; float aimed;
          vec3 light = lampLight(vMid, vec3(0.0, 1.0, 0.0), to, aimed) * 0.4 + soundWave(vMid) * 0.2 + flash * flashColour / (0.3 + distance(vMid, flashAt));
          gl_FragColor = vec4(vLook.rgb * light, a);`}
        }`.replace('uniform sampler2D picture;', `uniform sampler2D picture; ${glows ? '' : 'uniform float flash; uniform vec3 flashAt, flashColour;'}`),
    });
    this.mesh = new Mesh(this.geometry, material);
    this.mesh.frustumCulled = false;
    this.mesh.renderOrder = glows ? 12 : 11;
  }
  add(b: Partial<Bit> & { p: Vector3 }) {
    if (this.bits.length >= MOST) this.bits.shift();
    this.bits.push({ v: new Vector3(), born: 0, life: 1, size: 0.1, grow: 0, turn: Math.random(), spin: 0, drag: 0, fall: 0, colour: [1, 1, 1], a: 1, picture: 9, streak: 0, bounce: false, ...b });
  }
  step(dt: number) {
    let n = 0;
    for (let i = this.bits.length - 1; i >= 0; i--) if ((this.bits[i].born += dt) > this.bits[i].life) this.bits.splice(i, 1);
    for (const b of this.bits) {
      if (b.born < 0) continue;
      b.v.multiplyScalar(Math.exp(-b.drag * dt));
      b.v.y -= b.fall * dt;
      b.p.addScaledVector(b.v, dt);
      if (b.bounce && b.p.y < 0.012) {
        b.p.y = 0.012;
        b.v.y = Math.abs(b.v.y) * 0.35;
        b.v.x *= 0.6;
        b.v.z *= 0.6;
      }
      const t = b.born / b.life;
      this.place.setXYZW(n, b.p.x, b.p.y, b.p.z, b.size + b.grow * Math.sqrt(t));
      this.look.setXYZW(n, b.colour[0], b.colour[1], b.colour[2], b.a * (1 - t) * Math.min(1, b.born / 0.012 + 0.4));
      const turn = (((b.turn + b.spin * b.born) % 1) + 1) % 1;
      this.along.setXYZW(n, b.v.x * b.streak, b.v.y * b.streak, b.v.z * b.streak, b.picture + turn * 0.998);
      n++;
    }
    this.geometry.instanceCount = n;
    this.mesh.visible = n > 0;
    if (n) this.place.needsUpdate = this.look.needsUpdate = this.along.needsUpdate = true;
  }
  clear() {
    this.bits.length = 0;
  }
  dispose() {
    this.geometry.dispose();
    (this.mesh.material as ShaderMaterial).dispose();
  }
}

const HOLES = 72;
const CASES = 36;
const FLASH = [1, 0.72, 0.4] as const;

interface Case {
  p: Vector3;
  v: Vector3;
  e: Euler;
  w: Vector3;
  size: number;
}

export class Effects {
  readonly root = new Group();
  private readonly picture = sheet();
  private readonly holePicture = hole();
  private readonly glow: Cloud;
  private readonly smoke: Cloud;
  private readonly holes: InstancedMesh;
  private readonly cases: InstancedMesh;
  private readonly flying: Case[] = [];
  private nextHole = 0;
  private nextCase = 0;
  private flash = 0;
  /** Lights up everything near the muzzle. */
  private readonly near = new PointLight(0xffb066, 0, 22, 1.7);
  /** Throws the shadow of whoever stands in front. */
  readonly far = new SpotLight(0xffb066, 0, 40, 0.62, 0.8, 1.35);
  private readonly shared = { flash: { value: 0 }, flashAt: { value: new Vector3() }, flashColour: { value: new Vector3(...FLASH) } };
  private smokeLeft = 0;
  private readonly muzzle = new Vector3();
  /** The lamp of the air that shows the flash. */
  airLamp = -1;

  constructor(world: World, private readonly air: Air) {
    this.glow = new Cloud(world, this.picture, true);
    this.smoke = new Cloud(world, this.picture, false);
    Object.assign((this.smoke.mesh.material as ShaderMaterial).uniforms, this.shared);

    const decal = new MeshStandardMaterial({ map: this.holePicture, transparent: true, depthWrite: false, roughness: 1, polygonOffset: true, polygonOffsetFactor: -4, polygonOffsetUnits: -4 });
    this.holes = new InstancedMesh(new PlaneGeometry(1, 1), litBy(world, decal), HOLES);
    const brass = new MeshStandardMaterial({ color: 0xc89a4a, metalness: 1, roughness: 0.28 });
    this.cases = new InstancedMesh(new CylinderGeometry(0.5, 0.5, 1, 10), litBy(world, brass), CASES);
    for (const m of [this.holes, this.cases]) {
      m.frustumCulled = false;
      m.instanceMatrix.setUsage(DynamicDrawUsage);
      for (let i = 0; i < m.count; i++) m.setMatrixAt(i, NONE);
    }
    this.far.castShadow = true;
    this.far.shadow.mapSize.set(1024, 1024);
    this.far.shadow.camera.near = 0.8;
    this.far.shadow.camera.far = 40;
    this.far.shadow.bias = -0.0006;
    this.far.shadow.autoUpdate = false;
    this.root.add(this.glow.mesh, this.smoke.mesh, this.holes, this.cases, this.near, this.far, this.far.target);
  }

  /** `size`: 1 is a rifle; a suppressor leaves almost nothing. */
  shot(muzzle: Vector3, along: Vector3, size: number, quiet: boolean) {
    const r = Math.random;
    this.muzzle.copy(muzzle);
    const s = quiet ? 0.22 : size;
    this.flash = quiet ? 0.12 : 1;
    this.near.position.copy(muzzle).addScaledVector(along, 0.12);
    this.far.position.copy(muzzle);
    this.far.target.position.copy(muzzle).addScaledVector(along, 10);
    this.far.shadow.needsUpdate = !quiet;
    this.shared.flashAt.value.copy(this.near.position);
    if (!quiet) {
      const hot: [number, number, number] = [26, 15, 6.5];
      this.glow.add({ p: muzzle.clone().addScaledVector(along, 0.05 * s), life: 0.045, size: 0.34 * s, grow: 0.08, picture: Math.floor(r() * 4), colour: hot });
      this.glow.add({ p: muzzle.clone().addScaledVector(along, 0.16 * s), life: 0.038, size: 0.24 * s, grow: 0.06, picture: Math.floor(r() * 4), colour: hot });
      this.glow.add({ p: muzzle.clone(), life: 0.06, size: 0.9 * s, picture: 9, colour: [1.6, 0.85, 0.35], a: 0.55 });
      for (let i = 0; i < 7 * s; i++) this.glow.add({ p: muzzle.clone(), v: along.clone().multiplyScalar(5 + r() * 12).add(any(2.6)), life: 0.08 + r() * 0.16, size: 0.006, streak: 0.016, picture: 8, colour: [14, 7, 2.4], drag: 5, fall: 5 });
    }
    for (let i = 0; i < (quiet ? 2 : 4); i++) {
      this.smoke.add({
        p: muzzle.clone().addScaledVector(along, r() * 0.12), v: along.clone().multiplyScalar(1.1 + r() * 2.2).add(any(0.35)), drag: 3.4, fall: -0.22,
        life: 0.55 + r() * 0.8, size: 0.05, grow: 0.42 * (0.6 + s * 0.5), picture: 4 + Math.floor(r() * 4), spin: (r() - 0.5) * 0.2, colour: [0.8, 0.8, 0.82], a: 0.2,
      });
    }
    this.smokeLeft = 1.4;
  }

  /** Somebody else fires, over there. */
  distant(from: Vector3, big: number) {
    const r = Math.random;
    this.near.position.copy(from);
    this.flash = 1;
    this.shared.flashAt.value.copy(from);
    this.glow.add({ p: from.clone(), life: 0.055, size: 0.5 * big, grow: 0.2, picture: Math.floor(r() * 4), colour: [30, 18, 8] });
    this.glow.add({ p: from.clone(), life: 0.09, size: 2.6 * big, picture: 9, colour: [1.5, 0.85, 0.4], a: 0.6 });
    for (let i = 0; i < 2; i++) this.smoke.add({ p: from.clone(), v: any(0.6), drag: 2, life: 1 + r(), size: 0.2, grow: 0.9 * big, picture: 4 + Math.floor(r() * 4), colour: [0.8, 0.8, 0.82], a: 0.22 });
  }

  tracer(from: Vector3, to: Vector3) {
    const way = to.clone().sub(from);
    const far = way.length();
    if (far < 2) return;
    const speed = 230;
    way.normalize();
    this.glow.add({ p: from.clone().addScaledVector(way, 1), v: way.multiplyScalar(speed), life: Math.max(0.012, (far - 1.5) / speed), size: 0.013, streak: 0.011, picture: 8, colour: [9, 6, 3], a: 1.6 });
  }

  /** A hit on wall, floor or ceiling. */
  wall(at: Vector3, normal: Vector3, size: number) {
    const r = Math.random;
    TURN.setFromUnitVectors(FACE, normal).multiply(new Quaternion().setFromAxisAngle(FACE, r() * 7));
    const wide = (0.05 + r() * 0.03) * (0.75 + size * 0.35);
    PUT.compose(at.clone().addScaledVector(normal, 0.004), TURN, new Vector3(wide * 1.7, wide * 1.7, 1));
    this.holes.setMatrixAt(this.nextHole++ % HOLES, PUT);
    this.holes.instanceMatrix.needsUpdate = true;
    for (let i = 0; i < 8; i++) this.glow.add({ p: at.clone(), v: normal.clone().multiplyScalar(1.5 + r() * 5).add(any(3.2)), life: 0.12 + r() * 0.4, size: 0.008, streak: 0.02, picture: 8, colour: [12, 7, 3], drag: 1.4, fall: 9, bounce: true });
    for (let i = 0; i < 6; i++) this.smoke.add({ p: at.clone(), v: normal.clone().multiplyScalar(1.2 + r() * 3).add(any(1.8)), life: 0.5 + r() * 0.5, size: 0.012 + r() * 0.014, spin: r() * 3, picture: 13, colour: [0.55, 0.53, 0.5], a: 1, fall: 9, bounce: true });
    for (let i = 0; i < 4; i++) this.smoke.add({ p: at.clone().addScaledVector(normal, 0.04), v: normal.clone().multiplyScalar(0.7 + r() * 1.5).add(any(0.5)), drag: 3, life: 0.7 + r() * 0.9, size: 0.1, grow: 0.7, picture: 4 + Math.floor(r() * 4), spin: (r() - 0.5) * 0.1, colour: [0.75, 0.72, 0.67], a: 0.34 });
  }

  /** A hit on somebody. */
  flesh(at: Vector3, along: Vector3, head: boolean) {
    const r = Math.random;
    const red: [number, number, number] = [0.3, 0.016, 0.012];
    for (let i = 0; i < (head ? 5 : 3); i++) this.smoke.add({ p: at.clone(), v: along.clone().multiplyScalar(-0.5 + r() * 1.6).add(any(head ? 1 : 0.6)), drag: 4, fall: 1, life: 0.3 + r() * 0.3, size: 0.07, grow: head ? 0.5 : 0.3, picture: 10 + Math.floor(r() * 3), spin: (r() - 0.5) * 0.4, colour: red, a: 0.85 });
    for (let i = 0; i < (head ? 22 : 11); i++) this.smoke.add({ p: at.clone(), v: along.clone().multiplyScalar(-1 + r() * 4).add(any(head ? 2.6 : 1.7)), life: 0.35 + r() * 0.5, size: 0.008 + r() * 0.012, streak: 0.014, picture: 9, colour: red, fall: 9.8, a: 1, bounce: true });
  }

  /** A spent case jumps out of the gun. `size` in metres: width, length. */
  eject(at: Vector3, side: Vector3, size: number) {
    const r = Math.random;
    this.flying[this.nextCase++ % CASES] = {
      p: at.clone(), v: side.clone().multiplyScalar(2.3 + r() * 0.9).add(new Vector3((r() - 0.5) * 0.4, 1 + r() * 0.7, -0.5 - r() * 0.7)),
      e: new Euler(r() * 6, r() * 6, r() * 6), w: new Vector3(20 + r() * 20, r() * 14, 20 + r() * 24), size,
    };
  }

  step(dt: number) {
    this.flash *= Math.exp(-dt * 34);
    if (this.flash < 0.004) this.flash = 0;
    this.near.intensity = this.flash * 11;
    this.far.intensity = this.flash * 190;
    this.shared.flash.value = this.flash * 1.6;
    if (this.airLamp >= 0) {
      const p = this.near.position;
      (this.air.at[this.airLamp] as Vector4).set(p.x, p.y, p.z, 0.16);
      this.air.colour[this.airLamp].set(...FLASH).multiplyScalar(this.flash * 0.9);
    }
    if (this.smokeLeft > 0) {
      // The barrel keeps smoking for a moment.
      this.smokeLeft -= dt;
      if (Math.random() < dt * 16) this.smoke.add({ p: this.muzzle.clone(), v: new Vector3((Math.random() - 0.5) * 0.08, 0.26 + Math.random() * 0.12, 0), life: 1 + Math.random() * 0.6, size: 0.018, grow: 0.13, picture: 4 + Math.floor(Math.random() * 4), spin: 0.1, colour: [0.8, 0.8, 0.82], a: 0.13 * Math.min(1, this.smokeLeft) });
    }
    this.glow.step(dt);
    this.smoke.step(dt);
    this.flying.forEach((c, i) => {
      if (c.size <= 0) return;
      c.v.y -= 9.8 * dt;
      c.p.addScaledVector(c.v, dt);
      c.e.x += c.w.x * dt;
      c.e.y += c.w.y * dt;
      c.e.z += c.w.z * dt;
      const floor = c.size * 0.5;
      if (c.p.y < floor) {
        c.p.y = floor;
        if (Math.abs(c.v.y) < 0.4) {
          // It has come to rest, lying on its side.
          c.v.set(0, 0, 0);
          c.w.set(0, 0, 0);
          c.e.set(Math.PI / 2, 0, c.e.z, 'XYZ');
        } else {
          c.v.y = Math.abs(c.v.y) * 0.38;
          c.v.x *= 0.6;
          c.v.z *= 0.6;
          c.w.multiplyScalar(0.5);
        }
      }
      PUT.compose(c.p, TURN.setFromEuler(c.e), SIZE.set(c.size, c.size * 4.2, c.size));
      this.cases.setMatrixAt(i, PUT);
    });
    if (this.flying.length) this.cases.instanceMatrix.needsUpdate = true;
  }
  /** The barrel moves while it still smokes. */
  follow(muzzle: Vector3) {
    this.muzzle.copy(muzzle);
  }
  clear() {
    this.glow.clear();
    this.smoke.clear();
    this.flying.length = 0;
    this.flash = this.smokeLeft = 0;
    for (const m of [this.holes, this.cases]) {
      for (let i = 0; i < m.count; i++) m.setMatrixAt(i, NONE);
      m.instanceMatrix.needsUpdate = true;
    }
  }
  /** False when nothing moves any more. */
  get busy() {
    return this.flash > 0 || this.smokeLeft > 0 || this.glow.mesh.visible || this.smoke.mesh.visible;
  }
  dispose() {
    this.glow.dispose();
    this.smoke.dispose();
    this.picture.dispose();
    this.holePicture.dispose();
    this.far.shadow.dispose();
    for (const m of [this.holes, this.cases]) {
      m.geometry.dispose();
      (m.material as MeshStandardMaterial).dispose();
      m.dispose();
    }
  }
}

const any = (size: number) => new Vector3((Math.random() - 0.5) * size, (Math.random() - 0.5) * size, (Math.random() - 0.5) * size);
const NONE = new Matrix4().makeScale(0, 0, 0);
const PUT = new Matrix4();
const TURN = new Quaternion();
const SIZE = new Vector3();
const FACE = new Vector3(0, 0, 1);
