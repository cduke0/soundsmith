// The scene behind the Range: draws the place, the gun and the target.

import {
  Color, Group, HalfFloatType, MathUtils, Matrix4, NoToneMapping, PCFShadowMap, PerspectiveCamera, PMREMGenerator, Scene, SRGBColorSpace, Vector3,
  WebGLCubeRenderTarget, CubeCamera, InstancedMesh, WebGLRenderer, SpotLight, Mesh, ShaderMaterial, CylinderGeometry, AdditiveBlending, DoubleSide, type Data3DTexture, type MeshStandardMaterial, type Object3D, type SkinnedMesh,
} from 'three';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';
import { BloomEffect, EffectComposer, EffectPass, NoiseEffect, BlendFunction, RenderPass, SMAAEffect, SMAAPreset, ToneMappingEffect, ToneMappingMode } from 'postprocessing';
import { Air } from './air';
import type { Assets } from './assets';
import { Grade } from './grade';
import { lightField, litBy, makeWorld, type Lamp } from './light';
import { Mirror } from './mirror';
import { dust, outside, skyline, type Outside } from './outside';
import { Programs, quiet, texturesOf } from './programs';
import type { Placed, Setting } from './settings';
import { Shade, sort } from './shade';
import { GpuTime } from './gputime';
import { walls, type Walls } from './walls';
import type { Job } from './work';

/** How bright the glass of a lamp is: far above white, so that it blooms. */
const GLOW = 14;

/** A place that is loaded. It stays, so going back to it is instant. */
interface Built {
  setting: Setting;
  root: Group;
  around: Outside | null;
  lamps: Lamp[];
  field: Data3DTexture;
  /** What it looks like all around, for shiny things. Null until somebody has been there. */
  view: WebGLCubeRenderTarget | null;
  walls: Walls;
}

export class Stage {
  readonly gl: WebGLRenderer;
  readonly scene = new Scene();
  readonly camera = new PerspectiveCamera(62, 1, 0.03, 2400);
  readonly world = makeWorld();
  readonly air = new Air();
  readonly mirror = new Mirror(this.world);
  readonly programs: Programs;
  readonly time: GpuTime;
  private readonly composer: EffectComposer;
  private readonly places = new Map<Setting, Built>();
  private here: Built | null = null;
  /** The same one for all places, or every material would have to be looked at again. */
  private readonly maker: PMREMGenerator;
  private env: WebGLCubeRenderTarget | null = null;
  /** The lamps with shadows. Always as many, so that no material has to be built again. */
  private readonly spots = [0, 1, 2].map((i) => {
    const l = new SpotLight(0xffffff, 0);
    l.castShadow = i === 0;
    l.penumbra = 0.7;
    l.decay = 1.8;
    if (i === 0) {
      l.shadow.mapSize.set(1024, 1024);
      l.shadow.bias = -0.0004;
      l.shadow.normalBias = 0.02;
      l.shadow.camera.near = 0.4;
      l.shadow.camera.far = 12;
    }
    return l;
  });
  readonly grade = new Grade();
  private readonly beam = beam();
  private readonly dust = dust(this.world);
  private width = 1;
  private height = 1;
  spareLamp = 0;
  /** What can be hit. */
  walls: Walls | null = null;

  constructor(context: WebGL2RenderingContext, private readonly assets: Assets) {
    this.gl = new WebGLRenderer({ canvas: context.canvas, context });
    this.gl.outputColorSpace = SRGBColorSpace;
    this.gl.toneMapping = NoToneMapping;
    this.gl.shadowMap.enabled = true;
    this.gl.shadowMap.type = PCFShadowMap;
    // Once for every picture, and not every time that a part of it is drawn.
    this.gl.shadowMap.autoUpdate = false;
    this.gl.info.autoReset = false;
    this.scene.matrixWorldAutoUpdate = false;
    this.scene.background = new Color(0, 0, 0);
    this.scene.add(this.camera, this.beam, this.dust, ...this.spots.flatMap((l) => [l, l.target]));

    this.composer = new EffectComposer(this.gl, { frameBufferType: HalfFloatType });
    this.composer.addPass(new RenderPass(this.scene, this.camera));
    this.composer.addPass(new Shade(this.scene, this.camera));
    this.composer.addPass(new EffectPass(this.camera, this.air));
    const bloom = new BloomEffect({ mipmapBlur: true, luminanceThreshold: 0.9, luminanceSmoothing: 0.6, intensity: 1.1, radius: 0.78 });
    const grain = new NoiseEffect({ blendFunction: BlendFunction.OVERLAY, premultiply: false });
    grain.blendMode.opacity.value = 0.09;
    this.composer.addPass(new EffectPass(this.camera, bloom, new ToneMappingEffect({ mode: ToneMappingMode.AGX }), this.grade, grain));
    this.composer.addPass(new EffectPass(this.camera, new SMAAEffect({ preset: SMAAPreset.MEDIUM })));
    this.programs = new Programs(this.gl, this.scene, this.camera, () => this.composer.inputBuffer);
    this.time = new GpuTime(this.gl.getContext() as WebGL2RenderingContext);
    this.maker = new PMREMGenerator(this.gl);
    sort(this.scene);
  }

