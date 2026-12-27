// The drawing machine: flat things in space, seen by a camera with a lens and a shutter.

export const WIDTH = 1280;
export const HEIGHT = 640;
/** Pictures are drawn this much larger, then made smaller, so edges are clean. */
const FINE = 2;
/** How far the lens is from the picture, in pixels. Small is dramatic. */
const FOCAL = 1700;

// ---- Matrices, as columns ----

function multiply(a, b) {
  const out = new Float32Array(16);
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) for (let k = 0; k < 4; k++) out[c * 4 + r] += a[k * 4 + r] * b[c * 4 + k];
  return out;
}
const move = (x, y, z) => new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1]);
const grow = (s) => new Float32Array([s, 0, 0, 0, 0, s, 0, 0, 0, 0, s, 0, 0, 0, 0, 1]);
const turnX = (a) => new Float32Array([1, 0, 0, 0, 0, Math.cos(a), Math.sin(a), 0, 0, -Math.sin(a), Math.cos(a), 0, 0, 0, 0, 1]);
const turnY = (a) => new Float32Array([Math.cos(a), 0, -Math.sin(a), 0, 0, 1, 0, 0, Math.sin(a), 0, Math.cos(a), 0, 0, 0, 0, 1]);
const turnZ = (a) => new Float32Array([Math.cos(a), Math.sin(a), 0, 0, -Math.sin(a), Math.cos(a), 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]);
const DEG = Math.PI / 180;

/**
 * Looks at `x`, `y` so that one unit there is `zoom` pixels. `lens` moves the eye
 * sideways while `focus` stays where it is, which is what blurs everything else.
 */
export function camera({ x, y, zoom, rx = 0, ry = 0, rz = 0, focus = 0 }, lens = [0, 0], shift = [0, 0]) {
  const far = FOCAL / zoom;
  const project = new Float32Array([(2 * FOCAL) / WIDTH, 0, 0, 0, 0, (-2 * FOCAL) / HEIGHT, 0, 0, 0, 0, 0, -1, 0, 0, 0, 0]);
  const slant = move(0, 0, -far);
  slant[8] = lens[0] / far;
  slant[9] = lens[1] / far;
  slant[12] = (-lens[0] * focus) / far;
  slant[13] = (-lens[1] * focus) / far;
  const view = [turnZ(rz * DEG), turnX(rx * DEG), turnY(ry * DEG), move(-x, -y, 0)].reduce(multiply);
  const all = multiply(multiply(project, slant), view);
  // Moves the finished picture by part of a pixel.
  for (let c = 0; c < 4; c++) for (const r of [0, 1]) all[c * 4 + r] += shift[r] * all[c * 4 + 3];
  return all;
}
/** For things that lie on the picture itself, in pixels. */
export function flat(shift = [0, 0]) {
  return new Float32Array([2 / WIDTH, 0, 0, 0, 0, -2 / HEIGHT, 0, 0, 0, 0, 0, 0, -1 + shift[0], 1 + shift[1], 0, 1]);
}
/** Puts a sheet of `w` by `h` at a place, turned and scaled around its middle. */
export function place(view, { x, y, z = 0, w, h, rx = 0, ry = 0, rz = 0, scale = 1 }) {
  let m = multiply(view, move(x + w / 2, y + h / 2, z));
  if (rz) m = multiply(m, turnZ(rz * DEG));
  if (rx) m = multiply(m, turnX(rx * DEG));
  if (ry) m = multiply(m, turnY(ry * DEG));
  if (scale !== 1) m = multiply(m, grow(scale));
  return multiply(m, move(-w / 2, -h / 2, 0));
}

// ---- Programs ----

export const HEAD = '#version 300 es\nprecision highp float;\n';
const SHEET = `${HEAD}
layout(location = 0) in vec2 corner;
uniform mat4 at; uniform vec2 size; uniform float spread;
out vec2 p;
void main() { p = mix(vec2(-spread), size + spread, corner); gl_Position = at * vec4(p, 0, 1); }`;
const BOX = `
float box(vec2 p, vec2 half_, float r) { vec2 q = abs(p) - half_ + r; return length(max(q, 0.)) + min(max(q.x, q.y), 0.) - r; }
float inside(float d) { return clamp(.5 - d / max(fwidth(d), 1e-5), 0., 1.); }`;

