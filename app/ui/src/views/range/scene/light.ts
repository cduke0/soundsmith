// Lights a whole place with any number of lamps for the price of one.
//
// How much light arrives, and from where, is worked out once for a grid of
// points. Every surface then looks up its light in that grid, so guns, hands
// and people are lit by the same lamps as the walls.

import { Data3DTexture, HalfFloatType, DataUtils, LinearFilter, RGBAFormat, Vector3, Vector4, type Color, type MeshStandardMaterial, type Texture } from 'three';
import type { Steps } from './work';

/** A glowing tube, or a point when both ends are the same. */
export interface Lamp {
  from: Vector3;
  to: Vector3;
  colour: Color;
  /** Brightness. */
  power: number;
  /** How far it reaches, in metres. */
  reach?: number;
}

/** A wave of sound that runs along the walls: seconds since it left, and how much low, middle and high it has. */
export const WAVES = 4;

export interface World {
  field: { value: Data3DTexture | null };
  fieldAt: { value: Vector3 };
  fieldSize: { value: Vector3 };
  /** Dims or flickers all lamps. */
  fieldGain: { value: number };
  waves: { value: Vector4[] };
  waveFrom: { value: Vector3 };
  mirror: { value: Texture | null };
  mirrorOn: { value: number };
  screen: { value: Vector4 };
  wet: { value: number };
  rain: { value: number };
  time: { value: number };
}

export function makeWorld(): World {
  return {
    field: { value: null },
    fieldAt: { value: new Vector3() },
    fieldSize: { value: new Vector3(1, 1, 1) },
    fieldGain: { value: 1 },
    waves: { value: Array.from({ length: WAVES }, () => new Vector4(99, 0, 0, 0)) },
    waveFrom: { value: new Vector3() },
    mirror: { value: null },
    mirrorOn: { value: 0 },
    screen: { value: new Vector4(1, 1, 1, 1) },
    wet: { value: 0 },
    rain: { value: 0 },
    time: { value: 0 },
  };
}

/** Works out the light at every point of a box, for `World.field`. `bounce` is how much comes back from the walls. */
export function* lightField(lamps: Lamp[], from: Vector3, size: Vector3, step: number, bounce: number, sky: [Color, Color] | null = null): Steps<Data3DTexture> {
  const cells = [size.x, size.y, size.z].map((v) => Math.max(2, Math.round(v / step) + 1));
  const [w, h, d] = cells;
  const total = w * h * d;
  // Per colour: the light from all sides, then its direction.
  const sums = [0, 1, 2].map(() => new Float32Array(total * 4));
  const points = lamps.flatMap((lamp) => {
    const n = lamp.from.distanceTo(lamp.to) > 0.2 ? 3 : 1;
    return Array.from({ length: n }, (_, i) => ({ at: lamp.from.clone().lerp(lamp.to, n === 1 ? 0 : i / (n - 1)), lamp, power: lamp.power / n }));
  });
  const colour = [0, 0, 0];
  for (const [n, { at, lamp, power }] of points.entries()) {
    const reach = lamp.reach ?? 40;
    colour[0] = lamp.colour.r;
    colour[1] = lamp.colour.g;
    colour[2] = lamp.colour.b;
    const range = (c: number, start: number, length: number, n: number): [number, number] => {
      const s = length / (n - 1);
      return [Math.max(0, Math.floor((c - reach - start) / s)), Math.min(n - 1, Math.ceil((c + reach - start) / s))];
    };
    const [x0, x1] = range(at.x, from.x, size.x, w);
    const [y0, y1] = range(at.y, from.y, size.y, h);
    const [z0, z1] = range(at.z, from.z, size.z, d);
    for (let z = z0; z <= z1; z++) {
      for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) {
        const dx = at.x - (from.x + (size.x * x) / (w - 1));
        const dy = at.y - (from.y + (size.y * y) / (h - 1));
        const dz = at.z - (from.z + (size.z * z) / (d - 1));
        const far = dx * dx + dy * dy + dz * dz;
        const edge = Math.max(0, 1 - (far / (reach * reach)) ** 2);
        if (edge === 0) continue;
        const light = (power / (far + 0.08)) * edge * edge;
        const spread = ((power * bounce) / (far + 7)) * edge;
        const near = 1 / Math.sqrt(far + 1e-4);
        const i = (z * h * w + y * w + x) * 4;
        for (let c = 0; c < 3; c++) {
          const s = sums[c];
          s[i] += (light * 0.25 + spread) * colour[c];
          const k = light * 0.25 * colour[c] * near;
          s[i + 1] += dx * k;
          s[i + 2] += dy * k;
          s[i + 3] += dz * k;
        }
      }
      yield;
    }
    yield ((n + 1) / points.length) * 0.8;
  }
  if (sky) {
    // Open air: soft light from above, and a little from the ground.
    for (let c = 0; c < 3; c++) {
      const up = [sky[0].r, sky[0].g, sky[0].b][c];
      const down = [sky[1].r, sky[1].g, sky[1].b][c];
      for (let i = 0; i < total; i++) {
        sums[c][i * 4] += (up + down) / 2;
        sums[c][i * 4 + 2] += (up - down) / 3;
      }
    }
  }
  // One texture with the three colours behind each other: a material can only hold 16.
  const half = new Uint16Array(total * 12);
  for (const [c, s] of sums.entries()) {
    for (let i = 0; i < s.length; i++) {
      half[c * total * 4 + i] = DataUtils.toHalfFloat(Math.min(Math.max(s[i], -60000), 60000));
      if (i % 20000 === 0) yield 0.8 + ((c + i / s.length) / 3) * 0.2;
    }
  }
  const t = new Data3DTexture(half as never, w, h, d * 3);
  t.format = RGBAFormat;
  t.type = HalfFloatType;
  t.minFilter = t.magFilter = LinearFilter;
  t.unpackAlignment = 1;
  t.needsUpdate = true;
  return t;
}

