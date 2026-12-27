// What bullets can hit. All of them start where the player stands, so the
// triangles are sorted once by the direction they are seen in. A shot then
// only has to look at the few that lie that way.

import { DoubleSide, Matrix4, Vector3, type InstancedMesh, type Material, type Mesh, type Ray } from 'three';
import type { Steps } from './work';

/** Cells along each side of the view. */
const N = 96;
/** What is closer than this in front of the eye is cut off, in metres. */
const NEAR = 0.05;
/** How far the eye may move from its place, in metres: steps, breath and recoil. */
const SLACK = 0.12;

export interface Struck {
  point: Vector3;
  /** Points towards the player. */
  normal: Vector3;
  distance: number;
}

/** The whole half of the world in front, squeezed into 0 to N. Straight things stay in order. */
const cell = (slope: number) => Math.min(N - 1, Math.max(0, Math.floor((slope / (1 + Math.abs(slope)) + 1) * 0.5 * N)));

export class Walls {
  /** Triangle `list[i]` has its corners at `at[9 * list[i]]`. The ones of a cell are between its `start` and the next. */
  constructor(private readonly at: Float32Array, private readonly start: Uint32Array, private readonly list: Uint32Array) {}

  /** The first thing in the way, up to `far` metres. */
  hit(ray: Ray, far: number): Struck | null {
    const { at, start, list } = this;
    const { x: ox, y: oy, z: oz } = ray.origin;
    const { x: dx, y: dy, z: dz } = ray.direction;
    if (dz >= 0) return null;
    const c = cell(dy / -dz) * N + cell(dx / -dz);
    let best = far;
    let which = -1;
    for (let i = start[c]; i < start[c + 1]; i++) {
      const k = list[i] * 9;
      const ax = at[k], ay = at[k + 1], az = at[k + 2];
      const ux = at[k + 3] - ax, uy = at[k + 4] - ay, uz = at[k + 5] - az;
      const vx = at[k + 6] - ax, vy = at[k + 7] - ay, vz = at[k + 8] - az;
      const px = dy * vz - dz * vy, py = dz * vx - dx * vz, pz = dx * vy - dy * vx;
      const det = ux * px + uy * py + uz * pz;
      if (Math.abs(det) < 1e-12) continue;
      const tx = ox - ax, ty = oy - ay, tz = oz - az;
      const u = (tx * px + ty * py + tz * pz) / det;
      if (u < 0 || u > 1) continue;
      const qx = ty * uz - tz * uy, qy = tz * ux - tx * uz, qz = tx * uy - ty * ux;
      const v = (dx * qx + dy * qy + dz * qz) / det;
      if (v < 0 || u + v > 1) continue;
      const t = (vx * qx + vy * qy + vz * qz) / det;
      if (t > 0 && t < best) {
        best = t;
        which = k;
      }
    }
    if (which < 0) return null;
    const a = new Vector3().fromArray(at, which);
    const normal = new Vector3().fromArray(at, which + 3).sub(a).cross(new Vector3().fromArray(at, which + 6).sub(a)).normalize();
    if (normal.dot(ray.direction) > 0) normal.negate();
    return { point: ray.at(best, new Vector3()), normal, distance: best };
  }
}

/** Sorts everything that can be hit from `eye` by its direction. The meshes have to be where they belong. */
export function* walls(meshes: Mesh[], eye: Vector3): Steps<Walls> {
  let corners = new Float32Array(9 * 4096);
  let boxes = new Uint8Array(4 * 4096);
  let count = 0;
  const p = [new Vector3(), new Vector3(), new Vector3()];
  const one = new Matrix4();
  const where = new Matrix4();
  for (const mesh of meshes) {
    const { geometry: { index, attributes: { position } }, material } = mesh;
    const both = (material as Material).side === DoubleSide;
    const copies = (mesh as InstancedMesh).isInstancedMesh ? (mesh as InstancedMesh).count : 1;
    const n = index ? index.count : position.count;
    for (let copy = 0; copy < copies; copy++) {
      where.copy(mesh.matrixWorld);
      if ((mesh as InstancedMesh).isInstancedMesh) {
        (mesh as InstancedMesh).getMatrixAt(copy, one);
        where.multiply(one);
      }
      for (let i = 0; i < n; i += 3) {
        if (i % 6000 === 0) yield;
        // How far it reaches to each side, measured as slopes from the eye.
        let left = Infinity, right = -Infinity, low = Infinity, high = -Infinity, near = Infinity;
        const see = (x: number, y: number, z: number) => {
          left = Math.min(left, x / z);
          right = Math.max(right, x / z);
          low = Math.min(low, y / z);
          high = Math.max(high, y / z);
          near = Math.min(near, z);
        };
        for (let c = 0; c < 3; c++) p[c].fromBufferAttribute(position, index ? index.getX(i + c) : i + c).applyMatrix4(where);
        const [a, b, c] = p;
        // Seen from behind there is nothing, unless it has two sides.
        const facing = (eye.x - a.x) * ((b.y - a.y) * (c.z - a.z) - (b.z - a.z) * (c.y - a.y)) + (eye.y - a.y) * ((b.z - a.z) * (c.x - a.x) - (b.x - a.x) * (c.z - a.z))
          + (eye.z - a.z) * ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x));
        if (!both && facing <= 0) continue;
        for (let c = 0; c < 3; c++) {
          const from = p[c];
          const to = p[(c + 1) % 3];
          const z = eye.z - from.z;
          const next = eye.z - to.z;
          if (z > NEAR) see(from.x - eye.x, from.y - eye.y, z);
          if (z > NEAR !== next > NEAR) {
            const k = (NEAR - z) / (next - z);
            see(from.x + (to.x - from.x) * k - eye.x, from.y + (to.y - from.y) * k - eye.y, NEAR);
          }
        }
        if (near === Infinity) continue;
        if (count * 9 === corners.length) {
          const more = new Float32Array(corners.length * 2);
          more.set(corners);
          corners = more;
          const wider = new Uint8Array(boxes.length * 2);
          wider.set(boxes);
          boxes = wider;
        }
        a.toArray(corners, count * 9);
        b.toArray(corners, count * 9 + 3);
        c.toArray(corners, count * 9 + 6);
        const spare = (SLACK * (1 + Math.max(Math.abs(left), Math.abs(right), Math.abs(low), Math.abs(high)))) / near;
        boxes.set([cell(left - spare), cell(right + spare), cell(low - spare), cell(high + spare)], count * 4);
        count++;
      }
    }
  }
  yield;
  const start = new Uint32Array(N * N + 1);
  const each = function* (what: (cell: number, triangle: number) => void) {
    for (let t = 0; t < count; t++) {
      for (let y = boxes[t * 4 + 2]; y <= boxes[t * 4 + 3]; y++) for (let x = boxes[t * 4]; x <= boxes[t * 4 + 1]; x++) what(y * N + x, t);
      if (t % 2000 === 0) yield;
    }
  };
  yield* each((c) => void start[c + 1]++);
  for (let c = 0; c < N * N; c++) start[c + 1] += start[c];
  const list = new Uint32Array(start[N * N]);
  const next = start.slice();
  yield* each((c, t) => void (list[next[c]++] = t));
  return new Walls(corners.slice(0, count * 9), start, list);
}