  resize(width: number, height: number, ratio: number) {
    this.width = Math.max(1, Math.round(width * ratio));
    this.height = Math.max(1, Math.round(height * ratio));
    this.gl.setPixelRatio(1);
    this.composer.setSize(this.width, this.height, false);
    this.mirror.resize(this.width, this.height, 0.5);
    this.world.screen.value.set(this.width, this.height, 1 / this.width, 1 / this.height);
    this.camera.aspect = this.width / this.height;
    this.camera.updateProjectionMatrix();
  }

  /** From the game's coordinates to the player's: they stand at 0 and look along -z. */
  static toStage(setting: Setting): Matrix4 {
    const turn = new Matrix4().makeRotationY(-MathUtils.degToRad(setting.face));
    const [x, y, z] = setting.stand;
    return turn.multiply(new Matrix4().makeTranslation(-x, -z, y));
  }

  isBuilt(setting: Setting) {
    return this.places.has(setting);
  }
  /** Whether it can be shown at once. */
  isDone(setting: Setting) {
    return !!this.places.get(setting)?.view;
  }

  /** Builds a place where nobody sees it. It can be seen after `enter`. */
  async build(setting: Setting, job: Job) {
    if (this.places.has(setting)) return;
    const { told } = job;
    const { open } = setting;
    const all: Placed[] = open?.skyline ? [...setting.models, open.skyline] : setting.models;
    const models = await this.assets.models([...new Set(all.map((m) => m[0]))], job, (part) => told('read', 0.4 + part * 0.6));
    told('read', 1);
    if (!models.size) throw new Error('The game does not have this place');
    const to = Stage.toStage(setting);
    const root = new Group();
    root.visible = false;
    const place = new Group();
    place.matrixAutoUpdate = false;
    place.matrix.copy(to);
    root.add(place);
    const around = open ? outside(this.world) : null;
    let field: Data3DTexture | null = null;
    try {
      const where = new Map<string, Matrix4[]>();
      for (const [name, x, y, z, heading = 0] of all) {
        const m = new Matrix4().makeRotationY(MathUtils.degToRad(heading)).setPosition(x, z, -y);
        where.set(name, [...(where.get(name) ?? []), m]);
      }
      for (const [name, spots] of where) {
        const model = models.get(name);
        if (!model) continue;
        await job.breathe();
        if (name === open?.skyline?.[0]) skyline(model);
        put(place, model, spots);
      }
      this.lit(place, { floor: true, waves: 1 });
      if (around) root.add(around.root);
      sort(root);
      this.scene.add(root);
      root.updateMatrixWorld(true);
      // Nothing in it moves any more.
      root.updateMatrixWorld = () => {};
      told('build', 0.2);

      const solid = around ? [...around.solid] : [];
      place.traverse((o) => {
        const mesh = o as Mesh;
        if (mesh.isMesh && !(mesh.material as MeshStandardMaterial).transparent && mesh.frustumCulled) solid.push(mesh);
      });
      const lamps = setting.lamps.map((l) => ({ ...l, from: new Vector3(l.from.x, l.from.z, -l.from.y).applyMatrix4(to), to: new Vector3(l.to.x, l.to.z, -l.to.y).applyMatrix4(to) }));
      const { lit } = setting;
      // The graphics card builds the programs meanwhile.
      const [, , , hard] = await job.all([
        this.programs.forObjects([root], job),
        job.run(lightField(lamps, lit.from, lit.size, lit.step, lit.bounce, open && [open.above, open.below]), (part) => told('light', part)).then((f) => {
          field = f;
          told('light', 1);
        }),
        (around ? job.run(around.paint(), (part) => told('build', 0.2 + part * 0.8)) : Promise.resolve()).then(() => told('build', 1)),
        job.run(walls(solid, EYES)),
      ]);
      this.places.set(setting, { setting, root, around, lamps, field: field!, view: null, walls: hard });
    } catch (e) {
      root.removeFromParent();
      free(root);
      (field as Data3DTexture | null)?.dispose();
      throw e;
    }
  }

