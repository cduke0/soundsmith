// Dusty air. Every lamp glows in it, and so does the flash of a shot. The light
// that the air sends to the eye has an exact formula for a lamp that is a
// point, so this needs no steps along the ray and has no noise.

import { BlendFunction, Effect, EffectAttribute } from 'postprocessing';
import { Matrix4, Uniform, Vector3, Vector4, type PerspectiveCamera } from 'three';

export const MOST_LAMPS = 18;

const FRAGMENT = /* glsl */ `
uniform vec4 lampAt[${MOST_LAMPS}];
uniform vec3 lampColour[${MOST_LAMPS}];
uniform int lampCount;
uniform vec3 haze, eye;
uniform vec2 thick;
uniform mat4 toWorld, toView;
uniform float now;

float airHash(vec3 p) { p = fract(p * 0.3183099 + 0.1); p *= 17.0; return fract(p.x * p.y * p.z * (p.x + p.y + p.z)); }
float airNoise(vec3 x) {
  vec3 i = floor(x), f = fract(x); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(mix(airHash(i), airHash(i + vec3(1,0,0)), f.x), mix(airHash(i + vec3(0,1,0)), airHash(i + vec3(1,1,0)), f.x), f.y),
    mix(mix(airHash(i + vec3(0,0,1)), airHash(i + vec3(1,0,1)), f.x), mix(airHash(i + vec3(0,1,1)), airHash(i + vec3(1,1,1)), f.x), f.y), f.z);
}

void mainImage(const in vec4 inputColor, const in vec2 uv, const in float depth, out vec4 outputColor) {
  vec4 view = toView * vec4(uv * 2.0 - 1.0, depth * 2.0 - 1.0, 1.0);
  view.xyz /= view.w;
  float far = min(length(view.xyz), 160.0);
  vec3 ray = normalize((toWorld * vec4(view.xyz, 0.0)).xyz);
  vec3 glow = vec3(0.0);
  for (int i = 0; i < ${MOST_LAMPS}; i++) {
    if (i >= lampCount) break;
    vec3 to = lampAt[i].xyz - eye;
    float along = dot(to, ray);
    float off = sqrt(max(dot(to, to) - along * along, 0.0)) + lampAt[i].w;
    glow += lampColour[i] * (atan((far - along) / off) + atan(along / off)) / off;
  }
  vec3 mid = eye + ray * min(far, 14.0) * 0.6;
  float drift = 0.72 + 0.56 * airNoise(mid * vec3(0.5, 0.9, 0.5) + vec3(now * 0.12, -now * 0.03, now * 0.2));
  float through = exp(-far * thick.x);
  outputColor = vec4(inputColor.rgb * through + haze * (1.0 - through) + glow * thick.y * drift, inputColor.a);
}
`;

export class Air extends Effect {
  readonly at = Array.from({ length: MOST_LAMPS }, () => new Vector4(0, -999, 0, 1));
  readonly colour = Array.from({ length: MOST_LAMPS }, () => new Vector3());

  constructor() {
    super('Air', FRAGMENT, {
      blendFunction: BlendFunction.NORMAL,
      attributes: EffectAttribute.DEPTH,
      uniforms: new Map<string, Uniform>([
        ['lampAt', new Uniform(null)], ['lampColour', new Uniform(null)], ['lampCount', new Uniform(0)],
        ['haze', new Uniform(new Vector3(0.004, 0.005, 0.006))], ['eye', new Uniform(new Vector3())],
        ['thick', new Uniform({ x: 0.012, y: 0.02 })], ['toWorld', new Uniform(new Matrix4())], ['toView', new Uniform(new Matrix4())], ['now', new Uniform(0)],
      ]),
    });
    this.uniforms.get('lampAt')!.value = this.at;
    this.uniforms.get('lampColour')!.value = this.colour;
  }
  set count(n: number) {
    this.uniforms.get('lampCount')!.value = n;
  }
  set haze(v: Vector3) {
    this.uniforms.get('haze')!.value.copy(v);
  }
  /** How fast things fade with distance, and how much the lamps glow. */
  set thick(v: [number, number]) {
    Object.assign(this.uniforms.get('thick')!.value, { x: v[0], y: v[1] });
  }
  follow(camera: PerspectiveCamera, now: number) {
    this.uniforms.get('toWorld')!.value.copy(camera.matrixWorld);
    this.uniforms.get('toView')!.value.copy(camera.projectionMatrixInverse);
    this.uniforms.get('eye')!.value.setFromMatrixPosition(camera.matrixWorld);
    this.uniforms.get('now')!.value = now;
  }
}