const PICTURE = `${HEAD}
in vec2 p; out vec4 o;
uniform sampler2D tex; uniform vec2 size; uniform float alpha, light, round_; uniform vec4 part;
${BOX}
void main() {
  vec4 c = texture(tex, part.xy + p / size * part.zw, -.6);
  o = vec4(c.rgb * light, c.a) * alpha * inside(box(p - size / 2., size / 2., round_));
}`;
const PLATE = `${HEAD}
in vec2 p; out vec4 o;
uniform vec2 size; uniform float round_, soft; uniform vec4 colour;
${BOX}
void main() {
  float d = box(p - size / 2., size / 2., round_);
  float a = soft > 0. ? pow(1. - smoothstep(-soft, soft, d), 1.6) : inside(d);
  o = vec4(colour.rgb, 1) * colour.a * a;
}`;
// Bars stand up straight and are `wide` along their own direction, so they can also line a wall.
const BAR_V = `${HEAD}
layout(location = 0) in vec2 corner;
layout(location = 1) in vec3 middle; layout(location = 2) in vec3 tall; layout(location = 3) in vec4 look;
uniform mat4 at; uniform float wide, up;
out vec2 p; flat out vec3 high; flat out vec2 lit;
void main() {
  high = tall; lit = look.zw;
  float top = max(tall.x, max(tall.y, tall.z)) + wide * .25;
  p = (corner * 2. - 1.) * vec2(wide * .75, top);
  gl_Position = at * vec4(middle + vec3(look.x * p.x, up * p.y, look.y * p.x), 1);
}`;
const BAR_F = `${HEAD}
in vec2 p; flat in vec3 high; flat in vec2 lit; out vec4 o;
uniform float wide;
${BOX}
const vec3 BRIGHT[3] = vec3[3](vec3(255, 92, 56), vec3(255, 192, 74), vec3(134, 220, 242));
const vec3 DIM[3] = vec3[3](vec3(84, 56, 47), vec3(84, 71, 47), vec3(55, 72, 77));
void main() {
  ivec3 order = ivec3(0, 1, 2);
  if (high[order.x] < high[order.y]) order = order.yxz;
  if (high[order.y] < high[order.z]) order = order.xzy;
  if (high[order.x] < high[order.y]) order = order.yxz;
  o = vec4(0);
  for (int i = 0; i < 3; i++) {
    int b = order[i];
    float h = high[b];
    if (i > 0 && h < wide * .3) continue;
    float a = inside(box(p, vec2(wide / 2., h), min(wide / 2., h) * .9));
    o = mix(o, vec4(mix(DIM[b], BRIGHT[b], lit.x) / 255., 1), a);
  }
  o *= lit.y;
}`;
export const WHOLE = `${HEAD}
layout(location = 0) in vec2 corner; out vec2 uv;
void main() { uv = corner; gl_Position = vec4(corner * 2. - 1., 0, 1); }`;
const TO_LIGHT = `${HEAD}
in vec2 uv; out vec4 o; uniform sampler2D tex;
void main() { o = vec4(pow(texture(tex, uv).rgb, vec3(2.2)), 1); }`;
const FINISH = `${HEAD}
in vec2 uv; out vec4 o; uniform sampler2D tex; uniform float count, seed; uniform bool turn;
float noise(vec2 p) { return fract(52.9829189 * fract(dot(p, vec2(.06711056, .00583715)))); }
void main() {
  vec2 at = turn ? vec2(uv.x, 1. - uv.y) : uv;
  vec2 px = .5 / vec2(textureSize(tex, 0));
  vec3 c = (texture(tex, at + px * vec2(1, 1)).rgb + texture(tex, at + px * vec2(-1, 1)).rgb + texture(tex, at + px * vec2(1, -1)).rgb + texture(tex, at - px).rgb) / 4. / count;
  // Half a step of noise hides the steps between neighbouring greys.
  o = vec4(pow(c, vec3(1. / 2.2)) + (noise(gl_FragCoord.xy + seed) - .5) / 255., 1);
}`;