  /** Hands over all that a picture is made of, once there is something to see. */
  async prepare(job: Job, frame: () => void) {
    const { programs } = this;
    if (!this.env) {
      // Nothing is drawn into it here, so it is black. That is all it has to be for now.
      const blank = new WebGLCubeRenderTarget(VIEW, { type: HalfFloatType });
      await programs.forPicture(() => {
        this.env = this.maker.fromCubemap(blank.texture);
        this.scene.environment = this.env.texture;
      }, job).finally(() => blank.dispose());
    }
    await programs.forPicture(frame, job);
  }
  /** Surfaces are built for a world with reflections, so there have to be some from the start. */
  async start(job: Job) {
    if (this.env) return;
    // The page shows the canvas for the first time, which keeps the card busy.
    await quiet(this.gl.getContext() as WebGL2RenderingContext, job);
    // The gun and the place get here side by side.
    if (!this.env) await this.prepare(job, () => {});
  }

  /** Shows a place that was built. */
  enter(setting: Setting) {
    const next = this.places.get(setting)!;
    if (this.here) this.here.root.visible = false;
    this.here = next;
    const { root, around, lamps, field } = next;
    const { open } = setting;
    root.visible = true;
    this.walls = next.walls;
    this.dust.visible = !open;
    this.mirror.away = around?.hidden ?? [];
    this.world.rain.value = open ? 1 : 0;
    this.world.wet.value = setting.wet;
    this.world.field.value = field;
    this.world.fieldAt.value.copy(setting.lit.from);
    this.world.fieldSize.value.copy(setting.lit.size);
    lamps.forEach((l, i) => {
      const at = l.from.clone().lerp(l.to, 0.5);
      this.air.at[i].set(at.x, at.y, at.z, 0.09);
      this.air.colour[i].set(l.colour.r, l.colour.g, l.colour.b).multiplyScalar(l.power / 9);
    });
    this.spots.forEach((l, i) => {
      const s = setting.spots[i];
      l.intensity = s?.power ?? 0;
      if (!s) return;
      l.position.copy(s.at);
      l.target.position.copy(s.to);
      l.color.copy(s.colour);
      l.angle = s.angle;
      if (!s.beam) return;
      this.beam.position.copy(s.at);
      this.beam.lookAt(s.to);
      const long = s.at.distanceTo(s.to) * 1.1;
      this.beam.scale.set(Math.tan(s.angle) * long, Math.tan(s.angle) * long, long);
      (this.beam.material as ShaderMaterial).uniforms.colour.value.copy(s.colour).multiplyScalar(s.beam);
    });
    this.beam.visible = setting.spots.some((s) => s.beam > 0);
    // One more than the lamps: the flash of the gun.
    this.spareLamp = lamps.length;
    this.air.count = lamps.length + 1;
    this.air.haze = new Vector3(setting.haze.r, setting.haze.g, setting.haze.b);
    this.air.thick = setting.thick;
    if (next.view) this.maker.fromCubemap(next.view.texture, this.env);
  }

  /** What shiny things reflect: the place itself, seen from where the player stands. One side at a time, which also brings the place onto the graphics card. */
  async look(job: Job, without: Object3D[], how: (part: number) => void) {
    const { here, gl, scene } = this;
    if (!here || here.view) return;
    const view = new WebGLCubeRenderTarget(VIEW, { type: HalfFloatType });
    try {
      const eye = new CubeCamera(0.1, 200, view);
      eye.position.copy(EYES);
      eye.coordinateSystem = gl.coordinateSystem;
      eye.updateCoordinateSystem();
      eye.updateMatrixWorld();
      for (const [i, side] of (eye.children as PerspectiveCamera[]).entries()) {
        side.layers.enableAll();
        const seen = without.map((o) => o.visible);
        without.forEach((o) => (o.visible = false));
        this.world.mirrorOn.value = 0;
        scene.updateMatrixWorld();
        // The small versions are made of all six sides.
        view.texture.mipmapsAutoUpdate = i === 5;
        gl.setRenderTarget(view, i);
        gl.render(scene, side);
        gl.setRenderTarget(null);
        without.forEach((o, n) => (o.visible = seen[n]));
        how((i + 1) / 6);
        await this.programs.settled(job);
      }
      this.maker.fromCubemap(view.texture, this.env);
      here.view = view;
    } catch (e) {
      view.dispose();
      throw e;
    }
  }

  /** Makes everything in it use the lamps of this place. */
  lit(what: Object3D, how: { floor?: boolean; waves?: number; baked?: boolean }) {
    what.traverse((o) => {
      const { material } = o as Mesh;
      if (!material) return;
      for (const m of (Array.isArray(material) ? material : [material]) as MeshStandardMaterial[]) {
        if (!m.isMeshStandardMaterial) continue;
        if (/emissive/.test(m.name)) {
          m.emissive.setRGB(1, 1, 1);
          m.emissiveMap = m.map;
          m.emissiveIntensity = GLOW;
        }
        litBy(this.world, m, how);
      }
    });
  }

