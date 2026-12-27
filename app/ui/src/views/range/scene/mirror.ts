// What the wet floor shows: the scene from below the floor, at half size.

import { HalfFloatType, LinearFilter, LinearMipmapLinearFilter, Matrix4, PerspectiveCamera, Plane, Vector3, Vector4, WebGLRenderTarget, type Object3D, type Scene, type WebGLRenderer } from 'three';
import type { World } from './light';

export class Mirror {
  readonly target = new WebGLRenderTarget(4, 4, { type: HalfFloatType, generateMipmaps: true, minFilter: LinearMipmapLinearFilter, magFilter: LinearFilter });
  private readonly eye = new PerspectiveCamera();
  private readonly flip = new Matrix4().makeScale(1, -1, 1);
  private readonly plane = new Plane();
  private readonly cut = new Vector4();
  private readonly q = new Vector4();
  private age = 1;
  /** Things the floor leaves out, such as the hands. */
  hidden: Object3D[] = [];
  /** The same, for what belongs to the place. */
  away: Object3D[] = [];

  constructor(private readonly world: World) {
    this.eye.layers.enableAll();
  }

  resize(width: number, height: number, share: number) {
    this.target.setSize(Math.max(2, Math.round(width * share)), Math.max(2, Math.round(height * share)));
  }

  render(gl: WebGLRenderer, scene: Scene, camera: PerspectiveCamera, dt: number) {
    // Nobody can tell in a puddle whether it is one picture behind.
    this.age += dt;
    if (dt > 0 && this.age < AGE) return;
    this.age = 0;
    const { eye, plane, cut, q } = this;
    // The mirrored camera sees the world upside down. A point of the floor is at
    // the same height on both pictures, turned over.
    eye.projectionMatrix.copy(camera.projectionMatrix);
    eye.matrixAutoUpdate = false;
    eye.matrixWorldAutoUpdate = false;
    eye.matrixWorld.copy(this.flip).multiply(camera.matrixWorld).multiply(this.flip);
    eye.matrixWorldInverse.copy(eye.matrixWorld).invert();
    // Nothing below the floor may be in the picture.
    plane.set(UP, 0.005).applyMatrix4(eye.matrixWorldInverse);
    cut.set(plane.normal.x, plane.normal.y, plane.normal.z, plane.constant);
    const p = eye.projectionMatrix.elements;
    q.set((Math.sign(cut.x) + p[8]) / p[0], (Math.sign(cut.y) + p[9]) / p[5], -1, (1 + p[10]) / p[14]);
    cut.multiplyScalar(2 / cut.dot(q));
    p[2] = cut.x;
    p[6] = cut.y;
    p[10] = cut.z + 1;
    p[14] = cut.w;
    eye.projectionMatrixInverse.copy(eye.projectionMatrix).invert();

    const hidden = [...this.hidden, ...this.away];
    const shown = hidden.map((o) => o.visible);
    hidden.forEach((o) => (o.visible = false));
    // The card refuses to draw into a picture that a material still holds.
    this.world.mirrorOn.value = 0;
    this.world.mirror.value = null;
    const before = gl.getRenderTarget();
    gl.setRenderTarget(this.target);
    gl.clear();
    gl.render(scene, eye);
    gl.setRenderTarget(before);
    this.world.mirror.value = this.target.texture;
    this.world.mirrorOn.value = 1;
    hidden.forEach((o, i) => (o.visible = shown[i]));
  }

  dispose() {
    this.target.dispose();
  }
}

const UP = new Vector3(0, 1, 0);
/** On a fast screen the reflection may be this old, in seconds. */
const AGE = 0.009;
