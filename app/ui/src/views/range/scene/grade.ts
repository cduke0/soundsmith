// The last touch on the picture: contrast, colour and the soft edge of a lens.

import { BlendFunction, Effect } from 'postprocessing';
import { Uniform } from 'three';

const FRAGMENT = /* glsl */ `
uniform float punch, colour, scope;
/** What is black in a rifle scope, seen from its middle: the tube around the glass, thin cross hairs, thicker posts and dots for the distance. */
float ink(vec2 p) {
  float r = length(p);
  vec2 a = abs(p);
  float hair = 1.0 - smoothstep(0.0005, 0.0013, min(a.x, a.y));
  float post = (1.0 - smoothstep(0.0028, 0.0038, min(a.x, a.y))) * smoothstep(0.158, 0.16, max(a.x, a.y));
  float along = max(a.x, a.y);
  float dots = (1.0 - smoothstep(0.0026, 0.0036, length(vec2(min(a.x, a.y), (fract(along / 0.032 + 0.5) - 0.5) * 0.032)))) * step(0.016, along) * step(along, 0.15);
  return max(max(max(hair, post), dots), smoothstep(0.418, 0.424, r));
}
void mainImage(const in vec4 inputColor, const in vec2 uv, out vec4 outputColor) {
  vec3 c = max(inputColor.rgb, 0.0);
  c = pow(c, vec3(punch));
  float grey = dot(c, vec3(0.2126, 0.7152, 0.0722));
  c = max(mix(vec3(grey), c, colour), 0.0);
  // Cold shadows, warm lights.
  c *= mix(vec3(0.86, 0.97, 1.12), vec3(1.05, 1.0, 0.94), smoothstep(0.0, 0.35, grey));
  vec2 off = uv - 0.5;
  c *= 1.0 - smoothstep(0.12, 0.72, dot(off, off) * 1.7) * 0.75;
  if (scope > 0.0) {
    vec2 p = vec2(off.x * aspect, off.y);
    c *= 1.0 - scope * 0.7 * smoothstep(0.27, 0.42, length(p));
    c *= 1.0 - scope * ink(p);
  }
  outputColor = vec4(c, inputColor.a);
}
`;

export class Grade extends Effect {
  constructor() {
    super('Grade', FRAGMENT, { blendFunction: BlendFunction.NORMAL, uniforms: new Map([['punch', new Uniform(1.22)], ['colour', new Uniform(1.22)], ['scope', new Uniform(0)]]) });
  }
  /** Looks through a rifle scope: 0 not, 1 all the way. */
  set scope(v: number) {
    this.uniforms.get('scope')!.value = v;
  }
}