  dispose() {
    free(this.scene);
    for (const { field, view } of this.places.values()) {
      field.dispose();
      view?.dispose();
    }
    this.env?.dispose();
    this.maker.dispose();
    this.spots.forEach((l) => l.dispose());
    this.mirror.dispose();
    this.composer.dispose();
    this.gl.dispose();
    this.gl.forceContextLoss();
  }

  /** Only what the floor reflects. */
  reflect() {
    this.scene.updateMatrixWorld();
    if (this.world.wet.value > 0) this.mirror.render(this.gl, this.scene, this.camera, 0);
  }
  render(dt: number, now: number) {
    this.gl.info.reset();
    this.world.time.value = now;
    this.scene.updateMatrixWorld();
    this.air.follow(this.camera, now);
    this.time.start();
    if (this.world.wet.value > 0) this.mirror.render(this.gl, this.scene, this.camera, dt);
    this.gl.shadowMap.needsUpdate = true;
    this.composer.render(dt);
    this.time.end();
  }
}

/** Where the player looks from. */
export const EYES = new Vector3(0, 1.62, 0);
/** How sharp reflections in shiny things are. */
const VIEW = 256;

/** Light that can be seen in the dusty air under a lamp. One unit long, open towards +z. */
function beam(): Mesh {
  const g = new CylinderGeometry(1, 0.03, 1, 40, 1, true);
  g.rotateX(Math.PI / 2);
  g.translate(0, 0, 0.5);
  const m = new Mesh(g, new ShaderMaterial({
    transparent: true, depthWrite: false, blending: AdditiveBlending, side: DoubleSide,
    uniforms: { colour: { value: new Color() }, time: { value: 0 } },
    vertexShader: 'varying vec3 vN, vV; varying float vL; void main() { vec4 p = modelViewMatrix * vec4(position, 1.0); vL = position.z; vN = normalize(normalMatrix * vec3(normalize(position.xy), 0.0)); vV = normalize(-p.xyz); gl_Position = projectionMatrix * p; }',
    fragmentShader: 'uniform vec3 colour; varying vec3 vN, vV; varying float vL; void main() { float edge = pow(abs(dot(normalize(vN), normalize(vV))), 2.4); float a = edge * pow(1.0 - vL, 1.3) * smoothstep(0.0, 0.05, vL); gl_FragColor = vec4(colour * a, 1.0); }',
  }));
  m.renderOrder = 10;
  return m;
}

/** Gives back what the graphics card holds for these. */
export function free(what: Object3D) {
  what.traverse((o) => {
    const { geometry, material } = o as Mesh;
    geometry?.dispose();
    if ((o as InstancedMesh).isInstancedMesh) (o as InstancedMesh).dispose();
    // Where its bones are is a small picture of its own.
    (o as SkinnedMesh).skeleton?.dispose();
    for (const m of (Array.isArray(material) ? material : material ? [material] : []) as MeshStandardMaterial[]) {
      for (const t of texturesOf(m)) t.dispose();
      m.dispose();
    }
  });
}

/** Puts a model wherever it stands. What has the same surface becomes one mesh, and all copies are drawn in one go. */
function put(to: Group, model: Object3D, spots: Matrix4[]) {
  const alike = new Map<string, Mesh[]>();
  model.updateMatrixWorld(true);
  model.traverse((o) => {
    const { isMesh, geometry, material, renderOrder } = o as Mesh;
    if (!isMesh) return;
    geometry.applyMatrix4(o.matrixWorld);
    const key = [(material as MeshStandardMaterial).uuid, renderOrder, ...Object.keys(geometry.attributes)].join();
    alike.set(key, [...(alike.get(key) ?? []), o as Mesh]);
  });
  for (const [first, ...more] of alike.values()) {
    const shape = more.length ? mergeGeometries([first, ...more].map((m) => m.geometry)) : first.geometry;
    const all = spots.length > 1 ? new InstancedMesh(shape, first.material, spots.length) : new Mesh(shape, first.material);
    if (all instanceof InstancedMesh) spots.forEach((m, i) => all.setMatrixAt(i, m));
    else all.matrix.copy(spots[0]);
    all.name = first.name;
    all.renderOrder = first.renderOrder;
    all.frustumCulled = first.frustumCulled;
    all.matrixAutoUpdate = false;
    // Asked for by the first picture, which has enough to do.
    if (all instanceof InstancedMesh) all.computeBoundingSphere();
    else shape.computeBoundingSphere();
    to.add(all);
  }
}
