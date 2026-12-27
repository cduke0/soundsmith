import { BoxGeometry, InstancedMesh, Matrix4, Mesh, MeshBasicMaterial, PlaneGeometry, Ray, Raycaster, Vector3 } from 'three';
import { expect, test } from 'vitest';
import { walls } from './walls';
import { atOnce } from './work';

let seed = 7;
const r = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
const EYE = new Vector3(0, 1.6, 0);

test('hits the same as a search through everything, also when the eye moves a little', () => {
  const plain = new MeshBasicMaterial();
  const meshes: Mesh[] = [];
  const floor = new Mesh(new PlaneGeometry(200, 200), plain);
  floor.rotation.x = -Math.PI / 2;
  meshes.push(floor);
  for (let i = 0; i < 40; i++) {
    const box = new Mesh(new BoxGeometry(r() * 3 + 0.1, r() * 3 + 0.1, r() * 3 + 0.1), plain);
    box.position.set((r() - 0.5) * 16, r() * 4, 3 - r() * 40);
    box.rotation.set(r() * 3, r() * 3, r() * 3);
    // Nobody stands inside of a box.
    if (box.position.distanceTo(EYE) > 3.2) meshes.push(box);
  }
  const many = new InstancedMesh(new BoxGeometry(1, 1, 1), plain, 5);
  for (let i = 0; i < 5; i++) many.setMatrixAt(i, new Matrix4().makeTranslation(i * 2 - 4, 0.5, -12));
  many.position.y = 0.2;
  meshes.push(many);
  meshes.forEach((m) => m.updateMatrixWorld());
  const fast = atOnce(walls(meshes, EYE));
  const slow = new Raycaster();
  let hits = 0;
  for (let i = 0; i < 3000; i++) {
    const from = new Vector3((r() - 0.5) * 0.04, 1.6 + (r() - 0.5) * 0.15, (r() - 0.5) * 0.04);
    const ray = new Ray(from, new Vector3((r() - 0.5) * 3, (r() - 0.5) * 2, -1).normalize());
    slow.ray.copy(ray);
    slow.far = 150;
    const real = slow.intersectObjects(meshes, false)[0];
    const mine = fast.hit(ray, 150);
    if (!real) {
      expect(mine).toBeNull();
      continue;
    }
    hits++;
    expect(mine!.distance).toBeCloseTo(real.distance, 3);
    expect(mine!.normal.dot(ray.direction)).toBeLessThan(0);
  }
  expect(hits).toBeGreaterThan(1500);
});

test('nothing beyond the reach is hit', () => {
  const wall = new Mesh(new PlaneGeometry(10, 10), new MeshBasicMaterial());
  wall.position.set(0, 1.6, -20);
  wall.updateMatrixWorld();
  const w = atOnce(walls([wall], EYE));
  const ray = new Ray(EYE, new Vector3(0, 0, -1));
  expect(w.hit(ray, 19)).toBeNull();
  expect(w.hit(ray, 21)!.point.z).toBeCloseTo(-20);
  expect(w.hit(new Ray(EYE, new Vector3(0, 0, 1)), 21)).toBeNull();
});