export const PARS = /* glsl */ `
varying vec3 vPlace;
uniform highp sampler3D field;
uniform vec3 fieldAt, fieldSize, waveFrom;
uniform float fieldGain, mirrorOn, wet, rain, time;
uniform vec4 waves[${WAVES}], screen;
uniform sampler2D mirror;

float hash21(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float soft(vec2 p) {
  vec2 i = floor(p), f = fract(p); f = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash21(i), hash21(i + vec2(1, 0)), f.x), mix(hash21(i + vec2(0, 1)), hash21(i + 1.0), f.x), f.y);
}
float cloudy(vec2 p) { return soft(p) * 0.55 + soft(p * 2.3 + 7.1) * 0.3 + soft(p * 5.1 + 3.7) * 0.15; }

/** Rings where drops fall into a puddle. */
vec2 rings(vec2 p) {
  vec2 sum = vec2(0.0);
  for (int k = 0; k < 2; k++) {
    vec2 q = p * (2.6 + float(k) * 1.3) + float(k) * 5.3, cell = floor(q);
    float at = hash21(cell + float(k) * 17.0), t = fract(time * (0.9 + at * 0.5) + at);
    vec2 d = fract(q) - 0.5 - (vec2(at, hash21(cell + 3.1)) - 0.5) * 0.5;
    float far = length(d), front = t * 0.42;
    sum += normalize(d + 1e-4) * sin((far - front) * 70.0) * exp(-abs(far - front) * 26.0) * (1.0 - t) * step(far, 0.48);
  }
  return sum;
}

/** Light on a surface that faces n, and in \`to\` where most of it comes from. */
vec3 lampLight(vec3 place, vec3 n, out vec3 to, out float aimed) {
  vec3 at = clamp((place + n * 0.12 - fieldAt) / fieldSize, 0.0, 1.0);
  vec3 cells = vec3(textureSize(field, 0)) / vec3(1.0, 1.0, 3.0);
  at = (at * (cells - 1.0) + 0.5) / (cells * vec3(1.0, 1.0, 3.0));
  vec4 r = texture(field, at), g = texture(field, at + vec3(0.0, 0.0, 1.0 / 3.0)), b = texture(field, at + vec3(0.0, 0.0, 2.0 / 3.0));
  vec3 all = vec3(r.x, g.x, b.x) + 1e-5;
  vec3 dir = r.yzw + g.yzw + b.yzw;
  float sum = all.r + all.g + all.b, strong = length(dir);
  to = strong > 1e-5 ? dir / strong : vec3(0, 1, 0);
  aimed = clamp(strong / sum, 0.0, 0.98);
  float q = 0.5 + 0.5 * dot(to, n), p = 1.0 + 2.0 * aimed, a = (1.0 - aimed) / (1.0 + aimed);
  return all * (a + (1.0 - a) * (p + 1.0) * pow(q, p)) * fieldGain;
}

/** The sound of a shot as it runs along walls and floor: high first, low last. */
vec3 soundWave(vec3 place) {
  float far = distance(place, waveFrom);
  vec3 sum = vec3(0);
  for (int i = 0; i < ${WAVES}; i++) {
    float t = waves[i].x;
    if (t > 1.4) continue;
    float front = t * 62.0, fade = exp(-t * 3.2) * smoothstep(1.5, 5.0, far);
    float thin = 0.18 + front * 0.012;
    vec3 band = vec3(far - front + 3.4 * (0.4 + t), far - front + 1.5 * (0.4 + t), far - front) / vec3(thin * 5.0, thin * 2.4, thin);
    band = exp(-band * band);
    sum += (band.x * waves[i].y * vec3(1.0, 0.107, 0.04) + band.y * waves[i].z * vec3(1.0, 0.527, 0.068) + band.z * waves[i].w * vec3(0.238, 0.716, 0.888)) * fade;
  }
  return sum;
}
`;