export function machine(canvas) {
  const gl = canvas.getContext('webgl2', { antialias: false, alpha: false, preserveDrawingBuffer: true, powerPreference: 'high-performance' });
  for (const name of ['EXT_color_buffer_float', 'EXT_float_blend', 'OES_texture_float_linear']) if (!gl.getExtension(name)) throw new Error(`No ${name}`);
  const sharp = gl.getExtension('EXT_texture_filter_anisotropic');
  [canvas.width, canvas.height] = [WIDTH, HEIGHT];

  function program(vertex, fragment) {
    const p = gl.createProgram();
    for (const [kind, text] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
      const s = gl.createShader(kind);
      gl.shaderSource(s, text);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
      gl.attachShader(p, s);
    }
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
    const at = {};
    for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) {
      const { name } = gl.getActiveUniform(p, i);
      at[name.replace('[0]', '')] = gl.getUniformLocation(p, name);
    }
    return { p, at };
  }
  function target(width, height, format = gl.RGBA16F, filter = gl.LINEAR) {
    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texStorage2D(gl.TEXTURE_2D, 1, format, width, height);
    for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, filter], [gl.TEXTURE_MAG_FILTER, filter], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
    const buffer = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, buffer);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    return { tex, buffer, width, height };
  }
  function into(where) {
    gl.bindFramebuffer(gl.FRAMEBUFFER, where?.buffer ?? null);
    gl.viewport(0, 0, where?.width ?? WIDTH, where?.height ?? HEIGHT);
  }

  const corners = gl.createBuffer();
  const quad = gl.createVertexArray();
  gl.bindVertexArray(quad);
  gl.bindBuffer(gl.ARRAY_BUFFER, corners);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);

  const many = gl.createVertexArray();
  const each = gl.createBuffer();
  gl.bindVertexArray(many);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
  gl.bindBuffer(gl.ARRAY_BUFFER, each);
  [[1, 3, 0], [2, 3, 12], [3, 4, 24]].forEach(([i, n, from]) => {
    gl.enableVertexAttribArray(i);
    gl.vertexAttribPointer(i, n, gl.FLOAT, false, 40, from);
    gl.vertexAttribDivisor(i, 1);
  });

  const programs = {
    picture: program(SHEET, PICTURE), plate: program(SHEET, PLATE), bars: program(BAR_V, BAR_F), light: program(WHOLE, TO_LIGHT), finish: program(WHOLE, FINISH),
  };
  const layer = target(WIDTH * FINE, HEIGHT * FINE);
  const sum = target(WIDTH * FINE, HEIGHT * FINE, gl.RGBA32F);
  const last = target(WIDTH, HEIGHT, gl.RGBA8, gl.NEAREST);

  const bind = (unit, tex, where) => {
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.uniform1i(where, unit);
  };
  const cover = () => {
    gl.bindVertexArray(quad);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  };

  return {
    gl, program, target, into, bind, cover,

    /** A canvas to draw on that can be put in the picture. `dense` is how many of its pixels make one unit. */
    sheet(w, h, dense = 3) {
      const el = new OffscreenCanvas(Math.round(w * dense), Math.round(h * dense));
      const g = el.getContext('2d');
      const tex = gl.createTexture();
      let known;
      return {
        w, h, tex,
        /** Draws again only if `key` is new. */
        paint(key, draw) {
          if (key === known) return;
          known = key;
          g.setTransform(1, 0, 0, 1, 0, 0);
          g.clearRect(0, 0, el.width, el.height);
          g.setTransform(dense, 0, 0, dense, 0, 0);
          draw(g);
          gl.bindTexture(gl.TEXTURE_2D, tex);
          gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, el);
          gl.generateMipmap(gl.TEXTURE_2D);
          for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
          if (sharp) gl.texParameterf(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, 8);
        },
      };
    },

    picture(tex, at, w, h, { alpha = 1, light = 1, round = 0, part = [0, 0, 1, 1] } = {}) {
      if (alpha <= 0.002) return;
      const { p, at: u } = programs.picture;
      gl.useProgram(p);
      gl.uniformMatrix4fv(u.at, false, at);
      gl.uniform2f(u.size, w, h);
      gl.uniform1f(u.spread, 0);
      gl.uniform1f(u.alpha, alpha);
      gl.uniform1f(u.light, light);
      gl.uniform1f(u.round_, round);
      gl.uniform4fv(u.part, part);
      bind(0, tex, u.tex);
      cover();
    },
    /** A plain rounded shape. With `soft` it is a shadow. */
    plate(at, w, h, colour, { round = 0, soft = 0 } = {}) {
      if (colour[3] <= 0.002) return;
      const { p, at: u } = programs.plate;
      gl.useProgram(p);
      gl.uniformMatrix4fv(u.at, false, at);
      gl.uniform2f(u.size, w, h);
      gl.uniform1f(u.spread, soft + 1);
      gl.uniform1f(u.round_, round);
      gl.uniform1f(u.soft, soft);
      gl.uniform4fv(u.colour, colour);
      cover();
    },
    /** Ten numbers for each bar: where its middle is, three half heights, its direction along x and z, how lit, how solid. */
    bars(at, list, wide, up = 1) {
      if (!list.length) return;
      const { p, at: u } = programs.bars;
      gl.useProgram(p);
      gl.uniformMatrix4fv(u.at, false, at);
      gl.uniform1f(u.wide, wide);
      gl.uniform1f(u.up, up);
      gl.bindVertexArray(many);
      gl.bindBuffer(gl.ARRAY_BUFFER, each);
      gl.bufferData(gl.ARRAY_BUFFER, list instanceof Float32Array ? list : new Float32Array(list), gl.STREAM_DRAW);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, list.length / 10);
    },

    /** One finished picture out of `count` drawn by `draw(i)`. */
    expose(count, background, draw, seed) {
      into(sum);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.enable(gl.BLEND);
      for (let i = 0; i < count; i++) {
        into(layer);
        gl.clearColor(...background(i), 1);
        gl.clear(gl.COLOR_BUFFER_BIT);
        gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
        draw(i);
        into(sum);
        gl.blendFunc(gl.ONE, gl.ONE);
        gl.useProgram(programs.light.p);
        bind(0, layer.tex, programs.light.at.tex);
        cover();
      }
      gl.disable(gl.BLEND);
      gl.useProgram(programs.finish.p);
      bind(0, sum.tex, programs.finish.at.tex);
      gl.uniform1f(programs.finish.at.count, count);
      gl.uniform1f(programs.finish.at.seed, seed);
      for (const [where, turn] of [[last, true], [null, false]]) {
        into(where);
        gl.uniform1i(programs.finish.at.turn, turn ? 1 : 0);
        cover();
      }
    },
    /** The finished picture as bytes, top row first. */
    read() {
      const out = new Uint8Array(WIDTH * HEIGHT * 4);
      into(last);
      gl.readPixels(0, 0, WIDTH, HEIGHT, gl.RGBA, gl.UNSIGNED_BYTE, out);
      return out;
    },
  };
}
