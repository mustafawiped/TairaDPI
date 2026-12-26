export const VERTEX = `#version 300 es
void main() {
  vec2 corner = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
}`;

/**
 * The logo as a glass prism standing in the connection. Units: the prism's side is 1 long and
 * its centroid is the origin; the prism itself is traced exactly, as five planes.
 */
export const FRAGMENT = `#version 300 es
precision highp float;
out vec4 color;

uniform vec2 uCenter;  // the prism's centroid, in pixels from the bottom left
uniform float uSide;   // the prism's side, in pixels
uniform float uTime;
uniform float uPhase;  // how far the packets have moved
uniform float uPower;  // 0 off, 1 on
uniform float uBusy;   // 1 while starting, stopping or measuring
uniform float uWarn;   // 1 while something needs attention
uniform float uStep;   // the method being tried, 1 to 7; 0 for none
uniform float uWave;   // age of the shock wave, in seconds
uniform vec2 uTurn;    // yaw and pitch
uniform float uHover;
uniform vec2 uView;    // the canvas, in pixels
uniform float uRatio;  // pixels per CSS pixel
uniform float uDock;   // 1 while the prism waits in a sheet's header

const vec3 ICE = vec3(0.86, 0.90, 1.0);
const vec3 LILAC = vec3(0.655, 0.537, 1.0);
const vec3 VIOLET = vec3(0.40, 0.20, 1.0);
const vec3 AMBER = vec3(1.0, 0.52, 0.06);
const float INRADIUS = 0.2887;
const float DEPTH = 0.15;
const vec2 ENTRY = vec2(-0.262, -0.02);

float hash(vec2 p) {
  vec3 q = fract(vec3(p.xyx) * 0.1031);
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}

// Distance to the segment a-b, and how far along it (0 to 1) the nearest point lies.
vec2 segment(vec2 p, vec2 a, vec2 b) {
  vec2 ab = b - a;
  float along = clamp(dot(p - a, ab) / dot(ab, ab), 0.0, 1.0);
  return vec2(length(p - a - ab * along), along);
}

// A beam: its core carries the packets (run), the light around it stays even.
float glow(float d, float width, float run) {
  // A small prism keeps its lines: never thinner than about a pixel.
  width = max(width, 1.1 / uSide);
  float core = smoothstep(width, width * 0.25, d);
  return core * run + 0.14 * exp(-d * 30.0) + 0.04 * exp(-d * 8.0);
}

// Packets: short bright runs that travel along a beam.
float packets(float s, float per, float share) {
  float x = fract(s * per - uPhase);
  return smoothstep(0.0, 0.06, x) * smoothstep(share + 0.06, share, x);
}

vec3 rayColor(float i) {
  float k = i / 6.0;
  return k < 0.5 ? mix(ICE, LILAC, k * 2.0) : mix(LILAC, VIOLET, k * 2.0 - 1.0);
}

// Everything in the plane of the connection: the field, the beam and its seven parts.
vec3 plane(vec2 p) {
  // No beam reaches the lower half of the window, where the text is.
  bool lit = p.y > -0.95;
  float r = length(p);
  float front = uWave * 2.6;
  float wave = exp(-pow((r - front) * 7.0, 2.0)) * exp(-uWave * 1.9);
  vec2 bent = p - normalize(p + 1e-4) * wave * 0.10;

  vec3 light = LILAC * wave * 0.22;
  light += VIOLET * (uPower * 0.20 + uBusy * 0.09 + uHover * 0.03) * exp(-r * r * 2.4);
  if (!lit) return light;

  vec2 far = ENTRY + vec2(-0.985, -0.173 * (1.0 - uDock)) * 14.0;
  vec2 beam = segment(p, far, ENTRY);
  float s = distance(far, ENTRY) * beam.y;
  float live = max(uPower, uBusy * 0.8);
  float run = packets(s, 3.2, 0.62);
  vec3 tint = mix(ICE, AMBER, uWarn);
  light += tint * glow(beam.x, 0.0075, mix(1.0, 0.7 + 1.3 * run, live)) * mix(0.26, 1.2, live);

  // Closed: the packets break against the face and scatter back.
  float closed = (1.0 - uPower) * (1.0 - uBusy * 0.6);
  float hit = distance(p, ENTRY);
  float flicker = 0.7 + 0.3 * sin(uTime * 3.0);
  light += tint * closed * flicker * 0.05 * exp(-hit * 14.0);

  // The light between the parts, widest and softest where they leave the glass.
  vec2 fanned = p - vec2(0.20, -0.02);
  float angle = atan(fanned.y, max(fanned.x, 1e-3));
  float spread = smoothstep(-0.42, -0.10, angle) * smoothstep(0.66, 0.38, angle) * step(0.0, fanned.x);
  vec3 veil = mix(VIOLET, mix(LILAC, ICE, 0.35), smoothstep(-0.35, 0.6, angle));
  light += veil * spread * uPower * 0.30 * exp(-length(fanned) * 1.5);

  for (int n = 0; n < 7; n++) {
    float i = float(n);
    float k = i / 6.0 - 0.5;
    vec2 leave = vec2(0.262 + k * k * 0.05, -0.02 - k * 0.17);
    vec2 aim = normalize(vec2(1.0, 0.16 - k * 0.95));
    float tried = uBusy * (1.0 - smoothstep(0.35, 0.65, abs(uStep - 1.0 - i)));
    float failed = uBusy * step(i + 1.5, uStep) * 0.35;
    float open = max(uPower, max(tried, failed));
    if (open < 0.004) continue;
    float reach = mix(failed > tried ? 0.16 : 2.6, 2.6, uPower) * smoothstep(0.0, 1.0, open + 0.3);
    vec2 inner = segment(p, ENTRY, leave);
    vec2 outer = segment(p, leave, leave + aim * reach);
    // One packet in, two out: the runs are shorter and twice as many.
    float split = packets(outer.y * reach + i * 0.021, 6.4, 0.40);
    float fade = exp(-outer.y * reach * 0.55) * smoothstep(1.0, 0.75, outer.y);
    vec3 hue = mix(rayColor(i), ICE, tried * 0.6);
    float strength = open * (1.05 + tried * 0.7);
    light += hue * glow(outer.x, 0.0055, 0.45 + 1.5 * split) * fade * strength;
    light += hue * glow(inner.x, 0.004, 1.0) * strength * 0.34;
  }

  // The field: points that the wave pushes aside and the light picks out.
  vec2 cell = (gl_FragCoord.xy + (bent - p) * uSide) / (20.0 * uRatio);
  float point = length(fract(cell) - 0.5);
  float dot_ = smoothstep(0.075, 0.03, point);
  float twinkle = 0.55 + 0.45 * sin(uTime * 0.8 + hash(floor(cell)) * 40.0);
  float near = dot(light, vec3(0.5)) + wave * 3.0;
  float horizon = smoothstep(0.30, 0.55, gl_FragCoord.y / uView.y);
  vec3 field = mix(vec3(0.42, 0.40, 0.55), AMBER, uWarn * 0.5);
  light += field * dot_ * (0.11 * twinkle + near * 0.9) * horizon * (1.0 - uDock);

  return light;
}

mat3 turn(vec2 a) {
  float cy = cos(a.x), sy = sin(a.x), cp = cos(a.y), sp = sin(a.y);
  return mat3(cy, 0.0, -sy, 0.0, 1.0, 0.0, sy, 0.0, cy)
    * mat3(1.0, 0.0, 0.0, 0.0, cp, sp, 0.0, -sp, cp);
}

vec4 face(int i) {
  if (i == 0) return vec4(0.0, 1.0, 0.0, INRADIUS);
  if (i == 1) return vec4(0.8660, -0.5, 0.0, INRADIUS);
  if (i == 2) return vec4(-0.8660, -0.5, 0.0, INRADIUS);
  return vec4(0.0, 0.0, i == 3 ? 1.0 : -1.0, DEPTH);
}

// Where a ray enters and leaves the prism, with the faces it crosses there.
bool cross_(vec3 o, vec3 d, out float enter, out float leave, out vec3 nIn, out vec3 nOut) {
  enter = -1e3; leave = 1e3; nIn = vec3(0.0); nOut = vec3(0.0);
  for (int i = 0; i < 5; i++) {
    vec4 f = face(i);
    float slope = dot(f.xyz, d), gap = f.w - dot(f.xyz, o);
    if (abs(slope) < 1e-5) { if (gap < 0.0) return false; continue; }
    float t = gap / slope;
    if (slope < 0.0) { if (t > enter) { enter = t; nIn = f.xyz; } }
    else if (t < leave) { leave = t; nOut = f.xyz; }
  }
  return enter < leave && leave > 0.0;
}

// Distance from a point on a face to the nearest edge of that face.
float edge(vec3 q, vec3 n) {
  float d = 1e3;
  for (int i = 0; i < 5; i++) {
    vec4 f = face(i);
    if (dot(f.xyz, n) > 0.99) continue;
    d = min(d, f.w - dot(f.xyz, q));
  }
  return d;
}

// The studio around the glass: two soft boxes and a rim light.
vec3 studio(vec3 d) {
  float top = smoothstep(0.55, 0.95, d.y) * smoothstep(0.9, 0.2, abs(d.x));
  float side = smoothstep(0.90, 0.985, dot(d, normalize(vec3(-0.8, 0.35, 0.5))));
  float rim = smoothstep(0.92, 0.99, dot(d, normalize(vec3(0.85, -0.25, 0.35))));
  vec3 warm = mix(LILAC, AMBER, uWarn);
  return ICE * (top * 0.55 + side * 0.9) + warm * rim * (0.5 + uPower);
}

// The logo's T: distance to its outline, in the logo's own 64-unit drawing.
float letter(vec2 q) {
  const vec2 v[8] = vec2[8](vec2(17, 19), vec2(47, 19), vec2(43, 26), vec2(36, 26),
    vec2(36, 46), vec2(28, 32), vec2(28, 26), vec2(21, 26));
  float d = dot(q - v[0], q - v[0]), side = 1.0;
  for (int i = 0, j = 7; i < 8; j = i, i++) {
    vec2 e = v[j] - v[i], w = q - v[i];
    vec2 b = w - e * clamp(dot(w, e) / dot(e, e), 0.0, 1.0);
    d = min(d, dot(b, b));
    bvec3 c = bvec3(q.y >= v[i].y, q.y < v[j].y, e.x * w.y > e.y * w.x);
    if (all(c) || all(not(c))) side = -side;
  }
  return side * sqrt(d);
}

vec3 through(vec3 q, vec3 d, vec3 n, float ior, mat3 toWorld) {
  vec3 dir = refract(d, n, 1.0 / ior);
  float travelled = 0.0;
  for (int bounce = 0; bounce < 3; bounce++) {
    float a, b; vec3 nA, nB;
    if (!cross_(q - dir * 1e-3, dir, a, b, nA, nB)) break;
    q += dir * b;
    travelled += b;
    vec3 outward = refract(dir, -nB, ior);
    if (dot(outward, outward) > 0.0) { dir = outward; break; }
    dir = reflect(dir, nB);
  }
  vec3 o = toWorld * q, w = toWorld * dir;
  float t = w.z < -0.05 ? (-0.45 - o.z) / w.z : 0.0;
  vec3 seen = plane(o.xy + w.xy * clamp(t, 0.0, 2.0)) * 0.9 + studio(w) * 0.40;
  vec3 stain = mix(vec3(0.75, 0.95, 0.25), vec3(0.3, 1.0, 2.2), uWarn);
  return seen * exp(-stain * travelled * 1.5);
}

// The glass where a ray meets it, and how far its nearest edge is, in pixels.
vec4 shade(vec3 o, vec3 d, float a, float b, vec3 n, vec3 m, mat3 toWorld) {
  float px = 1.0 / uSide;
  vec3 q = o + d * a;
  float facing = clamp(-dot(d, n), 0.0, 1.0);
  float fresnel = 0.04 + 0.96 * pow(1.0 - facing, 5.0);
  vec3 glass = through(q, d, n, 1.45, toWorld);
  vec3 mirror = studio(toWorld * reflect(d, n));
  float lit = max(uPower, uBusy * 0.45);
  vec3 body = mix(vec3(0.020, 0.019, 0.026), VIOLET * 0.085, lit);
  body = mix(body, AMBER * 0.03, uWarn);
  vec3 solid = glass * 0.85 + body + mirror * (fresnel + 0.10);

  // Ground edges catch the light; the far ones show through the glass.
  vec3 line = mix(mix(vec3(0.34, 0.34, 0.40), LILAC * 1.25, lit), AMBER, uWarn * 0.8);
  // On a face seen from the side, a line of the same width on screen is wider on the face.
  float e = edge(q, n) * max(facing, 0.05);
  solid += line * (smoothstep(px * 2.4, px * 0.6, e) * 0.85 + exp(-e * 38.0) * 0.16);
  float far = edge(o + d * b, m);
  solid += line * smoothstep(px * 2.4, px * 0.6, far) * 0.20;

  if (abs(n.z) > 0.5) {
    vec2 drawn = vec2(q.x * sign(n.z) * 56.0 + 32.0, 26.17 - q.y * 56.0);
    float t = letter(drawn);
    float ink = smoothstep(0.7, -0.7, t / (56.0 * px));
    vec3 off = vec3(0.30, 0.30, 0.34) + mirror * 0.25;
    vec3 on = mix(vec3(0.85, 0.78, 1.15), vec3(2.6), uPower) * (0.92 + 0.08 * sin(uTime * 2.0));
    vec3 fill = mix(mix(off, on, lit), AMBER * (1.6 + 0.35 * sin(uTime * 2.4)), uWarn);
    solid = mix(solid, fill, ink * 0.94);
    solid += (1.0 - ink) * LILAC * exp(-max(t, 0.0) * 0.38) * uPower * 0.30;
  }
  return vec4(solid, e * uSide);
}

vec3 tone(vec3 light) {
  return pow(1.0 - exp(-light * 1.35), vec3(0.88));
}

void main() {
  vec2 p = (gl_FragCoord.xy - uCenter) / uSide;
  vec3 shown = vec3(0.0);
  float cover = 0.0;

  if (dot(p, p) < 0.62) {
    mat3 toWorld = turn(uTurn), toLocal = transpose(toWorld);
    vec3 eye = vec3(0.0, 0.0, 4.6), o = toLocal * eye;
    float a, b; vec3 n, m;
    bool inside = cross_(o, toLocal * normalize(vec3(p, 0.0) - eye), a, b, n, m);
    vec4 middle = vec4(0.0);
    if (inside) middle = shade(o, toLocal * normalize(vec3(p, 0.0) - eye), a, b, n, m, toWorld);
    if (inside && middle.w > 3.5) {
      shown = tone(middle.rgb);
      cover = 1.0;
    } else {
      // Four looks into each pixel along an edge keep the lines whole.
      for (int i = 0; i < 4; i++) {
        vec2 sub = (vec2(i & 1, i >> 1) - 0.5) * 0.55 + (i == 0 || i == 3 ? 0.12 : -0.12);
        vec3 d = toLocal * normalize(vec3(p + sub / uSide, 0.0) - eye);
        if (cross_(o, d, a, b, n, m)) {
          shown += tone(shade(o, d, a, b, n, m, toWorld).rgb) * 0.25;
          cover += 0.25;
        }
      }
    }
  }
  if (cover < 1.0) shown += tone(plane(p)) * (1.0 - cover);

  shown += (hash(gl_FragCoord.xy + fract(uTime) * 61.0) - 0.5) / 255.0;
  color = vec4(shown, 1.0);
}`;