const LIGHTS = /* glsl */ `
#include <lights_fragment_maps>
{
  vec3 worldNormal = inverseTransformDirection(normal, viewMatrix), to;
  float aimed;
  vec3 lamp = lampLight(vPlace, worldNormal, to, aimed);
  #ifdef BAKED_SHADE
    // The artists' own shade: red in daylight, green under lamps.
    lamp *= 0.2 + 0.8 * max(vBaked0.r, vBaked0.g);
  #endif
  // The grid already holds all soft light; the surroundings only add reflections.
  #ifdef USE_ENVMAP
    iblIrradiance = vec3(0.0);
  #endif
  irradiance += lamp;
  vec3 toView = normalize((viewMatrix * vec4(to, 0.0)).xyz);
  float facing = saturate(dot(normal, toView));
  reflectedLight.directSpecular += lamp * aimed * facing * BRDF_GGX(toView, geometryViewDir, normal, material);
  totalEmissiveRadiance += soundWave(vPlace) * (0.25 + 0.75 * diffuseColor.rgb) * WAVE_GAIN;
}
`;

const FLOOR = /* glsl */ `
#ifdef MIRROR_FLOOR
if (mirrorOn > 0.5 && abs(vPlace.y) < 0.09) {
  vec3 up = inverseTransformDirection(normal, viewMatrix);
  if (up.y > 0.6) {
    float pool = smoothstep(0.46 - 0.05 * rain, 0.66 - 0.1 * rain, cloudy(vPlace.xz * vec2(0.55, 0.34))) * wet;
    vec2 at = gl_FragCoord.xy * screen.zw;
    // The picture in the floor is upside down.
    at = vec2(at.x, 1.0 - at.y) + up.xz * mix(0.05, 0.006, pool);
    if (rain > 0.0) at += rings(vPlace.xz) * 0.02 * rain * pool / (1.0 + 0.12 * vPlace.z * vPlace.z);
    float blur = mix(3.6, 0.4, pool);
    vec3 seen = textureLod(mirror, at, blur).rgb * 0.4
      + textureLod(mirror, at + vec2(0.0, 0.012 * (1.2 - pool)), blur + 0.5).rgb * 0.3
      + textureLod(mirror, at - vec2(0.0, 0.012 * (1.2 - pool)), blur + 0.5).rgb * 0.3;
    float edge = pow(1.0 - saturate(dot(normal, geometryViewDir)), 5.0);
    float shine = mix(0.05 + 0.5 * edge, 0.09 + 0.91 * edge, pool);
    outgoingLight = mix(outgoingLight * mix(1.0, 0.45, pool), seen, clamp(shine, 0.0, 1.0) * wet) + seen * 0.02 * wet;
  }
}
#endif
`;

