// The range: a concrete tunnel, a rifle and a target, all made of formulas. One ray for each point of the picture.
// Metres. x goes right, y up and z away from the player.

export const TUNNEL = `
precision highp float; precision highp int;
in vec2 uv; out vec4 o;

const int LAMPS = 9, STATIONS = 14, CASES = 6;
uniform vec2 size, shift, lens;
uniform float focal, wall, middle, pitch, seed, time;
uniform vec3 eye; uniform mat3 look;
uniform sampler2D bars; // three half heights for every bar along the walls
uniform vec3 stations[STATIONS]; uniform float apart; // the light of those bars, in lumps
uniform float lamps[LAMPS];
uniform vec3 gunAt; uniform mat3 gunTurn; uniform float charge;
uniform vec4 flash; // where the muzzle is, and how bright
uniform vec2 star; // turn and size of the flash
uniform vec4 plateTurn; // sine and cosine of how far the target leans, then of its twist
uniform vec3 plateAt;
uniform vec4 cases[CASES]; uniform vec3 caseTurn[CASES];
uniform vec4 sparks; // where they start, and for how long they have flown
uniform float smoke;
uniform vec4 streak; // from where to where along the shot, how bright

const vec3 LO = vec3(1., .107, .040), MID = vec3(1., .527, .069), HI = vec3(.238, .716, .887);
const vec3 WARM = vec3(1., .968, .925);
const vec3 BONE = vec3(.66, .645, .60);
const float ROOF = 3.25, SIDE = 2.78, FAR = 46.;

float hash(vec2 p) { vec3 q = fract(vec3(p.xyx) * .1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + 1.), f.x), f.y);
}
float cloud(vec2 p) { float s = 0., a = .5; for (int i = 0; i < 5; i++) { s += a * noise(p); p = p * 2.03 + 17.1; a *= .5; } return s; }
float rounded(vec3 p, vec3 b, float r) { vec3 q = abs(p) - b + r; return length(max(q, 0.)) + min(max(q.x, max(q.y, q.z)), 0.) - r; }
float rounded2(vec2 p, vec2 b, float r) { vec2 q = abs(p) - b + r; return length(max(q, 0.)) + min(max(q.x, q.y), 0.) - r; }
float rod(vec3 p, vec3 a, vec3 b, float r) { vec3 q = p - a, d = b - a; return length(q - d * clamp(dot(q, d) / dot(d, d), 0., 1.)) - r; }
float tube(vec3 p, float r, float from, float to) { vec2 q = vec2(length(p.xy) - r, abs(p.z - (from + to) / 2.) - (to - from) / 2.); return min(max(q.x, q.y), 0.) + length(max(q, 0.)); }
float melt(float a, float b, float k) { float h = max(k - abs(a - b), 0.) / k; return min(a, b) - h * h * k * .25; }

// ---- The place ----

float silhouette(vec2 p) {
  float body = rounded2(p - vec2(0, 1.02), vec2(.235 - .05 * smoothstep(.2, -.5, p.y - 1.02), .37), .09);
  float neck = rounded2(p - vec2(0, 1.43), vec2(.06, .1), .02);
  return melt(min(body, neck), rounded2(p - vec2(0, 1.6), vec2(.088, .115), .075), .03);
}
float plate(vec3 p) {
  float d = max(silhouette(p.xy), abs(p.z) - .011);
  return max(d, 0.);
}
vec3 leaning(vec3 p) {
  p -= plateAt;
  p.xz = mat2(plateTurn.w, plateTurn.z, -plateTurn.z, plateTurn.w) * p.xz;
  p.y -= .5;
  p.yz = mat2(plateTurn.y, plateTurn.x, -plateTurn.x, plateTurn.y) * p.yz;
  p.y += .5;
  return p;
}
float stand(vec3 p) {
  vec3 q = vec3(abs(p.x) - .15, p.yz);
  float d = rounded(q - vec3(0, .32, .03), vec3(.016, .33, .012), .004);
  d = min(d, rounded(p - vec3(0, .5, .03), vec3(.2, .02, .014), .004));
  return min(d, rounded(q - vec3(0, .02, .05), vec3(.022, .02, .26), .006));
}
/** Distance to the nearest thing, and what it is: 1 concrete, 2 floor, 3 lamp, 4 metal, 5 target. */
vec2 place(vec3 p) {
  vec2 r = vec2(min(SIDE - abs(p.x), min(ROOF - p.y, FAR - p.z)), 1.);
  float cell = mod(p.z + 2., 4.) - 2.;
  // A frame every four metres, with cut corners.
  float inner = min(2.5 - abs(p.x), 3.0 - p.y);
  inner = min(inner, (2.5 + 3.0 - .42 - abs(p.x) - p.y) * .7071);
  float frame = max(abs(cell) - .24, inner);
  frame = max(frame, (abs(cell) - .24 + inner - .035) * .7071);
  if (frame < r.x) r = vec2(frame, 1.);
  float low = rounded(vec3(abs(p.x) - SIDE, p.y, 0), vec3(.16, .2, 1.), .03);
  if (low < r.x) r = vec2(low, 1.);
  if (p.y < r.x) r = vec2(p.y, 2.);
  float between = mod(p.z, 4.) - 2.;
  vec3 l = vec3(p.x, p.y - (ROOF - .13), between);
  float d = rounded(l, vec3(.115, .05, .95), .015);
  if (d < r.x) r = vec2(d, l.y < -.03 && abs(l.x) < .09 && abs(l.z) < .92 ? 3. : 4.);
  // Pipes in the corners of the roof.
  vec2 c = vec2(abs(p.x) - 2.28, p.y - 2.9);
  float pipes = min(length(c) - .045, min(length(c - vec2(.13, -.02)) - .03, length(c - vec2(.21, -.05)) - .022));
  if (pipes < r.x) r = vec2(pipes, 4.);
  if (abs(p.z - plateAt.z) < 1.2) {
    float t = plate(leaning(p));
    if (t < r.x) r = vec2(t, 5.);
    float s = stand(p - vec3(plateAt.xy, plateAt.z));
    if (s < r.x) r = vec2(s, 4.);
  }
  // Two more stand further back.
  for (int i = 0; i < 2; i++) {
    vec3 q = p - (i == 0 ? vec3(1.25, 0, 17.6) : vec3(-1.35, 0, 25.4));
    if (abs(q.z) > 1.2) continue;
    float t = plate(q);
    if (t < r.x) r = vec2(t, 5.);
    float s = stand(q);
    if (s < r.x) r = vec2(s, 4.);
  }
  return r;
}
vec3 normalOf(vec3 p, float e) {
  vec2 k = vec2(1, -1);
  return normalize(k.xyy * place(p + k.xyy * e).x + k.yyx * place(p + k.yyx * e).x + k.yxy * place(p + k.yxy * e).x + k.xxx * place(p + k.xxx * e).x);
}

/** The sound on the walls, where the ray crosses them. Nothing if there is no bar. */
vec4 sound(vec3 ro, vec3 rd, float far, out float at) {
  at = (wall * sign(rd.x) - ro.x) / rd.x;
  if (at > far || at < 0.) return vec4(0);
  vec3 p = ro + rd * at;
  float n = p.z / pitch;
  int i = int(floor(n));
  if (i < 0 || i >= textureSize(bars, 0).x) return vec4(0);
  vec3 h = texelFetch(bars, ivec2(i, 0), 0).xyz;
  float across = abs(fract(n) - .5) * pitch, half_ = pitch * .29, y = abs(p.y - middle);
  // Round ends, as everywhere else.
  float end = y + half_ - sqrt(max(half_ * half_ - across * across, 0.));
  if (across > half_) return vec4(0);
  float top = max(h.x, max(h.y, h.z));
  if (end > top || top < .02) return vec4(0);
  vec3 c = vec3(0); float best = 99.;
  if (end <= h.x && h.x < best) { best = h.x; c = LO; }
  if (end <= h.y && h.y < best) { best = h.y; c = MID; }
  if (end <= h.z && h.z < best) { best = h.z; c = HI; }
  return vec4(c, 1);
}

/** What the bars throw on the concrete right behind them. */
vec3 beside(vec3 p) {
  float off = abs(abs(p.x) - wall);
  if (off > .5) return vec3(0);
  vec3 sum = vec3(0);
  int i = int(floor(p.z / pitch)), n = textureSize(bars, 0).x;
  for (int k = -4; k < 5; k++) {
    if (i + k < 0 || i + k >= n) continue;
    vec3 h = texelFetch(bars, ivec2(i + k, 0), 0).xyz;
    float y = abs(p.y - middle), w = exp(-float(k * k) * .10);
    float a = min(h.x, min(h.y, h.z)), c = max(h.x, max(h.y, h.z)), b = h.x + h.y + h.z - a - c;
    vec3 inner = h.x == a ? LO : h.y == a ? MID : HI, outer = h.x == c ? LO : h.y == c ? MID : HI, between = (LO + MID + HI) - inner - outer;
    // Each colour lights the part of the wall that it covers, and a little around it.
    sum += w * (inner * smoothstep(a + .22, a - .22, y) * step(.02, a) + between * smoothstep(.3, .0, abs(y - (a + b) / 2.) - (b - a) / 2.) * step(.02, b) + outer * smoothstep(.36, .0, abs(y - (b + c) / 2.) - (c - b) / 2.) * step(.02, c));
  }
  return sum * .075 * smoothstep(.5, .1, off);
}
/** Light at a point: lamps, the sound on the walls, and the shot itself. */
vec3 lit(vec3 p, vec3 n, bool shade) {
  vec3 sum = vec3(.0035, .0038, .0042) * (1.2 + n.y);
  for (int i = 0; i < LAMPS; i++) {
    float z = float(i) * 4. - 2.;
    if (lamps[i] <= 0. || abs(z - p.z) > 15.) continue;
    vec3 d = vec3(0, ROOF - .19, clamp(p.z, z - .9, z + .9)) - p;
    float l2 = dot(d, d), l = sqrt(l2);
    d /= l;
    float k = max(dot(n, d), 0.) * (.25 + .75 * max(d.y, 0.)) / (l2 + .12);
    if (shade && k > .004 && abs(z - p.z) < 5.) {
      float open = 1., t = .06;
      for (int s = 0; s < 14; s++) {
        float h = place(p + n * .01 + d * t).x;
        open = min(open, 9. * h / t);
        t += clamp(h, .05, .4);
        if (open < .01 || t > l - .25) break;
      }
      k *= clamp(open, 0., 1.);
    }
    sum += WARM * lamps[i] * k;
  }
  for (int i = 0; i < STATIONS; i++) {
    float z = (float(i) + .5) * apart;
    if (abs(z - p.z) > 9.) continue;
    for (float s = -1.; s < 2.; s += 2.) {
      vec3 d = vec3(s * (wall - .08), middle, z) - p;
      float l2 = dot(d, d);
      sum += stations[i] * (.22 + .78 * max(dot(n, d) / sqrt(l2), 0.)) / (l2 + .9);
    }
  }
  if (flash.w > 0.) {
    vec3 d = flash.xyz - p;
    float l2 = dot(d, d);
    sum += vec3(1., .86, .66) * flash.w * (.15 + .85 * max(dot(n, d) / sqrt(l2), 0.)) / (l2 + .25);
  }
  return sum;
}
/** How much light the dusty air sends to the eye along the way. */
vec3 air(vec3 ro, vec3 rd, float far) {
  vec3 sum = vec3(0);
  for (int i = 0; i < LAMPS; i++) {
    if (lamps[i] <= 0.) continue;
    vec3 q = ro - vec3(0, ROOF - .5, float(i) * 4. - 2.);
    float b = dot(q, rd), h = sqrt(max(dot(q, q) - b * b, .05));
    sum += WARM * lamps[i] * (atan((far + b) / h) - atan(b / h)) / h * .5;
  }
  for (int i = 0; i < STATIONS; i++) for (float s = -1.; s < 2.; s += 2.) {
    vec3 q = ro - vec3(s * (wall - .15), middle, (float(i) + .5) * apart);
    float b = dot(q, rd), h = sqrt(max(dot(q, q) - b * b, .12));
    sum += stations[i] * (atan((far + b) / h) - atan(b / h)) / h;
  }
  if (flash.w > 0.) {
    vec3 q = ro - flash.xyz;
    float b = dot(q, rd), h = sqrt(max(dot(q, q) - b * b, .06));
    sum += vec3(1., .88, .70) * flash.w * (atan((far + b) / h) - atan(b / h)) / h * .8;
  }
  return sum * .0017;
}

float march(vec3 ro, vec3 rd, float far, int steps, out float kind) {
  float t = 0.; kind = 0.;
  for (int i = 0; i < steps; i++) {
    vec2 h = place(ro + rd * t);
    kind = h.y;
    if (h.x < .0006 * (1. + t)) break;
    t += h.x * .96;
    if (t > far) break;
  }
  return t;
}
/** What a surface looks like by itself. */
vec3 stuff(vec3 p, vec3 n, float kind, out float wet) {
  wet = 0.;
  if (kind < 1.5) {
    vec2 q = abs(n.x) > .6 ? p.zy : abs(n.y) > .6 ? p.xz : p.xy;
    float c = cloud(q * 1.7 + 3.) * .6 + cloud(q * 9.) * .4;
    vec3 a = vec3(.206, .209, .214) * (.55 + .85 * c);
    // Marks of the boards it was cast in, streaks where water ran down, small holes.
    float board = smoothstep(.012, .0, abs(fract(q.y / .62) - .5) * .62 - .002);
    a *= 1. - .3 * board;
    a *= 1. - .35 * smoothstep(.55, .8, noise(vec2(q.x * 6., q.y * .5))) * step(.6, abs(n.x) + abs(n.z));
    vec2 hole = vec2(fract(q.x / 1.) - .5, fract(q.y / .62 + .5) - .5) * vec2(1., .62);
    a *= 1. - .75 * smoothstep(.022, .014, length(hole));
    a *= mix(.5, 1., smoothstep(0., .5, p.y));
    return a;
  }
  if (kind < 2.5) {
    float c = cloud(p.xz * 2.3);
    wet = smoothstep(.40, .58, cloud(p.xz * vec2(.75, .42) + 5.) + .12 * c);
    vec3 a = vec3(.124, .126, .130) * (.5 + c);
    float line = smoothstep(.055, .045, abs(abs(p.x) - 1.42)) * smoothstep(.25, .5, cloud(p.xz * 7.) + .12);
    float across = smoothstep(.055, .045, abs(p.z - 5.2)) * step(abs(p.x), 1.42) * smoothstep(.25, .5, cloud(p.xz * 7.) + .12);
    a = mix(a, vec3(.5, .49, .46), .8 * max(line, across));
    return a * mix(1., .45, wet);
  }
  if (kind < 4.5) return vec3(.10, .10, .102) * (.7 + .6 * noise(p.zy * 40.));
  return BONE;
}
vec3 target(vec3 p) {
  float worn = cloud(p.xy * 9.);
  vec3 a = BONE * (1.15 + .5 * worn);
  // Rings on the chest and a square on the head, in the grey of the app.
  float r = length((p.xy - vec2(0, 1.09)) * vec2(1., .82));
  float ring = min(abs(r - .15), abs(r - .085));
  a = mix(a, vec3(.05), smoothstep(.008, .004, ring));
  a = mix(a, vec3(.05), smoothstep(.034, .03, r));
  a = mix(a, vec3(.05), smoothstep(.007, .003, abs(rounded2(p.xy - vec2(0, 1.61), vec2(.045, .055), .01))));
  return a;
}
/** The tunnel along a ray, without mirrors. */
vec3 tunnel(vec3 ro, vec3 rd, int steps, bool shade, out float t, out vec3 p, out vec3 n, out float kind, out float wet) {
  t = march(ro, rd, 60., steps, kind);
  p = ro + rd * t;
  n = normalOf(p, .0009 * (1. + t));
  wet = 0.;
  vec3 c;
  if (kind > 2.5 && kind < 3.5) {
    float near = lamps[clamp(int(floor(p.z / 4.)) + 1, 0, LAMPS - 1)];
    c = WARM * (.03 + near * 7.);
  } else {
    vec3 a = kind > 4.5 && abs(p.z - plateAt.z) < 1.2 ? target(leaning(p)) : kind > 4.5 ? BONE * .8 : stuff(p, n, kind, wet);
    float ao = clamp(place(p + n * .12).x / .12, 0., 1.) * .5 + clamp(place(p + n * .4).x / .4, 0., 1.) * .5;
    c = a * (lit(p, n, shade) * mix(.25, 1., ao) + beside(p));
  }
  float at;
  vec4 s = sound(ro, rd, t, at);
  if (s.a > 0.) {
    c = s.rgb * .92;
    t = at;
    kind = 9.;
  }
  return c * exp(-t * .024) + air(ro, rd, t);
}

// ---- The rifle, in its own space: z runs along the barrel ----

vec2 rifle(vec3 p) {
  vec2 r = vec2(1e3, 0.);
  float d;
  #define PART(shape, what) d = shape; if (d < r.x) r = vec2(d, what);
  // Receiver.
  PART(rounded(p - vec3(0, -.030, -.012), vec3(.0155, .024, .096), .004), 1.)
  float upper = rounded(p - vec3(0, .010, 0), vec3(.0185, .0215, .118), .007);
  upper = max(upper, -rounded(p - vec3(-.0195, .004, .02), vec3(.0022, .0035, .075), .001));
  PART(upper, 1.)
  PART(rounded(p - vec3(-.0165, -.010, .028), vec3(.0035, .009, .006), .0015), 2.)
  PART(tube(vec3(p.z + .052, p.y + .026, p.x + .017).xyz, .0065, -.003, .003), 2.)
  PART(tube(vec3(p.z - .078, p.y + .028, p.x + .0165).xyz, .0042, -.002, .002), 2.)
  PART(rounded(p - vec3(-.0185, -.026, -.047), vec3(.002, .003, .0105), .001), 5.)
  // Rail with its teeth.
  float rail = rounded(p - vec3(0, .0362, .146), vec3(.0106, .0052, .262), .0012);
  float tooth = abs(mod(p.z, .0104) - .0052) - .0024;
  rail = max(rail, -max(tooth, .0375 - p.y));
  PART(rail, 1.)
  // Handguard, eight sides, with slots.
  vec3 q = p - vec3(0, .0055, .262);
  float hand = max(max(abs(q.x), abs(q.y)) - .0228, (abs(q.x) + abs(q.y)) * .7071 - .0265);
  hand = max(hand, abs(q.z) - .143);
  float s = mod(q.z + .021, .042) - .021;
  float slot = rounded2(vec2(s, q.y), vec2(.0145, .0044), .0043);
  float slot2 = rounded2(vec2(mod(q.z, .042) - .021, (abs(q.y) - abs(q.x)) * .7071), vec2(.0145, .0036), .0035);
  float bore = length(q.xy) - .0185;
  float cut = min(max(slot, abs(abs(q.x) - .02) - .006), max(slot2, .018 - length(q.xy)));
  hand = max(hand, -max(cut, abs(q.z) - .125));
  PART(hand * .8, 3.)
  PART(max(bore, abs(q.z) - .14), 1.)
  PART(max(max(max(abs(q.x), abs(q.y)) - .0238, (abs(q.x) + abs(q.y)) * .7071 - .0275), abs(q.z + .137) - .006), 1.)
  // Barrel and muzzle.
  vec3 b = p - vec3(0, .0055, 0);
  PART(tube(b, .0082, .40, .47), 2.)
  float brake = tube(b, .0128, .452, .518) ;
  brake = max(brake, -rounded(vec3(b.xy, mod(b.z - .468, .015) - .0075), vec3(.03, .0052, .0036), .001) - (b.z < .468 || b.z > .513 ? 1. : 0.));
  brake = max(brake, .0055 - length(b.xy));
  PART(brake, 2.)
  // Sight: a frame to look through.
  PART(rounded(p - vec3(0, .0475, .024), vec3(.0135, .0075, .040), .002), 1.)
  vec3 g = p - vec3(0, .080, .024);
  float hood = rounded(g, vec3(.0235, .0245, .0285), .0075);
  hood = max(hood, -rounded(g - vec3(0, .001, 0), vec3(.0188, .0192, .06), .005));
  PART(hood, 1.)
  PART(tube(vec3(g.z + .004, g.y + .017, g.x + .0245), .0058, -.0035, .0035), 2.)
  // Folded front sight, and a lamp on the side.
  PART(rounded(p - vec3(0, .0465, .368), vec3(.0095, .0062, .021), .002), 1.)
  PART(tube(p - vec3(-.0365, .011, 0), .0112, .318, .392), 1.)
  PART(tube(p - vec3(-.0365, .011, 0), .0135, .376, .398), 5.)
  PART(rounded(p - vec3(-.026, .009, .345), vec3(.006, .005, .017), .001), 1.)
  // Charging handle.
  PART(rounded(p - vec3(0, .0275, -.124 - charge), vec3(.0085, .0036, .022), .001), 2.)
  PART(rounded(p - vec3(-.006, .0275, -.139 - charge), vec3(.025, .0042, .0065), .0015), 2.)
  // Stock.
  PART(tube(p - vec3(0, .004, 0), .0142, -.31, -.112), 1.)
  PART(rounded(p - vec3(0, -.014, -.262), vec3(.0175, .046, .062), .010), 3.)
  // Magazine and grip.
  PART(rounded(p - vec3(0, -.050, .060), vec3(.0165, .022, .036), .004), 1.)
  vec3 a = p - vec3(0, -.105, .064 + .10 * (p.y + .06) * (p.y + .06) * 4.);
  PART(rounded(a, vec3(.0125, .066, .029), .004), 6.)
  vec3 h = p - vec3(0, -.085, -.083); h.z += h.y * -.38;
  PART(rounded(h, vec3(.0145, .045, .019), .009), 6.)
  // A glove around the handguard, and the sleeve.
  float glove = rounded(p - vec3(-.003, -.032, .262), vec3(.0275, .0125, .046), .012);
  glove = melt(glove, rod(p, vec3(-.030, -.030, .236), vec3(-.0335, -.004, .276), .0112), .016);
  glove = melt(glove, rod(p, vec3(-.0335, -.004, .276), vec3(-.0325, .010, .305), .0100), .008);
  for (int i = 0; i < 4; i++) {
    float z = .226 + float(i) * .0215;
    glove = melt(glove, rod(p, vec3(.022, -.032, z), vec3(.0345, -.008, z + .002), .0098), .006);
    glove = melt(glove, rod(p, vec3(.0345, -.008, z + .002), vec3(.0305, .014, z + .003), .0088), .004);
  }
  glove = melt(glove, rod(p, vec3(-.014, -.041, .232), vec3(-.047, -.084, .146), .0265), .03);
  PART(glove * .85, 7.)
  vec3 e = p - vec3(-.047, -.084, .146), along = normalize(vec3(-.118, -.150, -.22));
  float far = clamp(dot(e, along), .012, .34);
  float sleeve = length(e - along * far) - (.031 + far * .062) - .0016 * sin(far * 170. + 2. * sin(e.x * 60.));
  PART(sleeve * .75, 8.)
  PART((length(e - along * .012) - .0335) * .9, 7.)
  return r;
}
vec3 rifleNormal(vec3 p) {
  vec2 k = vec2(1, -1) * .00028;
  return normalize(k.xyy * rifle(p + k.xyy).x + k.yyx * rifle(p + k.yyx).x + k.yxy * rifle(p + k.yxy).x + k.xxx * rifle(p + k.xxx).x);
}
/** A quick look at the tunnel, for what shines on the rifle. */
vec3 mirror(vec3 ro, vec3 rd) {
  vec3 c = vec3(.006, .0063, .0068);
  float t = (wall * sign(rd.x) - ro.x) / (abs(rd.x) < 1e-4 ? 1e-4 : rd.x);
  vec3 p = ro + rd * t;
  if (t > 0. && p.y > 0. && p.y < ROOF) {
    float at;
    vec4 s = sound(ro, rd, 60., at);
    c += s.rgb * 1.1 * exp(-t * .03);
  }
  if (rd.y > 0.) {
    t = (ROOF - .18 - ro.y) / rd.y;
    p = ro + rd * t;
    float i = floor(p.z / 4.) + 1.;
    if (i >= 0. && i < float(LAMPS) && abs(p.x) < SIDE) {
      float z = mod(p.z, 4.) - 2.;
      c += WARM * lamps[int(i)] * (1.9 * smoothstep(.16, .06, abs(p.x)) * smoothstep(1.05, .9, abs(z)) + .035) * exp(-t * .03);
    }
  }
  return c;
}
vec3 onRifle(vec3 p, vec3 rd, vec2 hit, vec3 inside) {
  vec3 nl = rifleNormal(inside), n = gunTurn * nl;
  float what = hit.y;
  vec3 a = vec3(.026, .0265, .028); float rough = .34, shine = .24;
  if (what == 2.) { a = vec3(.05, .051, .054); rough = .22; shine = .35; }
  if (what == 3.) { a = BONE * .72; rough = .5; shine = .04; }
  if (what == 5.) { a = BONE * .8; rough = .4; shine = .05; }
  if (what == 6.) { a = vec3(.021, .0215, .023); rough = .55; shine = .04; }
  if (what == 7.) { a = vec3(.034, .035, .037) * (.75 + .5 * noise(inside.xz * 900.)); rough = .8; shine = .03; }
  if (what == 8.) { a = vec3(.075, .077, .080) * (.7 + .6 * noise(inside.zy * vec2(300., 1100.))); rough = .95; shine = .015; }
  // Worn, paler edges, as on anything that is used.
  float round_ = clamp(rifle(inside - nl * .0016).x / -.0016, 0., 1.);
  if (what < 4.) a = mix(a * 1.9 + .02, a, smoothstep(.55, .95, round_));
  float ao = .35 + .65 * clamp(rifle(inside + nl * .008).x / .008, 0., 1.);
  ao *= .5 + .5 * clamp(rifle(inside + nl * .03).x / .03, 0., 1.);
  vec3 c = a * lit(p, n, false) * ao;
  // Shine of the lamps right above.
  float up = pow(clamp(1. + dot(n, rd), 0., 1.), 5.);
  vec3 r = reflect(rd, n);
  vec3 away = vec3(hash(gl_FragCoord.xy + seed * 91.7), hash(gl_FragCoord.yx + seed * 37.3), hash(gl_FragCoord.xy * 1.7 + seed * 53.9)) - .5;
  r = normalize(r + away * rough * rough * 2.6);
  c += mirror(p, r) * (shine + (1. - shine) * up * (1. - rough)) * ao;
  // The flash runs along everything that faces it.
  if (flash.w > 0.) {
    vec3 d = normalize(flash.xyz - p), h = normalize(d - rd);
    c += vec3(1., .86, .66) * flash.w * pow(max(dot(n, h), 0.), 24.) * shine * .5 / (dot(flash.xyz - p, flash.xyz - p) + .05);
  }
  return c;
}

float toLine(vec3 ro, vec3 rd, vec3 a, vec3 b, out float at, out float t) {
  vec3 d = b - a, w = ro - a;
  float dd = dot(d, d), rdd = dot(rd, d), dw = dot(d, w), rw = dot(rd, w);
  float den = dd - rdd * rdd;
  at = clamp((dw - rdd * rw) / max(den, 1e-7), 0., 1.);
  vec3 p = a + d * at;
  t = dot(p - ro, rd);
  return length(ro + rd * t - p);
}

void main() {
  vec2 px = uv * size - size * .5 + shift;
  vec3 ro = eye, rd = normalize(vec3(px / focal, 1));
  // The lens looks at the target. What is near is a little soft.
  vec3 aim = rd * (plateAt.z / rd.z);
  ro += look * vec3(lens, 0);
  rd = look * normalize(aim - vec3(lens, 0));

  float t, kind, wet; vec3 p, n;
  vec3 c = tunnel(ro, rd, 150, true, t, p, n, kind, wet);
  float open = exp(-t * .024);
  if (kind > 1.5 && kind < 2.5) {
    // The floor mirrors, more so where it is wet.
    vec2 e = vec2(.03, 0);
    float rough = mix(.10, .006, wet);
    vec3 bump = vec3(noise(p.xz * 26.) - noise(p.xz * 26. + e.xy * 26.), 0, noise(p.xz * 26.) - noise(p.xz * 26. + e.yx * 26.)) * mix(.10, .010, wet);
    vec3 away = vec3(hash(gl_FragCoord.xy + seed * 71.3) - .5, 0, hash(gl_FragCoord.yx + seed * 17.9) - .5) * rough;
    vec3 m = normalize(n + bump + away);
    vec3 r = reflect(rd, m); r.y = abs(r.y);
    float f = mix(.05, .20, wet) + .8 * pow(1. - max(dot(-rd, m), 0.), 4.) * mix(.35, 1., wet);
    float t2, k2, w2; vec3 p2, n2;
    c += tunnel(p + vec3(0, .004, 0), r, 70, false, t2, p2, n2, k2, w2) * f * open;
  }

  // The shot: a streak, and sparks where it hits.
  float at, l;
  if (streak.z > 0.) {
    vec3 from = mix(flash.xyz, plateAt + vec3(0, 1.1, 0), streak.x), to = mix(flash.xyz, plateAt + vec3(0, 1.1, 0), streak.y);
    float d = toLine(ro, rd, from, to, at, l);
    if (l < t) c += vec3(1., .93, .8) * streak.z * exp(-pow(d / (.004 + l * .0009), 2.));
  }
  if (sparks.w >= 0. && sparks.w < .3) {
    vec3 q = sparks.xyz - ro;
    if (length(cross(q, rd)) < 1.1) for (int i = 0; i < 18; i++) {
      float s = float(i) + floor(sparks.x * 7919.);
      vec3 v = vec3(hash(vec2(s, 1.3)) * 2. - 1., hash(vec2(s, 2.7)) * 1.6 - .5, -hash(vec2(s, 5.1)) * .9 - .1) * (1.5 + 5. * hash(vec2(s, 9.7)));
      float w = sparks.w, w0 = max(w - .018, 0.);
      vec3 a = sparks.xyz + v * w0 * (1. - w0) - vec3(0, 4.9, 0) * w0 * w0, b = sparks.xyz + v * w * (1. - w) - vec3(0, 4.9, 0) * w * w;
      float d = toLine(ro, rd, a, b + 1e-4, at, l);
      c += vec3(1., .9, .72) * 5. * exp(-pow(d / .0065, 2.)) * exp(-w * (9. + 9. * hash(vec2(s, 4.)))) * step(l, t + .3);
    }
    c += vec3(1., .9, .75) * .8 * exp(-dot(cross(q, rd), cross(q, rd)) * 120.) * exp(-sparks.w * 40.);
  }

  // Empty cases on their way out.
  for (int i = 0; i < CASES; i++) {
    if (cases[i].w <= 0.) continue;
    vec3 e = caseTurn[i] * .017;
    float d = toLine(ro, rd, cases[i].xyz - e, cases[i].xyz + e, at, l);
    if (d < .0052 && l > .05 && l < t) {
      float b = sqrt(max(.0052 * .0052 - d * d, 0.));
      vec3 q = ro + rd * (l - b);
      vec3 m = normalize(q - (cases[i].xyz + e * (at * 2. - 1.)));
      c = vec3(.30, .30, .31) * lit(q, m, false) * .8 + mirror(q, reflect(rd, m)) * .6;
      t = l - b;
    }
  }

  // The rifle is close, so it is searched for in its own small box.
  vec3 go = (ro - gunAt) * gunTurn, gd = rd * gunTurn;
  vec3 low = (vec3(-.24, -.36, -.33) - go) / gd, high = (vec3(.06, .115, .53) - go) / gd;
  vec3 near = min(low, high), far = max(low, high);
  float from = max(max(near.x, near.y), max(near.z, .03)), until = min(min(far.x, far.y), far.z);
  bool covered = false;
  if (from < until) {
    float g = from; vec2 h;
    for (int i = 0; i < 110; i++) {
      h = rifle(go + gd * g);
      if (h.x < .00016) { covered = true; break; }
      g += h.x * .92;
      if (g > until) break;
    }
    if (covered) {
      c = onRifle(ro + rd * g, rd, h, go + gd * g);
      t = g;
    }
  }

  // A thread of smoke from the muzzle, that breaks up as it rises.
  if (smoke > 0. && !(covered && t < .9)) {
    vec3 q = (flash.xyz - eye) * look;
    vec2 f = (px / focal - q.xy / q.z) * q.z;
    float h = f.y - .004;
    if (h > 0. && h < .5) {
      float bend = (noise(vec2(h * 9. - time * 1.6, 3.)) - .5) * .11 * smoothstep(0., .25, h) + .035 * h;
      float wide = .0035 + h * .055;
      float curl = noise(vec2(f.x * 60. + bend * 200., h * 26. - time * 5.)) * .7 + .3;
      c += vec3(.95, .97, 1.) * smoke * .11 * curl * exp(-pow((f.x - bend) / wide, 2.)) * exp(-h * 7.) * smoothstep(0., .012, h);
    }
  }

  // The flash itself: a hot middle and a few long points.
  if (flash.w > 0.) {
    vec3 q = (flash.xyz - eye) * look;
    vec2 f = (px / focal - q.xy / q.z) * q.z / star.y;
    float r = length(f), a = atan(f.y, f.x) + star.x;
    float points = pow(abs(cos(a * 2.5)), 26.) * .75 + pow(abs(cos(a * 1.5 + 1.1)), 44.) + pow(abs(cos(a * 4. + .4)), 60.) * .4;
    r *= .8 + .5 * noise(vec2(a * 2.2, star.x * 9.));
    float shape = exp(-r * r * 1500.) * 5. + exp(-r * 20.) * 1.7 + points * exp(-r * 15.) * 2.4 * smoothstep(.0, .02, r);
    if (!(covered && t < length(flash.xyz - ro) - .01) || r < .010) c += mix(vec3(1., .72, .42), vec3(1., .97, .9), clamp(shape * .5, 0., 1.)) * shape * min(flash.w * .8, 2.2);
  }
  o = vec4(max(c, 0.), 1);
}`;

