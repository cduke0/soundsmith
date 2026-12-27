import { Bone, type Mesh, type MeshStandardMaterial, type SkinnedMesh } from 'three';
import { expect, test } from 'vitest';
import { MOVER, readClips, readModel, readScene } from './wire';
import { atOnce } from './work';

/** A file as the backend writes it: a text that says where things are, then the block they are in. */
function file(text: unknown, block: ArrayBufferView[]) {
  let json = JSON.stringify(text);
  while ((8 + json.length) % 16) json += ' ';
  const out = new Uint8Array(8 + json.length + block.reduce((n, b) => n + b.byteLength, 0));
  out.set(new TextEncoder().encode('SPM1'));
  new DataView(out.buffer).setUint32(4, json.length, true);
  out.set(new TextEncoder().encode(json), 8);
  let at = 8 + json.length;
  for (const b of block) {
    out.set(new Uint8Array(b.buffer, b.byteOffset, b.byteLength), at);
    at += b.byteLength;
  }
  return out.buffer;
}

const corners = new Float32Array([0, 0, 0, 1, 0, 0, 0, 2, 3]);
const normals = new Float32Array([0, 0, 1, 0, 0, 1, 0, 0, 1]);
const joints = new Uint16Array(12);
const weights = new Uint8Array([255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0]);
const triangle = new Uint16Array([0, 1, 2, 0]);
const BLOCK = [corners, normals, joints, weights, triangle];
const mesh = {
  material: 0, bone: null, skinned: false, part: null, corners: 3, position: 0, normal: 36, tangent: null, uv: null, color0: null, color1: null,
  joints: null, weights: null, triangles: { at: 108, count: 3 },
};
const material = {
  shader: 'default.sps', alpha: 'opaque', diffuse: null, normal: null, specular: null, tint: null, bumpiness: null, specular_intensity: null, specular_falloff: null,
  specular_mask: null, emissive: null, reflective: null, dirt_mask: null,
};
const bone = (name: string, tag: number, parent: number | null, position: number[]) => ({ name, tag, parent, position, rotation: [0, 0, 0, 1], scale: [1, 1, 1] });

test('what the game calls up is up on the screen', () => {
  const model = atOnce(readModel(file({ name: 'box', bones: [], meshes: [mesh], textures: [], materials: [material] }, BLOCK)));
  const { geometry } = model.children[0] as Mesh;
  expect(Array.from(geometry.getAttribute('position').array)).toEqual([0, 0, -0, 1, 0, -0, 0, 3, -2]);
  expect(Array.from(geometry.getAttribute('normal').array).slice(0, 3)).toEqual([0, 1, -0]);
  expect(geometry.index!.count).toBe(3);
});
test('a mesh hangs on its bone, or moves with all of them', () => {
  const bones = [bone('Root', 0, null, [0, 0, 1]), bone('Tip', 7, 0, [0, 2, 0])];
  const skin = { ...mesh, skinned: true, joints: 72, weights: 96, part: 'head_000_r' };
  const text = { name: 'gun', bones, meshes: [{ ...mesh, bone: 1 }, skin], textures: [], materials: [material] };
  const model = atOnce(readModel(file(text, BLOCK)));
  const tip = model.getObjectByName('Tip') as Bone;
  expect([tip.position.toArray(), tip.userData.tag, tip.parent!.name, tip.children.length]).toEqual([[0, 0, -2], 7, 'Root', 1]);
  expect((model.getObjectByName('head_000_r') as SkinnedMesh).skeleton.bones.map((b) => b.name)).toEqual(['Root', 'Tip']);
  // Parts can be left out by the start of their name.
  expect(atOnce(readModel(file(text, BLOCK), 0, ['uppr_'])).getObjectByName('head_000_r')).toBeUndefined();
});
test('models of a place share what they are painted with', () => {
  const body = (name: string) => ({ name, bones: [], meshes: [mesh] });
  const place = atOnce(readScene(file({ models: [body('Wall_A'), body('wall_b')], textures: [], materials: [{ ...material, alpha: 'decal' }] }, BLOCK)));
  const [a, b] = ['wall_a', 'wall_b'].map((n) => (place.get(n)!.children[0] as Mesh).material as MeshStandardMaterial);
  expect(a).toBe(b);
  expect([a.transparent, a.depthWrite, a.polygonOffset]).toEqual([true, false, true]);
});
const CLIPIN = 0xb8f361c5;
const tag = (name: number, start: number, ...values: number[]) => ({ name, start, end: start, values: values.map((v) => [1, v]) });
test('movements find their bones by number and keep the steps', () => {
  const move = new Float32Array([0, 1, 2, 0, 3, 4]);
  const turn = new Float32Array([0, 0, 0, 1, 0, 0.6, 0, 0.8]);
  const track = { width: 3, bone: 0 };
  const clips = atOnce(readClips(file({
    clips: [{
      name: 'walk', seconds: 2, frames: 2, tags: [tag(0xb82e430b, 0.5), tag(1, 1), tag(0xb80c6ae8, 0.7, 5), tag(0xb80c6ae8, 0.9, 5, CLIPIN)],
      tracks: [{ ...track, kind: 0, bone: 7, at: 0 }, { ...track, kind: 1, width: 4, bone: 7, at: 24 }, { ...track, kind: 5, at: 0 }, { ...track, kind: 0, bone: 99, at: 0 }],
    }],
  }, [move, turn]), (clip, n) => (clip === 'walk' && n === 7 ? 'Tip' : null)));
  const { clip, tags } = clips.get('walk')!;
  expect(clip.tracks.map((t) => t.name)).toEqual(['Tip.position', 'Tip.quaternion', `${MOVER}.position`]);
  expect(Array.from(clip.tracks[0].values)).toEqual([0, 2, -1, 0, 4, -3]);
  expect(Array.from(clip.tracks[0].times)).toEqual([0, 2]);
  // Steps, and sounds that have a name.
  expect(tags).toEqual([{ name: 'Foot', at: 0.5 }, { name: 'clipin', at: 0.9 }]);
});
test('anything else is refused', () => {
  expect(() => atOnce(readModel(new TextEncoder().encode('{"message":"no"}').buffer as ArrayBuffer))).toThrow('not a model');
});
