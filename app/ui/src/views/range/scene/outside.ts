// What a place under the open sky has on top: wet ground, a night sky with the
// glow of the city, and rain. All of it is made here, without any pictures.

import {
  AdditiveBlending, BackSide, CanvasTexture, DataTexture, DoubleSide, Group, InstancedBufferAttribute, InstancedBufferGeometry, LinearFilter, LinearMipmapLinearFilter, LinearSRGBColorSpace, Mesh,
  MeshBasicMaterial, MeshStandardMaterial, PlaneGeometry, RepeatWrapping, RGBAFormat, ShaderMaterial, SphereGeometry, SRGBColorSpace, type Object3D,
} from 'three';
import { litBy, PARS, type World } from './light';
import type { Steps } from './work';

const TILE = 512;
/** A picture that repeats, to be painted later. */
function tile(space: typeof SRGBColorSpace | typeof LinearSRGBColorSpace): DataTexture {
  const t = new DataTexture(new Uint8Array(TILE * TILE * 4), TILE, TILE, RGBAFormat);
  t.colorSpace = space;
  t.wrapS = t.wrapT = RepeatWrapping;
  t.magFilter = LinearFilter;
  t.minFilter = LinearMipmapLinearFilter;
  t.generateMipmaps = t.flipY = true;
  t.anisotropy = 8;
  return t;
}

/** Paints asphalt that fits together at its edges: its colour, and its bumps as a normal map. */
function* asphalt(colour: DataTexture, bumps: DataTexture): Steps<void> {
  const n = TILE;
  let seed = 11;
  const r = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const high = new Float32Array(n * n);
  for (const [cells, share] of [[6, 0.35], [28, 0.2], [128, 0.3], [256, 0.3]]) {
    const grid = Float32Array.from({ length: cells * cells }, r);
    const at = (a: number, b: number) => grid[(b % cells) * cells + (a % cells)];
    for (let y = 0; y < n; y++) {
      for (let x = 0; x < n; x++) {
        const gx = (x / n) * cells;
        const gy = (y / n) * cells;
        const x0 = Math.floor(gx);
        const y0 = Math.floor(gy);
        const fx = (gx - x0) ** 2 * (3 - 2 * (gx - x0));
        const fy = (gy - y0) ** 2 * (3 - 2 * (gy - y0));
        high[y * n + x] += share * ((at(x0, y0) * (1 - fx) + at(x0 + 1, y0) * fx) * (1 - fy) + (at(x0, y0 + 1) * (1 - fx) + at(x0 + 1, y0 + 1) * fx) * fy);
      }
      if (y % 32 === 0) yield;
    }
  }
  // Cracks wander over the ground.
  for (let i = 0; i < 7; i++) {
    let x = r() * n;
    let y = r() * n;
    let way = r() * 6.28;
    for (let s = 0; s < 260; s++) {
      way += (r() - 0.5) * 0.7;
      x += Math.cos(way);
      y += Math.sin(way);
      const at = (((Math.floor(y) % n) + n) % n) * n + (((Math.floor(x) % n) + n) % n);
      high[at] -= 0.5;
    }
  }
  const paint = colour.image.data as Uint8Array;
  const bend = bumps.image.data as Uint8Array;
  for (let y = 0; y < n; y++) {
    for (let x = 0; x < n; x++) {
      const i = y * n + x;
      const v = Math.min(255, Math.max(0, 34 + high[i] * 46 + (r() - 0.5) * 12));
      paint.set([v, v * 0.985, v * 0.95, 255], i * 4);
      const dx = high[y * n + ((x + 1) % n)] - high[y * n + ((x + n - 1) % n)];
      const dy = high[((y + 1) % n) * n + x] - high[((y + n - 1) % n) * n + x];
      const k = 1 / Math.hypot(dx * 1.6, dy * 1.6, 1);
      bend.set([(-dx * 1.6 * k * 0.5 + 0.5) * 255, (dy * 1.6 * k * 0.5 + 0.5) * 255, (k * 0.5 + 0.5) * 255, 255], i * 4);
    }
    if (y % 16 === 0) yield y / n;
  }
  colour.needsUpdate = bumps.needsUpdate = true;
}