export const DOWN = `
in vec2 uv; out vec4 o; uniform sampler2D tex; uniform float gain;
void main() {
  vec2 e = 1. / vec2(textureSize(tex, 0));
  vec3 c = texture(tex, uv).rgb * 4.;
  for (int i = 0; i < 4; i++) { vec2 s = vec2(i & 1, i >> 1) * 2. - 1.; c += texture(tex, uv + s * e).rgb * 2. + texture(tex, uv + s * e * vec2(2, 0) * float(1 - (i >> 1)) + s * e * vec2(0, 2) * float(i >> 1)).rgb; }
  o = vec4(c / 16. * gain, 1);
}`;
export const UP = `
in vec2 uv; out vec4 o; uniform sampler2D tex; uniform float gain;
void main() {
  vec2 e = 1. / vec2(textureSize(tex, 0));
  vec3 c = texture(tex, uv).rgb * 4.;
  for (int x = -1; x < 2; x++) for (int y = -1; y < 2; y++) if (x != 0 || y != 0) c += texture(tex, uv + vec2(x, y) * e).rgb * (x == 0 || y == 0 ? 2. : 1.);
  o = vec4(c / 16. * gain, 1);
}`;
/** From light to what a screen can show. The three colours of the sound stay what they are. */
export const SHOW = `
in vec2 uv; out vec4 o; uniform sampler2D tex, bloom; uniform float count;
void main() {
  vec3 c = texture(tex, uv).rgb / count;
  c = c + texture(bloom, uv).rgb * .05;
  vec2 q = uv - .5;
  c *= 1. - .55 * smoothstep(.12, .62, dot(q, q) * 1.35);
  c = mix(c, .62 + .38 * (1. - exp(-(c - .62) / .38)), step(.62, c));
  o = vec4(pow(c, vec3(1. / 2.2)), 1);
}`;
