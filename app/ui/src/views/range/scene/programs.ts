// Gets everything onto the graphics card before it is first drawn. A program
// that is only built when it is needed holds up the whole page until it is
// done. Built side by side beforehand, they hold up nothing.

import { MeshStandardMaterial, Texture, type BufferGeometry, type Camera, type Material, type Mesh, type Object3D, type PerspectiveCamera, type Scene, type WebGLProgram, type WebGLRenderer, type WebGLRenderTarget } from 'three';
import type { Job } from './work';

/** As many are handed over between two pictures. The card reads each one in before it can draw again. */
const AT_ONCE = 2;
/** So many may be built side by side. Building takes a whole core each, and the page and the sound need some too. */
const BUILDING = Math.max(2, Math.floor((navigator.hardwareConcurrency || 4) / 2));
/** A picture in the dark may keep the card busy for this long, in ms. The page needs it too. */
const DARK = 26;
/** So many bytes of textures may go over between two pictures. */
const LOAD = 3 << 20;

/** What three.js keeps of a program. */
type Program = WebGLProgram & { isReady(): boolean; getUniforms(): unknown; getAttributes(): unknown; program: globalThis.WebGLProgram };

interface Drawn {
  scene: Object3D;
  camera: Camera;
  material: Material;
  object: Object3D;
  target: WebGLRenderTarget | null;
}

/** All textures of a material, also those that only its own shader knows. */
export function texturesOf(m: Material): Texture[] {
  const own = m instanceof MeshStandardMaterial ? [m.map, m.normalMap, m.emissiveMap] : [];
  const more = Object.values(m.userData as Record<string, unknown>).flatMap((v) => (v instanceof Texture ? [v] : v && typeof v === 'object' ? Object.values(v).flat() : []));
  return [...own, ...more].filter((t): t is Texture => t instanceof Texture);
}

const bytes = (t: Texture) => {
  const { data, width = 0, height = 0 } = (t.image ?? {}) as { data?: ArrayBufferView; width?: number; height?: number };
  return t.mipmaps?.reduce((sum, m) => sum + ((m as { data?: ArrayBufferView }).data?.byteLength ?? 0), 0) || data?.byteLength || width * height * 4;
};

export class Programs {
  private readonly known = new WeakSet<Program>();
  private readonly building = new Set<Program>();
  private readonly used = new Set<string>();
  private readonly there = new WeakSet<Texture>();

  constructor(private readonly gl: WebGLRenderer, private readonly scene: Scene, private readonly camera: PerspectiveCamera, private readonly into: () => WebGLRenderTarget) {
    // Asking for errors waits for the program. `ready` asks once they are done.
    gl.debug.checkShaderErrors = false;
  }

  private get all() {
    return (this.gl.info.programs ?? []) as unknown as Program[];
  }

  /** Hands over what these objects are drawn with, seen or not. */
  async forObjects(what: Object3D[], job: Job) {
    const target = this.into();
    const done = new Set<string>();
    const meshes: Mesh[] = [];
    for (const root of what) {
      root.traverse((o) => {
        const { isMesh, material, geometry, type } = o as Mesh;
        if (!isMesh || Array.isArray(material)) return;
        const key = [material.uuid, type, Object.keys(geometry.attributes).join()].join('|');
        if (done.has(key)) return;
        done.add(key);
        meshes.push(o as Mesh);
      });
    }
    await this.hand(meshes.map((object) => ({ object, material: object.material as Material, scene: this.scene, camera: this.camera, target })), job);
  }

  /** Hands over what a picture is made of: what `draw` would draw is written down and not drawn. */
  async forPicture(draw: () => void, job: Job) {
    const { gl } = this;
    const real = gl.renderBufferDirect;
    const seen: Drawn[] = [];
    // A shadow has no scene of its own. It is part of the one with the lamps.
    gl.renderBufferDirect = ((camera: Camera, scene: Object3D | null, _: BufferGeometry, material: Material, object: Object3D) => {
      seen.push({ camera, scene: scene ?? this.scene, material, object, target: gl.getRenderTarget() });
    }) as typeof gl.renderBufferDirect;
    try {
      draw();
    } finally {
      gl.renderBufferDirect = real;
      gl.setRenderTarget(null);
    }
    await this.hand(seen, job);
  }