function ground(world: World, colour: DataTexture, bumps: DataTexture): Mesh {
  const g = new PlaneGeometry(400, 400);
  g.rotateX(-Math.PI / 2);
  const uv = g.getAttribute('uv');
  for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * 160, uv.getY(i) * 160);
  const m = new MeshStandardMaterial({ map: colour, normalMap: bumps, roughness: 0.62, metalness: 0 });
  m.normalScale.set(0.8, 0.8);
  const mesh = new Mesh(g, litBy(world, m, { floor: true, waves: 1 }));
  mesh.receiveShadow = true;
  mesh.name = 'ground';
  return mesh;
}

/** Yellow lines, worn by tyres. */
function lines(world: World): Mesh[] {
  const c = document.createElement('canvas');
  c.width = 32;
  c.height = 512;
  const g = c.getContext('2d')!;
  let seed = 5;
  const r = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  g.fillStyle = '#b8932e';
  g.fillRect(3, 0, 26, 512);
  g.globalCompositeOperation = 'destination-out';
  for (let i = 0; i < 900; i++) {
    g.globalAlpha = r() * 0.8;
    g.beginPath();
    g.arc(r() * 32, r() * 512, r() ** 3 * 7 + 0.6, 0, 7);
    g.fill();
  }
  const t = new CanvasTexture(c);
  t.colorSpace = SRGBColorSpace;
  t.wrapT = RepeatWrapping;
  t.anisotropy = 8;
  const m = litBy(world, new MeshStandardMaterial({ map: t, transparent: true, depthWrite: false, roughness: 0.7, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2 }), { waves: 1 });
  return [-3.35, 3.35].map((x) => {
    const p = new PlaneGeometry(0.13, 90);
    p.rotateX(-Math.PI / 2);
    const uv = p.getAttribute('uv');
    for (let i = 0; i < uv.count; i++) uv.setY(i, uv.getY(i) * 26);
    const mesh = new Mesh(p, m);
    mesh.position.set(x, 0.004, -36);
    mesh.renderOrder = 1;
    return mesh;
  });
}

/** Low clouds, lit from below by a city that never sleeps. */
function sky(): Mesh {
  const m = new ShaderMaterial({
    side: BackSide, depthWrite: false,
    uniforms: { time: { value: 0 } },
    vertexShader: 'varying vec3 vWay; void main() { vWay = position; gl_Position = projectionMatrix * viewMatrix * vec4(position + cameraPosition, 1.0); }',
    fragmentShader: `
      varying vec3 vWay;
      float h(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
      float s(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * (3.0 - 2.0 * f); return mix(mix(h(i), h(i + vec2(1, 0)), f.x), mix(h(i + vec2(0, 1)), h(i + 1.0), f.x), f.y); }
      void main() {
        vec3 d = normalize(vWay);
        float up = max(d.y, 0.0);
        vec2 p = d.xz / (up + 0.16) * 1.5;
        float c = s(p) * 0.5 + s(p * 2.1 + 3.0) * 0.28 + s(p * 4.7 + 9.0) * 0.14 + s(p * 9.8) * 0.08;
        float city = exp(-up * 6.5) * (0.55 + 0.45 * smoothstep(0.75, -0.9, d.z));
        vec3 night = mix(vec3(0.010, 0.014, 0.024), vec3(0.024, 0.030, 0.045), c);
        gl_FragColor = vec4(night + vec3(0.15, 0.088, 0.066) * city * (0.35 + 1.1 * c), 1.0);
      }`,
  });
  const mesh = new Mesh(new SphereGeometry(900, 32, 20), m);
  mesh.frustumCulled = false;
  mesh.renderOrder = -10;
  return mesh;
}

