// The library ships without types. Only what the Range uses is described here.
declare module 'n8ao' {
  import { Pass } from 'postprocessing';
  import type { Camera, Color, Scene, WebGLRenderer, WebGLRenderTarget } from 'three';
  export class N8AOPostPass extends Pass {
    constructor(scene: Scene, camera: Camera, width?: number, height?: number);
    configuration: {
      aoRadius: number;
      distanceFalloff: number;
      intensity: number;
      color: Color;
      halfRes: boolean;
      depthAwareUpsampling: boolean;
      gammaCorrection: boolean;
      transparencyAware: boolean;
    };
    autoDetectTransparency: boolean;
    setQualityMode(mode: 'Performance' | 'Low' | 'Medium' | 'High' | 'Ultra'): void;
    render(renderer: WebGLRenderer, input: WebGLRenderTarget, output: WebGLRenderTarget): void;
  }
}
