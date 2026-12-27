// Reads what the backend sends: models, textures and movements out of the
// player's game. The format is described in crates/gta-models/src/wire.rs.

import {
  AnimationClip, Bone, BufferAttribute, BufferGeometry, ClampToEdgeWrapping, CompressedTexture, DataTexture, DoubleSide, Group, LinearFilter, LinearMipmapLinearFilter, LinearSRGBColorSpace,
  Mesh, MeshStandardMaterial, NearestFilter, QuaternionKeyframeTrack, RED_GREEN_RGTC2_Format, RED_RGTC1_Format, RepeatWrapping, RGBAFormat, RGBA_BPTC_Format, RGBA_S3TC_DXT1_Format,
  RGBA_S3TC_DXT3_Format, RGBA_S3TC_DXT5_Format, Skeleton, SkinnedMesh, SRGBColorSpace, Texture, UnsignedByteType, VectorKeyframeTrack, type CompressedPixelFormat, type KeyframeTrack,
} from 'three';
import type { Move, Tag } from './assets';
import type { Steps } from './work';

interface WireBone { name: string; tag: number; parent: number | null; position: number[]; rotation: number[]; scale: number[] }
interface WireTexture { name: string; width: number; height: number; format: string; levels: [number, number][] }
interface WireTint { texture: number; by: 'diffuse_alpha' | 'color0_blue' | 'color1_blue'; columns: number; rows: number; row: number }
export interface WireLayers { diffuse: (number | null)[]; normal: (number | null)[]; lookup: number | null }
export interface WireMaterial {
  shader: string;
  alpha: 'opaque' | 'cutout' | 'blend' | 'decal' | 'glass';
  diffuse: number | null;
  normal: number | null;
  specular: number | null;
  tint: WireTint | null;
  layers?: WireLayers | null;
  bumpiness: number | null;
  specular_intensity: number | null;
  specular_falloff: number | null;
  specular_mask: number[] | null;
  emissive: number | null;
  reflective: number | null;
  dirt_mask: number[] | null;
}
interface WireMesh {
  material: number;
  bone: number | null;
  skinned: boolean;
  part: string | null;
  corners: number;
  position: number;
  normal: number | null;
  tangent: number | null;
  uv: number | null;
  color0: number | null;
  color1: number | null;
  joints: number | null;
  weights: number | null;
  triangles: { at: number; count: number };
}
interface WireBody { name: string; bones: WireBone[]; meshes: WireMesh[] }
interface WireLooks { textures: WireTexture[]; materials: WireMaterial[] }
interface WireTrack { bone: number; kind: number; width: number; at: number }
interface WireClip { name: string; seconds: number; frames: number; tracks: WireTrack[]; tags: { name: number; start: number; values: [name: number, bits: number][] }[] }

function open<T>(data: ArrayBuffer): { text: T; block: ArrayBuffer; from: number } {
  const head = new DataView(data);
  if (head.getUint32(0, false) !== 0x53504d31) throw new Error('This is not a model');
  const length = head.getUint32(4, true);
  return { text: JSON.parse(new TextDecoder().decode(new Uint8Array(data, 8, length))) as T, block: data, from: 8 + length };
}

const BLOCKS: Record<string, CompressedPixelFormat> = {
  bc1: RGBA_S3TC_DXT1_Format, bc2: RGBA_S3TC_DXT3_Format, bc3: RGBA_S3TC_DXT5_Format, bc4: RED_RGTC1_Format, bc5: RED_GREEN_RGTC2_Format, bc7: RGBA_BPTC_Format,
};

/** The game counts z up. The screen counts y up. */
const upright = (values: Float32Array, width: number): Float32Array => {
  const out = new Float32Array(values.length);
  for (let i = 0; i < values.length; i += width) {
    out[i] = values[i];
    out[i + 1] = values[i + 2];
    out[i + 2] = -values[i + 1];
    if (width === 4) out[i + 3] = values[i + 3];
  }
  return out;
};

class Looks {
  private readonly textures = new Map<string, Texture>();
  private readonly materials = new Map<number, MeshStandardMaterial>();

  constructor(private readonly looks: WireLooks, private readonly block: ArrayBuffer, private readonly from: number, private readonly tint: number) {}