const DROPS = 2600;
/** Rain falls in a box around the player. The graphics card moves it by itself. */
function rain(world: World): Mesh {
  const plane = new PlaneGeometry(1, 1);
  const g = new InstancedBufferGeometry();
  g.index = plane.index;
  g.setAttribute('position', plane.getAttribute('position'));
  g.setAttribute('uv', plane.getAttribute('uv'));
  g.setAttribute('seed', new InstancedBufferAttribute(Float32Array.from({ length: DROPS * 4 }, Math.random), 4));
  g.instanceCount = DROPS;
  const m = new ShaderMaterial({
    transparent: true, depthWrite: false, blending: AdditiveBlending, side: DoubleSide,
    uniforms: { ...world },
    vertexShader: `
      attribute vec4 seed; varying vec3 vMid; varying vec2 vUv; varying float vFar; uniform float time;
      void main() {
        vUv = uv;
        float fast = 8.5 + seed.w * 3.0;
        vec3 box = vec3(16.0, 9.0, 26.0);
        vec3 p = vec3((seed.x - 0.5) * box.x, box.y - mod(seed.y * box.y + time * fast, box.y), 1.0 - seed.z * box.z);
        p.x += (p.y) * 0.05;
        vMid = p;
        vec4 mid = viewMatrix * vec4(p, 1.0);
        vFar = -mid.z;
        vec3 way = normalize((viewMatrix * vec4(0.05, 1.0, 0.0, 0.0)).xyz);
        vec3 side = normalize(cross(way, mid.xyz));
        mid.xyz += way * position.y * fast * 0.03 + side * position.x * (0.003 + 0.0011 * vFar);
        gl_Position = projectionMatrix * mid;
      }`,
    fragmentShader: `
      ${PARS}
      varying vec3 vMid; varying vec2 vUv; varying float vFar;
      void main() {
        vec3 to; float aimed;
        vec3 light = lampLight(vMid, normalize(cameraPosition - vMid), to, aimed);
        // Drops shine most when the lamp is behind them.
        float through = pow(saturate(dot(normalize(vMid - cameraPosition), to) * 0.5 + 0.5), 5.0);
        light = light * (0.22 + 2.2 * through) + soundWave(vMid) * 0.9;
        float a = (1.0 - abs(vUv.x * 2.0 - 1.0)) * smoothstep(0.0, 0.3, vUv.y) * smoothstep(1.0, 0.6, vUv.y) * smoothstep(0.4, 1.4, vFar);
        gl_FragColor = vec4(light * a, 1.0);
      }`.replace('void main', '#define saturate(a) clamp(a, 0.0, 1.0)\n      void main'),
  });
  const mesh = new Mesh(g, m);
  mesh.frustumCulled = false;
  mesh.renderOrder = 9;
  return mesh;
}

export interface Outside {
  root: Group;
  /** Left out of the floor's reflection. */
  hidden: Object3D[];
  solid: Mesh[];
  /** Has to be done before it is seen. */
  paint: () => Steps<void>;
}
export function outside(world: World): Outside {
  const root = new Group();
  const colour = tile(SRGBColorSpace);
  const bumps = tile(LinearSRGBColorSpace);
  const floor = ground(world, colour, bumps);
  const drops = rain(world);
  root.add(floor, ...lines(world), sky(), drops);
  return { root, hidden: [drops], solid: [floor], paint: () => asphalt(colour, bumps) };
}