/** What a material of the game has on top of a normal one. The loader leaves it in `userData`. */
interface Extra {
  shine?: number;
  /** The game's exponent for how small highlights are. */
  sharp?: number;
  person?: boolean;
  specular?: Texture | null;
  mask?: number[];
  dirt?: number[] | null;
  tint?: { texture: Texture | null; by: string; columns: number; rows: number; row: number };
  layers?: { diffuse: (Texture | null)[]; normal: (Texture | null)[] };
  bumpOnly?: boolean;
  glow?: number;
}

const FOUR = [0, 1, 2, 3];
const MAPS = /* glsl */ `
#ifdef LAYERS
  // Four kinds of ground, mixed by what the artists painted on the corners.
  vec4 share = vec4((1.0 - vBaked1.g) * (1.0 - vBaked1.b), (1.0 - vBaked1.g) * vBaked1.b, vBaked1.g * (1.0 - vBaked1.b), vBaked1.g * vBaked1.b);
  vec4 sampledDiffuseColor = texture2D(layer0, vMapUv) * share.x + texture2D(layer1, vMapUv) * share.y + texture2D(layer2, vMapUv) * share.z + texture2D(layer3, vMapUv) * share.w;
  diffuseColor.rgb *= sampledDiffuseColor.rgb;
#else
  #include <map_fragment>
#endif
#ifdef TINT_ALPHA
  diffuseColor.rgb *= texelFetch(palette, ivec2(int(mod(floor(diffuseColor.a * 255.0 + 0.5) - 32.0, float(textureSize(palette, 0).x))), tintRow), 0).rgb;
  diffuseColor.a = 1.0;
#endif
#ifdef TINT_COLOR0
  diffuseColor.rgb *= texelFetch(palette, ivec2(min(int(vBaked0.b * 255.0 + 0.5), textureSize(palette, 0).x - 1), tintRow), 0).rgb;
#endif
#ifdef DIRT
  diffuseColor.a = dot(texture2D(map, vMapUv), dirt);
  diffuseColor.rgb = vec3(0.012, 0.011, 0.01);
#endif
#ifdef FADES
  diffuseColor.a *= vBaked0.a;
#endif
`;
const NORMALS = /* glsl */ `
#ifdef LAYERS
  {
    vec2 n = (texture2D(bump0, vMapUv).xy * share.x + texture2D(bump1, vMapUv).xy * share.y + texture2D(bump2, vMapUv).xy * share.z + texture2D(bump3, vMapUv).xy * share.w) * 2.0 - 1.0;
    n *= vec2(1.0, -1.0);
    vec3 up = normalize(normal), dpx = dFdx(vViewPosition), dpy = dFdy(vViewPosition);
    vec2 ux = dFdx(vMapUv), uy = dFdy(vMapUv);
    vec3 py = cross(dpy, up), px = cross(up, dpx);
    vec3 t = py * ux.x + px * uy.x, b = py * ux.y + px * uy.y;
    float k = inversesqrt(max(dot(t, t), dot(b, b)) + 1e-12);
    normal = normalize(-(t * n.x + b * n.y) * k + up * sqrt(max(0.05, 1.0 - dot(n, n))));
  }
#else
  #include <normal_fragment_maps>
#endif
`;
const SHINE = /* glsl */ `
#include <lights_physical_fragment>
#ifdef GAME_SHINE
{
  float s = shine;
  #ifdef SPECULAR_TEX
    vec4 sp = texture2D(specularTex, vMapUv);
    #ifdef PED_SHINE
      // On people and their clothes: how much in red, how sharp in green.
      s *= sp.r * sp.r * 1.5;
      material.roughness = clamp(pow(2.0 / (sharp * sp.g + 2.0), 0.25), 0.2, 1.0);
    #else
      s *= dot(sp.rgb, shineMask);
      material.roughness = clamp(mix(material.roughness * 1.7, material.roughness, sp.a), 0.12, 1.0);
    #endif
  #endif
  material.specularColor = mix(vec3(0.012), vec3(0.32), clamp(s, 0.0, 1.0)) * mix(vec3(1.0), normalize(diffuseColor.rgb + 0.02) * 1.6, 0.35);
  material.specularColorBlended = material.specularColor;
}
#endif
`;