  private async hand(what: Drawn[], job: Job) {
    const { gl } = this;
    let fresh = 0;
    for (const { object, material, scene, camera, target } of what) {
      while (this.building.size >= BUILDING) {
        for (const p of this.building) if (p.isReady()) this.building.delete(p);
        if (this.building.size >= BUILDING) await job.picture();
      }
      const before = this.all.length;
      const mesh = object as Mesh;
      const own = mesh.material;
      const drawing = gl.getRenderTarget();
      // What is built depends on where it will be drawn to.
      gl.setRenderTarget(target);
      mesh.material = material;
      gl.compile(mesh, camera, scene as Scene);
      mesh.material = own;
      gl.setRenderTarget(drawing);
      for (const p of this.all.slice(before)) this.building.add(p);
      if (this.all.length > before && ++fresh % AT_ONCE === 0) await job.picture();
      else await job.breathe();
    }
  }

  /** Waits until all that were handed over can be drawn with. */
  async ready(job: Job, how: (part: number) => void = () => {}) {
    const gl = this.gl.getContext();
    const open = this.all.filter((p) => !this.known.has(p));
    const all = open.length;
    while (open.length) {
      for (let i = open.length - 1; i >= 0; i--) {
        const p = open[i];
        if (!p.isReady()) continue;
        open.splice(i, 1);
        // One that was given up in the meantime is of no interest.
        if (!this.all.includes(p)) continue;
        if (!gl.getProgramParameter(p.program, gl.LINK_STATUS)) throw new Error(`The graphics card does not take a program: ${gl.getProgramInfoLog(p.program)}`);
        p.getUniforms();
        p.getAttributes();
        this.known.add(p);
        await job.breathe();
      }
      how(1 - open.length / Math.max(1, all));
      if (open.length) await job.picture();
    }
    how(1);
  }

  /** Draws in the dark until everything in the picture was drawn once, a few new things at a time: only then does the card do the last of the work. */
  async warm(draw: () => void, job: Job, how: (part: number) => void = () => {}) {
    const { gl, used } = this;
    const real = gl.renderBufferDirect;
    for (let left = 1, most = 1, few = 1; left; ) {
      let fresh = 0;
      left = 0;
      gl.renderBufferDirect = (...all) => {
        const [, , , material, object] = all;
        const key = `${material.uuid}|${object.type}|${gl.getRenderTarget()?.texture.uuid}`;
        if (!used.has(key)) {
          if (fresh >= few) return void left++;
          fresh++;
          used.add(key);
        }
        real.apply(gl, all);
      };
      try {
        draw();
      } finally {
        gl.renderBufferDirect = real;
      }
      most = Math.max(most, left + fresh);
      how(1 - left / most);
      const began = performance.now();
      await this.settled(job);
      few = performance.now() - began > DARK ? 1 : Math.min(4, few + 1);
    }
    used.clear();
  }

  /** Sends the textures of these objects to the graphics card, a few at a time. */
  async textures(what: Object3D[], job: Job, how: (part: number) => void = () => {}) {
    const all = new Set<Texture>();
    for (const root of what) {
      root.traverse((o) => {
        const { material } = o as Mesh;
        for (const m of Array.isArray(material) ? material : material ? [material] : []) for (const t of texturesOf(m)) if (t.version > 0 && !this.there.has(t)) all.add(t);
      });
    }
    let sent = 0;
    let n = 0;
    for (const t of all) {
      sent += bytes(t);
      this.gl.initTexture(t);
      this.there.add(t);
      t.addEventListener('dispose', this.gone);
      how(++n / all.size);
      if (sent > LOAD) {
        sent = 0;
        await job.picture();
      } else await job.breathe();
    }
    how(1);
  }
  private readonly gone = ({ target }: { target: Texture }) => {
    target.removeEventListener('dispose', this.gone);
    this.there.delete(target);
  };

  /** Waits until the graphics card has done all it was given. */
  settled(job: Job) {
    return settled(this.gl.getContext() as WebGL2RenderingContext, job);
  }
}

/** Waits until the card has nothing to do, not even for the page. A question that it has to answer holds up the page until then. */
export async function quiet(gl: WebGL2RenderingContext, job: Job) {
  for (let i = 0, quick = 0; i < 12 && quick < 3; i++) {
    const asked = performance.now();
    await settled(gl, job);
    quick = performance.now() - asked < 34 ? quick + 1 : 0;
  }
}

/** The same for a card that nothing was drawn with yet. */
export async function settled(gl: WebGL2RenderingContext, job: Job) {
  const fence = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
  if (!fence) return;
  gl.flush();
  try {
    do await job.picture(); while (gl.getSyncParameter(fence, gl.SYNC_STATUS) !== gl.SIGNALED && !gl.isContextLost());
  } finally {
    gl.deleteSync(fence);
  }
}