/** Far buildings: dark shapes with lights in their windows. */
export function skyline(model: Object3D) {
  const m = new ShaderMaterial({
    vertexShader: 'varying vec3 vAt, vN; void main() { vec4 p = modelMatrix * vec4(position, 1.0); vAt = position; vN = normal; gl_Position = projectionMatrix * viewMatrix * p; }',
    fragmentShader: `
      varying vec3 vAt, vN;
      float h(vec3 p) { p = fract(p * vec3(0.1031, 0.1130, 0.0973)); p += dot(p, p.yzx + 33.33); return fract((p.x + p.y) * p.z); }
      void main() {
        vec3 n = abs(normalize(vN));
        float wall = 1.0 - smoothstep(0.4, 0.7, n.y);
        float across = n.x > n.z ? vAt.z : vAt.x;
        vec3 cell = vec3(floor(across / 3.4), floor(vAt.y / 3.6), n.x > n.z ? 1.0 : 2.0);
        vec3 block = vec3(floor(vAt.x / 46.0), floor(vAt.y / 18.0), floor(vAt.z / 46.0));
        vec2 f = vec2(fract(across / 3.4), fract(vAt.y / 3.6));
        float on = step(0.80 - 0.34 * h(block), h(cell + block * 7.0)) * step(0.16, f.x) * step(f.x, 0.84) * step(0.25, f.y) * step(f.y, 0.8);
        vec3 lamp = mix(vec3(1.0, 0.66, 0.34), vec3(0.62, 0.8, 1.0), step(0.62, h(block + 3.0)));
        gl_FragColor = vec4(vec3(0.006, 0.008, 0.013) + lamp * on * wall * (0.35 + 1.1 * h(cell + 9.0)) * smoothstep(-160.0, -40.0, vAt.y), 1.0);
      }`,
  });
  model.traverse((o) => {
    if (!(o as Mesh).isMesh) return;
    ((o as Mesh).material as MeshBasicMaterial).dispose();
    (o as Mesh).material = m;
    o.frustumCulled = false;
  });
}

/** Dust that floats in the light of a room. */
export function dust(world: World): Mesh {
  const plane = new PlaneGeometry(1, 1);
  const g = new InstancedBufferGeometry();
  g.index = plane.index;
  g.setAttribute('position', plane.getAttribute('position'));
  g.setAttribute('uv', plane.getAttribute('uv'));
  g.setAttribute('seed', new InstancedBufferAttribute(Float32Array.from({ length: 260 * 4 }, Math.random), 4));
  g.instanceCount = 260;
  const m = new ShaderMaterial({
    transparent: true, depthWrite: false, blending: AdditiveBlending,
    uniforms: { ...world },
    vertexShader: `
      attribute vec4 seed; varying vec3 vMid; varying vec2 vUv; varying float vShow; uniform float time;
      void main() {
        vUv = uv;
        vec3 box = vec3(6.0, 2.8, 9.0);
        vec3 p = mod(seed.xyz * box + vec3(time * 0.03 + sin(time * 0.4 + seed.w * 40.0) * 0.12, time * -0.016 + sin(time * 0.3 + seed.x * 30.0) * 0.06, time * 0.045), box) - vec3(3.0, -0.05, 8.6);
        vMid = p;
        vec4 mid = viewMatrix * vec4(p, 1.0);
        vShow = smoothstep(0.25, 0.9, -mid.z) * (0.4 + 0.6 * sin(time * (0.6 + seed.w) + seed.y * 20.0));
        mid.xy += position.xy * (0.004 + 0.007 * seed.w * seed.w);
        gl_Position = projectionMatrix * mid;
      }`,
    fragmentShader: `
      ${PARS}
      varying vec3 vMid; varying vec2 vUv; varying float vShow;
      void main() {
        vec3 to; float aimed;
        vec3 light = lampLight(vMid, normalize(cameraPosition - vMid), to, aimed) * 1.6 + soundWave(vMid) * 2.0;
        float a = smoothstep(0.5, 0.1, length(vUv - 0.5)) * max(vShow, 0.0);
        gl_FragColor = vec4(light * a, 1.0);
      }`,
  });
  const mesh = new Mesh(g, m);
  mesh.frustumCulled = false;
  mesh.renderOrder = 9;
  return mesh;
}