  private texture(place: number | null, colour: boolean, plain = false): Texture | null {
    if (place === null) return null;
    const key = `${place}|${colour}|${plain}`;
    const known = this.textures.get(key);
    if (known) return known;
    const t = this.looks.textures[place];
    // Only the top left of a palette is wanted, never a blend of its pixels.
    const levels = plain ? t.levels.slice(0, 1) : t.levels;
    const mips = levels.map(([at, length], i) => ({ data: new Uint8Array(this.block, this.from + at, length), width: Math.max(1, t.width >> i), height: Math.max(1, t.height >> i) }));
    const format = BLOCKS[t.format];
    const made = format
      ? new CompressedTexture(mips, t.width, t.height, format)
      : new DataTexture(mips[0].data, t.width, t.height, RGBAFormat, UnsignedByteType);
    if (!format && mips.length > 1) (made as DataTexture).mipmaps = mips;
    made.name = t.name;
    made.colorSpace = colour ? SRGBColorSpace : LinearSRGBColorSpace;
    made.wrapS = made.wrapT = plain ? ClampToEdgeWrapping : RepeatWrapping;
    made.magFilter = plain ? NearestFilter : LinearFilter;
    made.minFilter = plain ? NearestFilter : mips.length > 1 ? LinearMipmapLinearFilter : LinearFilter;
    made.anisotropy = plain ? 1 : 8;
    made.needsUpdate = true;
    // The graphics card has it then, and the page need not keep it as well.
    made.onUpdate = () => {
      made.mipmaps = [];
      if (!format) (made as DataTexture).image.data = null;
      made.onUpdate = null;
    };
    this.textures.set(key, made);
    return made;
  }

  material(place: number): MeshStandardMaterial {
    const known = this.materials.get(place);
    if (known) return known;
    const w = this.looks.materials[place];
    const m = new MeshStandardMaterial({ name: w.shader });
    m.map = this.texture(w.diffuse, true);
    m.normalMap = this.texture(w.normal, false);
    // The game's normals count v downwards, as its textures do.
    const bump = Math.min(2, w.bumpiness ?? 1);
    m.normalScale.set(bump, -bump);
    const shine = Math.min(1, w.specular_intensity ?? 0.1);
    const sharp = Math.max(1, w.specular_falloff ?? 32);
    // The game's exponent, as the roughness that looks the same.
    m.roughness = Math.min(1, Math.max(0.12, Math.sqrt(Math.sqrt(2 / (sharp + 2)))));
    m.metalness = 0;
    m.userData.shine = shine;
    m.userData.sharp = sharp;
    m.userData.person = w.shader.startsWith('ped');
    m.userData.specular = this.texture(w.specular, false);
    m.userData.mask = w.specular_mask ?? [1, 0, 0];
    m.userData.dirt = w.alpha === 'decal' && w.shader.includes('dirt') ? (w.dirt_mask ?? [1, 0, 0, 0]) : null;
    if (w.tint) {
      m.userData.tint = { texture: this.texture(w.tint.texture, true, true), by: w.tint.by, columns: w.tint.columns, rows: w.tint.rows, row: Math.min(w.tint.rows - 1, this.tint || w.tint.row) };
    }
    if (w.layers) m.userData.layers = { diffuse: w.layers.diffuse.map((t) => this.texture(t, true)), normal: w.layers.normal.map((t) => this.texture(t, false)) };
    if (w.emissive !== null && w.emissive > 0) {
      m.emissive.setRGB(1, 1, 1);
      m.emissiveMap = m.map;
      m.userData.glow = w.emissive;
    }
    if (w.alpha === 'cutout') {
      m.alphaTest = 0.4;
      m.side = DoubleSide;
    } else if (w.alpha !== 'opaque') {
      m.transparent = true;
      m.depthWrite = false;
      if (w.alpha === 'decal') {
        m.polygonOffset = true;
        m.polygonOffsetFactor = m.polygonOffsetUnits = -2;
      }
      if (w.shader.includes('normal_only')) m.userData.bumpOnly = true;
    }
    this.materials.set(place, m);
    return m;
  }
}

/** `fixed` is for things that never move: their bones only say where each part is. */
function* body(b: WireBody, looks: Looks, block: ArrayBuffer, from: number, parts?: string[], fixed = false): Steps<Group> {
  const root = new Group();
  root.name = b.name;
  const floats = (at: number, n: number) => new Float32Array(block, from + at, n);
  // Copies, so that the answer of the backend with all its textures can go.
  const bytes = (at: number, n: number) => new Uint8Array(block, from + at, n).slice();
  const words = (at: number, n: number) => new Uint16Array(block, from + at, n).slice();
  const bones = b.bones.map((w) => {
    const bone = new Bone();
    bone.name = w.name;
    bone.userData.tag = w.tag;
    const [x, y, z] = w.position;
    bone.position.set(x, z, -y);
    const [qx, qy, qz, qw] = w.rotation;
    bone.quaternion.set(qx, qz, -qy, qw);
    const [sx, sy, sz] = w.scale;
    bone.scale.set(sx, sz, sy);
    return bone;
  });
  bones.forEach((bone, i) => {
    const { parent } = b.bones[i];
    (parent === null ? root : bones[parent]).add(bone);
  });
  root.updateMatrixWorld(true);
  const skeleton = bones.length && !fixed ? new Skeleton(bones) : null;
  for (const w of b.meshes) {
    if (parts && w.part && !parts.some((p) => w.part!.startsWith(p))) continue;
    const g = new BufferGeometry();
    const n = w.corners;
    g.setAttribute('position', new BufferAttribute(upright(floats(w.position, n * 3), 3), 3));
    if (w.normal !== null) g.setAttribute('normal', new BufferAttribute(upright(floats(w.normal, n * 3), 3), 3));
    if (w.tangent !== null && w.normal !== null) g.setAttribute('tangent', new BufferAttribute(upright(floats(w.tangent, n * 4), 4), 4));
    if (w.uv !== null) g.setAttribute('uv', new BufferAttribute(floats(w.uv, n * 2).slice(), 2));
    if (w.color0 !== null) g.setAttribute('baked0', new BufferAttribute(bytes(w.color0, n * 4), 4, true));
    if (w.color1 !== null) g.setAttribute('baked1', new BufferAttribute(bytes(w.color1, n * 4), 4, true));
    g.setIndex(new BufferAttribute(words(w.triangles.at, w.triangles.count), 1));
    if (w.normal === null) g.computeVertexNormals();
    const material = looks.material(w.material);
    let mesh: Mesh;
    if (w.skinned && skeleton && w.joints !== null && w.weights !== null) {
      g.setAttribute('skinIndex', new BufferAttribute(words(w.joints, n * 4), 4));
      g.setAttribute('skinWeight', new BufferAttribute(bytes(w.weights, n * 4), 4, true));
      mesh = new SkinnedMesh(g, material);
      root.add(mesh);
      (mesh as SkinnedMesh).bind(skeleton, mesh.matrixWorld);
    } else {
      mesh = new Mesh(g, material);
      (w.bone === null || w.skinned ? root : bones[w.bone]).add(mesh);
    }
    mesh.name = w.part ?? b.name;
    if (material.transparent) mesh.renderOrder = material.polygonOffset ? 1 : 5;
    yield;
  }
  return root;
}