/** Makes a material use the light grid, the sound waves, the floor's reflection, and all that the game's own materials have. */
export function litBy(world: World, m: MeshStandardMaterial, what: { floor?: boolean; waves?: number; baked?: boolean } = {}): MeshStandardMaterial {
  if (m.userData.lit) return m;
  m.userData.lit = true;
  const x = m.userData as Extra;
  const has = !!m.map;
  const tint = x.tint?.texture && has ? x.tint : null;
  const flat = m.transparent;
  m.defines = {
    ...m.defines, WAVE_GAIN: (what.waves ?? 0).toFixed(3),
    ...(what.floor && !flat ? { MIRROR_FLOOR: 1 } : {}), ...(what.baked && !flat ? { BAKED_SHADE: 1 } : {}),
    ...(x.shine !== undefined ? { GAME_SHINE: 1 } : {}), ...(x.specular && has ? { SPECULAR_TEX: 1 } : {}), ...(x.person ? { PED_SHINE: 1 } : {}),
    ...(tint ? (tint.by === 'diffuse_alpha' ? { TINT_ALPHA: 1 } : { TINT_COLOR0: 1 }) : {}),
    ...(x.layers && has ? { LAYERS: 1 } : {}), ...(x.dirt && has ? { DIRT: 1 } : {}), ...(what.baked && m.polygonOffset ? { FADES: 1 } : {}),
  };
  const own: Record<string, { value: unknown }> = {
    shine: { value: x.shine ?? 0 }, sharp: { value: x.sharp ?? 32 }, shineMask: { value: new Vector3(...(x.mask ?? [1, 0, 0])) }, specularTex: { value: x.specular ?? null },
    palette: { value: tint?.texture ?? null }, tintRow: { value: tint?.row ?? 0 }, dirt: { value: new Vector4(...(x.dirt ?? [1, 0, 0, 0])) },
  };
  if (x.layers) for (const i of FOUR) {
    own[`layer${i}`] = { value: x.layers.diffuse[i] ?? x.layers.diffuse[0] };
    own[`bump${i}`] = { value: x.layers.normal[i] ?? x.layers.normal[0] };
  }
  m.onBeforeCompile = (shader) => {
    Object.assign(shader.uniforms, world, own);
    const baked = '\nvarying vec4 vBaked0, vBaked1;';
    shader.vertexShader = shader.vertexShader
      .replace('#include <common>', `#include <common>\nvarying vec3 vPlace;\nattribute vec4 baked0, baked1;${baked}`)
      .replace('#include <project_vertex>', '#include <project_vertex>\n{ vec4 here = vec4(transformed, 1.0);\n#ifdef USE_INSTANCING\nhere = instanceMatrix * here;\n#endif\nvPlace = (modelMatrix * here).xyz; vBaked0 = baked0; vBaked1 = baked1; }');
    shader.fragmentShader = shader.fragmentShader
      .replace('#include <common>', `#include <common>\n${PARS}${baked}
uniform float shine, sharp; uniform vec3 shineMask; uniform sampler2D specularTex, palette; uniform int tintRow; uniform vec4 dirt;
#ifdef LAYERS
uniform sampler2D layer0, layer1, layer2, layer3, bump0, bump1, bump2, bump3;
#endif`)
      .replace('#include <map_fragment>', MAPS)
      .replace('#include <normal_fragment_maps>', NORMALS)
      .replace('#include <lights_physical_fragment>', SHINE)
      .replace('#include <lights_fragment_maps>', LIGHTS)
      .replace('#include <opaque_fragment>', `${FLOOR}\n#include <opaque_fragment>`);
  };
  m.customProgramCacheKey = () => `lit${JSON.stringify(m.defines)}`;
  return m;
}
