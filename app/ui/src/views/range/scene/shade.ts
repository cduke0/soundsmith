// Soft shade in corners and under things. It belongs to solid things only, so
// everything that can be seen through is drawn afterwards, on top of it.

import { N8AOPostPass } from 'n8ao';
import type { Object3D, PerspectiveCamera, Scene, WebGLRenderer, WebGLRenderTarget } from 'three';

/** Solid things are on the layer that everything starts on. Lamps have to be on both, or materials would be built again. */
const SOLID = 0;
const CLEAR = 1;

/** Puts what can be seen through on a layer of its own. */
export function sort(what: Object3D) {
  what.traverse((o) => {
    const { material, isLight } = o as Object3D & { material?: { transparent: boolean }; isLight?: boolean };
    if (isLight) o.layers.enableAll();
    else if (material) o.layers.set(material.transparent ? CLEAR : SOLID);
  });
}

export class Shade extends N8AOPostPass {
  constructor(private readonly world: Scene, private readonly eye: PerspectiveCamera) {
    super(world, eye, 1, 1);
    // On its own it draws the whole scene twice more to find what it can see through.
    this.autoDetectTransparency = false;
    this.configuration.transparencyAware = false;
    Object.assign(this.configuration, { aoRadius: 0.9, distanceFalloff: 0.6, intensity: 3.2, halfRes: true, gammaCorrection: false, depthAwareUpsampling: true });
    this.setQualityMode('Medium');
    this.needsSwap = false;
    eye.layers.set(SOLID);
  }

  render(gl: WebGLRenderer, input: WebGLRenderTarget) {
    // It works on a copy, so the result can go back to where the depth is.
    super.render(gl, input, input);
    const { world, eye } = this;
    const { background } = world;
    world.background = null;
    eye.layers.set(CLEAR);
    gl.setRenderTarget(input);
    gl.render(world, eye);
    eye.layers.set(SOLID);
    world.background = background;
  }
}