export function* readModel(data: ArrayBuffer, tint = 0, parts?: string[]): Steps<Group> {
  const { text, block, from } = open<WireBody & WireLooks>(data);
  yield;
  return yield* body(text, new Looks(text, block, from, tint), block, from, parts);
}

/** Many models that share what they are painted with. */
export function* readScene(data: ArrayBuffer): Steps<Map<string, Group>> {
  const { text, block, from } = open<WireLooks & { models: WireBody[] }>(data);
  const looks = new Looks(text, block, from, 0);
  const out = new Map<string, Group>();
  for (const m of text.models) {
    out.set(m.name.toLowerCase(), yield* body(m, looks, block, from, undefined, true));
    yield out.size / text.models.length;
  }
  return out;
}

const hash = (name: string) => {
  let h = 0;
  for (const c of name.toLowerCase()) {
    h = (h + c.charCodeAt(0)) >>> 0;
    h = (h + (h << 10)) >>> 0;
    h = (h ^ (h >>> 6)) >>> 0;
  }
  h = (h + (h << 3)) >>> 0;
  h = (h ^ (h >>> 11)) >>> 0;
  return (h + (h << 15)) >>> 0;
};
const named = (...names: string[]) => new Map(names.map((n) => [hash(n), n]));
/** What is wanted of all that the game notes down in its movements: steps, sounds and what happens to the magazine. */
const TAGS = named('Foot', 'Audio', 'MoveEvent');
const VALUES = named('clipout', 'clipin', 'chamber1', 'chamber2', 'chamber3', 'ReleaseAmmoClip', 'CreateAmmoClipInLeftHand', 'CreateAmmoClip');
const tagOf = (t: WireClip['tags'][number]): Tag[] => {
  const kind = TAGS.get(t.name);
  if (!kind) return [];
  const name = kind === 'Foot' ? kind : t.values.map(([, bits]) => VALUES.get(bits)).find(Boolean);
  return name ? [{ name, at: t.start }] : [];
};

/** The movements in a dictionary. `names` turns the game's numbers into the bone names of what a clip moves. */
export function* readClips(data: ArrayBuffer, names: (clip: string, tag: number) => string | null): Steps<Map<string, Move>> {
  const { text, block, from } = open<{ clips: WireClip[] }>(data);
  yield;
  const out = new Map<string, Move>();
  for (const c of text.clips) {
    const times = Float32Array.from({ length: c.frames }, (_, i) => (c.frames > 1 ? (i / (c.frames - 1)) * c.seconds : 0));
    const tracks = c.tracks.flatMap((t): KeyframeTrack[] => {
      const bone = t.kind === 5 || t.kind === 6 ? MOVER : names(c.name, t.bone);
      if (!bone || t.width < 3) return [];
      const v = new Float32Array(block, from + t.at, c.frames * t.width);
      if (t.kind === 0 || t.kind === 5) return [new VectorKeyframeTrack(`${bone}.position`, times as never, upright(v, 3) as never)];
      if (t.kind === 1 || t.kind === 6) return [new QuaternionKeyframeTrack(`${bone}.quaternion`, times as never, upright(v, 4) as never)];
      return [];
    });
    out.set(c.name, { clip: new AnimationClip(c.name, c.seconds, tracks), tags: c.tags.flatMap(tagOf) });
    yield;
  }
  return out;
}
/** The thing that carries somebody through the world, above all bones. */
export const MOVER = 'mover';
