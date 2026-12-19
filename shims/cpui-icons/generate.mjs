#!/usr/bin/env node
// Generates src/data.rs from the Kubai Icons line set at the pinned revision.
//
// Usage:
//   node generate.mjs [path/to/kubai-icons]
//
// Without an argument, reads KUBAI_ICONS_DIR or /tmp/kubai-icons. The checkout
// must contain icons-line/*.json at revision
// bf69105c8856fa7157192b088a6c6410e08fb282. The icon names, categories and
// search keywords come from api.json (cpui-icons 0.4.0), and mapping.json maps
// every cpui-icons name to a Kubai icon or to selected outline layers of one.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const KUBAI_REVISION = 'bf69105c8856fa7157192b088a6c6410e08fb282';
const GRID = 24;
const STROKE_WIDTH = 2;
const MAX_SHAPES = 40;

const api = JSON.parse(fs.readFileSync(path.join(HERE, 'api.json'), 'utf8'));
const mapping = JSON.parse(fs.readFileSync(path.join(HERE, 'mapping.json'), 'utf8'));
const upstreamExtents = JSON.parse(
  fs.readFileSync(path.join(HERE, 'upstream-extents.json'), 'utf8'),
);
const kubaiRoot = process.argv[2] ?? process.env.KUBAI_ICONS_DIR ?? '/tmp/kubai-icons';
const iconsLineDir = path.join(kubaiRoot, 'icons-line');

if (!fs.existsSync(iconsLineDir)) {
  console.error(
    `Kubai icons-line directory not found at ${iconsLineDir}.\n` +
      `Clone https://github.com/kubai087/kubai-icons and check out ${KUBAI_REVISION}.`,
  );
  process.exit(1);
}

if (fs.existsSync(path.join(kubaiRoot, '.git'))) {
  const revision = execFileSync('git', ['-C', kubaiRoot, 'rev-parse', 'HEAD'], {
    encoding: 'utf8',
  }).trim();
  if (revision !== KUBAI_REVISION) {
    console.error(
      `Kubai checkout is at ${revision}; expected ${KUBAI_REVISION}.\n` +
        `Run: git -C ${kubaiRoot} checkout ${KUBAI_REVISION}`,
    );
    process.exit(1);
  }
} else {
  console.warn(`warning: ${kubaiRoot} is not a git checkout; cannot verify the revision`);
}

if (api.length !== 313) throw new Error(`expected 313 API entries, got ${api.length}`);
const apiNames = new Set(api.map(x => x.name));
for (const name of apiNames) {
  if (!(name in mapping)) throw new Error(`mapping.json is missing ${name}`);
}
for (const [name, spec] of Object.entries(mapping)) {
  if (!apiNames.has(name)) throw new Error(`mapping.json has unknown variant ${name}`);
  if (typeof spec === 'string') {
    if (!spec) throw new Error(`mapping.json has an empty Kubai name for ${name}`);
    continue;
  }
  if (!spec || typeof spec !== 'object' || Array.isArray(spec)) {
    throw new Error(`mapping.json: ${name} must be a Kubai name or {kubai, layers}`);
  }
  const extra = Object.keys(spec).filter(key => key !== 'kubai' && key !== 'layers');
  if (extra.length || typeof spec.kubai !== 'string' || !spec.kubai) {
    throw new Error(`mapping.json: ${name} must be {kubai: string, layers: [string, ...]}`);
  }
  if (
    !Array.isArray(spec.layers) ||
    spec.layers.length === 0 ||
    spec.layers.some(layer => typeof layer !== 'string' || !layer)
  ) {
    throw new Error(`mapping.json: ${name} must select one or more outline layers`);
  }
}
for (const name of apiNames) {
  const ext = upstreamExtents[name];
  if (!ext || !(ext.larger > 0)) throw new Error(`upstream-extents.json is missing ${name}`);
}

const iconCache = new Map();
function loadKubaiData(name) {
  if (!iconCache.has(name)) {
    const file = path.join(iconsLineDir, `${name}.json`);
    if (!fs.existsSync(file)) throw new Error(`mapped Kubai icon missing: ${name}`);
    const data = JSON.parse(fs.readFileSync(file, 'utf8'));
    const weight = data.w?.['2'];
    if (!weight || !Array.isArray(weight.o)) throw new Error(`${name} has no stroke-2 outline`);
    iconCache.set(name, data);
  }
  return iconCache.get(name);
}

function loadKubaiIcon(spec, variant) {
  if (typeof spec === 'string') return loadKubaiData(spec);
  const data = loadKubaiData(spec.kubai);
  const outline = data.w['2'].o;
  const wanted = new Set(spec.layers);
  for (const layer of wanted) {
    if (!outline.some(part => part.key === layer)) {
      const available = [...new Set(outline.map(part => part.key))].sort().join(', ');
      throw new Error(
        `${variant}: Kubai icon ${spec.kubai} has no outline layer ${JSON.stringify(layer)} (available: ${available})`,
      );
    }
  }
  return {
    ...data,
    w: {
      ...data.w,
      '2': { ...data.w['2'], o: outline.filter(part => wanted.has(part.key)) },
    },
  };
}

const EPS = 1e-7;
const TAU = Math.PI * 2;
const DEG = 180 / Math.PI;
const RAD = Math.PI / 180;

const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
const add = (a, b) => [a[0] + b[0], a[1] + b[1]];
const sub = (a, b) => [a[0] - b[0], a[1] - b[1]];
const scale = (a, s) => [a[0] * s, a[1] * s];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1];
const cross = (a, b) => a[0] * b[1] - a[1] * b[0];
const norm = a => Math.hypot(a[0], a[1]);
const unit = a => {
  const n = norm(a);
  return n < 1e-12 ? [0, 0] : [a[0] / n, a[1] / n];
};
const mod360 = a => ((a % 360) + 360) % 360;
const angleOf = (p, c) => Math.atan2(p[1] - c[1], p[0] - c[0]);

// --- SVG path parsing -------------------------------------------------------

const NUMBER_RE = /[-+]?(?:\d*\.\d+|\d+\.?)(?:[eE][-+]?\d+)?/y;
const COMMAND_RE = /[A-Za-z]/;
const COMMANDS = new Set('MmLlHhVvCcSsQqTtAaZz');

function tokenizePath(d) {
  const tokens = [];
  let i = 0;
  while (i < d.length) {
    const ch = d[i];
    if (/\s|,/.test(ch)) {
      i++;
      continue;
    }
    if (COMMAND_RE.test(ch)) {
      tokens.push(ch);
      i++;
      continue;
    }
    NUMBER_RE.lastIndex = i;
    const m = NUMBER_RE.exec(d);
    if (!m) throw new Error(`bad path data near ${JSON.stringify(d.slice(i, i + 24))}`);
    tokens.push(m[0]);
    i = NUMBER_RE.lastIndex;
  }
  return tokens;
}

function parsePath(d) {
  const tokens = tokenizePath(d);
  let i = 0;
  let cmd = null;
  let cur = [0, 0];
  let subpathStart = [0, 0];
  let prevCubic = null;
  let prevQuad = null;
  const subpaths = [];
  let sp = null;

  const readNum = () => {
    if (i >= tokens.length || COMMANDS.has(tokens[i])) throw new Error(`missing number in ${d}`);
    const v = Number(tokens[i++]);
    if (!Number.isFinite(v)) throw new Error(`bad number in ${d}`);
    return v;
  };
  const readFlag = () => {
    const v = readNum();
    if (v !== 0 && v !== 1) throw new Error(`bad arc flag ${v} in ${d}`);
    return v === 1;
  };
  const ensureSubpath = () => {
    if (!sp) {
      sp = { start: [cur[0], cur[1]], elements: [], closed: false };
      subpaths.push(sp);
      subpathStart = [cur[0], cur[1]];
    }
  };
  const push = el => {
    ensureSubpath();
    sp.elements.push(el);
  };

  while (i < tokens.length) {
    const token = tokens[i];
    if (COMMAND_RE.test(token)) {
      if (!COMMANDS.has(token)) throw new Error(`unsupported command ${token} in ${d}`);
      cmd = token;
      i++;
    } else if (!cmd) {
      throw new Error(`path data without a command in ${d}`);
    }

    const rel = cmd === cmd.toLowerCase();
    const abs = (x, y) => (rel ? [cur[0] + x, cur[1] + y] : [x, y]);

    switch (cmd) {
      case 'M':
      case 'm': {
        const p = abs(readNum(), readNum());
        cur = p;
        subpathStart = [p[0], p[1]];
        sp = { start: [p[0], p[1]], elements: [], closed: false };
        subpaths.push(sp);
        prevCubic = prevQuad = null;
        cmd = rel ? 'l' : 'L';
        break;
      }
      case 'L':
      case 'l': {
        const p = abs(readNum(), readNum());
        if (dist(cur, p) > EPS) push({ type: 'line', from: cur, to: p });
        cur = p;
        prevCubic = prevQuad = null;
        break;
      }
      case 'H':
      case 'h': {
        const x = readNum();
        const p = [rel ? cur[0] + x : x, cur[1]];
        if (dist(cur, p) > EPS) push({ type: 'line', from: cur, to: p });
        cur = p;
        prevCubic = prevQuad = null;
        break;
      }
      case 'V':
      case 'v': {
        const y = readNum();
        const p = [cur[0], rel ? cur[1] + y : y];
        if (dist(cur, p) > EPS) push({ type: 'line', from: cur, to: p });
        cur = p;
        prevCubic = prevQuad = null;
        break;
      }
      case 'C':
      case 'c': {
        const c1 = abs(readNum(), readNum());
        const c2 = abs(readNum(), readNum());
        const p = abs(readNum(), readNum());
        push({ type: 'cubic', p0: cur, c1, c2, p1: p });
        cur = p;
        prevCubic = c2;
        prevQuad = null;
        break;
      }
      case 'S':
      case 's': {
        const c2 = abs(readNum(), readNum());
        const p = abs(readNum(), readNum());
        const c1 = prevCubic ? [2 * cur[0] - prevCubic[0], 2 * cur[1] - prevCubic[1]] : cur;
        push({ type: 'cubic', p0: cur, c1, c2, p1: p });
        cur = p;
        prevCubic = c2;
        prevQuad = null;
        break;
      }
      case 'Q':
      case 'q': {
        const q = abs(readNum(), readNum());
        const p = abs(readNum(), readNum());
        push({ type: 'quad', p0: cur, q, p1: p });
        cur = p;
        prevQuad = q;
        prevCubic = null;
        break;
      }
      case 'T':
      case 't': {
        const p = abs(readNum(), readNum());
        const q = prevQuad ? [2 * cur[0] - prevQuad[0], 2 * cur[1] - prevQuad[1]] : cur;
        push({ type: 'quad', p0: cur, q, p1: p });
        cur = p;
        prevQuad = q;
        prevCubic = null;
        break;
      }
      case 'A':
      case 'a': {
        const rx = readNum();
        const ry = readNum();
        const rot = readNum();
        const large = readFlag();
        const sweep = readFlag();
        const p = abs(readNum(), readNum());
        if (dist(cur, p) > EPS) {
          push({ type: 'arc', p0: cur, rx, ry, rot, large, sweep, p1: p });
        }
        cur = p;
        prevCubic = prevQuad = null;
        break;
      }
      case 'Z':
      case 'z': {
        ensureSubpath();
        if (dist(cur, subpathStart) > EPS) {
          sp.elements.push({ type: 'line', from: cur, to: subpathStart });
        }
        cur = [subpathStart[0], subpathStart[1]];
        sp.closed = true;
        prevCubic = prevQuad = null;
        cmd = null;
        break;
      }
      default:
        throw new Error(`unhandled command ${cmd}`);
    }
  }
  return subpaths;
}

// Endpoint-to-center conversion from the SVG path specification.
function svgArcToCenter(p0, rxIn, ryIn, rotDeg, large, sweep, p1) {
  let rx = Math.abs(rxIn);
  let ry = Math.abs(ryIn);
  if (rx < EPS || ry < EPS || dist(p0, p1) < EPS) return null;
  const phi = (rotDeg % 360) * RAD;
  const cosPhi = Math.cos(phi);
  const sinPhi = Math.sin(phi);
  const dx = (p0[0] - p1[0]) / 2;
  const dy = (p0[1] - p1[1]) / 2;
  const x1p = cosPhi * dx + sinPhi * dy;
  const y1p = -sinPhi * dx + cosPhi * dy;
  const lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
  if (lambda > 1) {
    const s = Math.sqrt(lambda);
    rx *= s;
    ry *= s;
  }
  const rx2 = rx * rx;
  const ry2 = ry * ry;
  const x1p2 = x1p * x1p;
  const y1p2 = y1p * y1p;
  const num = Math.max(0, rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2);
  const den = rx2 * y1p2 + ry2 * x1p2;
  const coef = (large === sweep ? -1 : 1) * Math.sqrt(den < 1e-20 ? 0 : num / den);
  const cxp = (coef * rx * y1p) / ry;
  const cyp = (-coef * ry * x1p) / rx;
  const cx = cosPhi * cxp - sinPhi * cyp + (p0[0] + p1[0]) / 2;
  const cy = sinPhi * cxp + cosPhi * cyp + (p0[1] + p1[1]) / 2;
  const ux = (x1p - cxp) / rx;
  const uy = (y1p - cyp) / ry;
  const vx = (-x1p - cxp) / rx;
  const vy = (-y1p - cyp) / ry;
  const theta1 = Math.atan2(uy, ux);
  let dtheta = Math.atan2(ux * vy - uy * vx, ux * vx + uy * vy);
  if (!sweep && dtheta > 0) dtheta -= TAU;
  if (sweep && dtheta < 0) dtheta += TAU;
  return { cx, cy, rx, ry, phi, theta1, dtheta };
}

function sampleEllipseArc(a, steps, fromT = 0, toT = 1) {
  const pts = [];
  const c = Math.cos(a.phi);
  const s = Math.sin(a.phi);
  for (let k = 0; k <= steps; k++) {
    const t = fromT + ((toT - fromT) * k) / steps;
    const theta = a.theta1 + a.dtheta * t;
    const x = a.cx + a.rx * Math.cos(theta) * c - a.ry * Math.sin(theta) * s;
    const y = a.cy + a.rx * Math.cos(theta) * s + a.ry * Math.sin(theta) * c;
    pts.push([x, y]);
  }
  return pts;
}

// --- Curve fitting and flattening -------------------------------------------

function cubicAt(c, t) {
  const u = 1 - t;
  const a = u * u * u;
  const b = 3 * u * u * t;
  const d = 3 * u * t * t;
  const e = t * t * t;
  return [
    a * c.p0[0] + b * c.c1[0] + d * c.c2[0] + e * c.p1[0],
    a * c.p0[1] + b * c.c1[1] + d * c.c2[1] + e * c.p1[1],
  ];
}

function cubicToCubic(el) {
  if (el.type === 'cubic') return el;
  const { p0, q, p1 } = el;
  return {
    p0,
    c1: [p0[0] + (2 / 3) * (q[0] - p0[0]), p0[1] + (2 / 3) * (q[1] - p0[1])],
    c2: [p1[0] + (2 / 3) * (q[0] - p1[0]), p1[1] + (2 / 3) * (q[1] - p1[1])],
    p1,
  };
}

function lineDistance(p, a, b) {
  const ab = sub(b, a);
  const len = norm(ab);
  if (len < 1e-12) return dist(p, a);
  return Math.abs(cross(sub(p, a), ab)) / len;
}

// Fits the cubic to a circular arc. Returns null when it is not a good arc.
function fitCubicArc(c, tol) {
  if (dist(c.p0, c.p1) < 1e-4) return null;
  const t0 = sub(c.c1, c.p0);
  const t1 = sub(c.p1, c.c2);
  if (norm(t0) < 1e-8 || norm(t1) < 1e-8) return null;
  const n0 = [-t0[1], t0[0]];
  const n1 = [-t1[1], t1[0]];
  const det = cross(n0, n1);
  if (Math.abs(det) < 1e-6) return null;
  const u = cross(sub(c.p1, c.p0), n1) / det;
  const center = add(c.p0, scale(n0, u));
  if (!Number.isFinite(center[0]) || !Number.isFinite(center[1])) return null;
  const r0 = dist(c.p0, center);
  const r1 = dist(c.p1, center);
  if (r0 < 0.05 || r0 > 200 || Math.abs(r0 - r1) > 0.05) return null;
  const radius = (r0 + r1) / 2;
  if (center[0] < -0.001 || center[0] > GRID + 0.001 || center[1] < -0.001 || center[1] > GRID + 0.001) {
    return null;
  }
  if (radius > GRID * 1.5) return null;

  const samples = 12;
  let worst = 0;
  let prevAngle = null;
  let sweep = 0;
  for (let k = 0; k <= samples; k++) {
    const pt = cubicAt(c, k / samples);
    const d = dist(pt, center);
    worst = Math.max(worst, Math.abs(d - radius));
    const a = angleOf(pt, center);
    if (prevAngle !== null) {
      let diff = a - prevAngle;
      while (diff > Math.PI) diff -= TAU;
      while (diff < -Math.PI) diff += TAU;
      sweep += diff;
    }
    prevAngle = a;
  }
  if (worst > tol) return null;
  const sweepDeg = sweep * DEG;
  if (Math.abs(sweepDeg) < 0.2 || Math.abs(sweepDeg) > 359.5) return null;
  let start;
  if (sweepDeg > 0) {
    start = angleOf(c.p0, center) * DEG;
  } else {
    start = angleOf(c.p1, center) * DEG;
  }
  start = mod360(start);
  return { kind: 'arc', cx: center[0], cy: center[1], r: radius, start, end: start + Math.abs(sweepDeg) };
}

function flattenCubic(c, tol, out, depth = 0) {
  const flat =
    Math.max(lineDistance(c.c1, c.p0, c.p1), lineDistance(c.c2, c.p0, c.p1)) <= tol ||
    (dist(c.p0, c.p1) < 1e-6 && Math.max(dist(c.c1, c.p0), dist(c.c2, c.p0)) <= tol);
  if (flat || depth >= 12) {
    out.push([c.p1[0], c.p1[1]]);
    return;
  }
  const mid = (a, b) => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  const p01 = mid(c.p0, c.c1);
  const p12 = mid(c.c1, c.c2);
  const p23 = mid(c.c2, c.p1);
  const p012 = mid(p01, p12);
  const p123 = mid(p12, p23);
  const center = mid(p012, p123);
  flattenCubic({ p0: c.p0, c1: p01, c2: p012, p1: center }, tol, out, depth + 1);
  flattenCubic({ p0: center, c1: p123, c2: p23, p1: c.p1 }, tol, out, depth + 1);
}

// --- Polyline simplification ------------------------------------------------

function rdpOpen(points, tol) {
  if (points.length <= 2) return points.slice();
  const keep = new Uint8Array(points.length);
  keep[0] = keep[points.length - 1] = 1;
  const stack = [[0, points.length - 1]];
  while (stack.length) {
    const [a, b] = stack.pop();
    let far = -1;
    let farD = tol;
    const pa = points[a];
    const pb = points[b];
    const ab = sub(pb, pa);
    const len = norm(ab);
    for (let i = a + 1; i < b; i++) {
      const p = points[i];
      const d = len < 1e-12 ? dist(p, pa) : Math.abs(cross(sub(p, pa), ab)) / len;
      if (d > farD) {
        farD = d;
        far = i;
      }
    }
    if (far >= 0) {
      keep[far] = 1;
      stack.push([a, far], [far, b]);
    }
  }
  const out = [];
  for (let i = 0; i < points.length; i++) if (keep[i]) out.push(points[i]);
  return out;
}

function simplifyPolyline(points, tol) {
  const dedup = [];
  for (const p of points) {
    if (!dedup.length || dist(dedup[dedup.length - 1], p) > 1e-6) dedup.push([p[0], p[1]]);
  }
  if (dedup.length <= 2) return dedup;
  const closed = dist(dedup[0], dedup[dedup.length - 1]) < 1e-5;
  if (!closed) return rdpOpen(dedup, tol);
  const ring = dedup.slice(0, -1);
  if (ring.length <= 2) return dedup;
  let far = 0;
  let farD = -1;
  for (let i = 1; i < ring.length; i++) {
    const d = dist(ring[0], ring[i]);
    if (d > farD) {
      farD = d;
      far = i;
    }
  }
  const first = rdpOpen(ring.slice(0, far + 1), tol);
  const second = rdpOpen(ring.slice(far).concat([ring[0]]), tol);
  const result = first.concat(second.slice(1));
  if (dist(result[0], result[result.length - 1]) > 1e-6) result.push([result[0][0], result[0][1]]);
  return result;
}

// --- Arc and line merging ---------------------------------------------------

const ANGLE_TOL = 1e-6;

function mergeArcs(arcs) {
  const groups = [];
  const centerTol = 0.02;
  for (const arc of arcs) {
    if (!(arc.end > arc.start)) continue;
    const span = arc.end - arc.start;
    if (span < 0.05) continue;
    let group = groups.find(
      g =>
        Math.hypot(g.cx - arc.cx, g.cy - arc.cy) <= centerTol && Math.abs(g.r - arc.r) <= centerTol,
    );
    if (!group) {
      group = { cx: arc.cx, cy: arc.cy, r: arc.r, items: [], sx: 0, sy: 0, sr: 0, n: 0 };
      groups.push(group);
    }
    group.sx += arc.cx;
    group.sy += arc.cy;
    group.sr += arc.r;
    group.n++;
    group.items.push(arc);
  }

  const out = [];
  for (const group of groups) {
    const cx = group.sx / group.n;
    const cy = group.sy / group.n;
    const radius = group.sr / group.n;
    const pieces = [];
    for (const a of group.items) {
      let s = mod360(a.start);
      let e = s + (a.end - a.start);
      if (e <= 360 + 1e-6) {
        pieces.push([s, Math.min(e, 360)]);
      } else {
        pieces.push([s, 360], [0, e - 360]);
      }
    }
    pieces.sort((a, b) => a[0] - b[0]);
    const merged = [];
    for (const [s, e] of pieces) {
      if (!merged.length || s > merged[merged.length - 1][1] + 0.1) {
        merged.push([s, e]);
      } else {
        merged[merged.length - 1][1] = Math.max(merged[merged.length - 1][1], e);
      }
    }
    if (merged.length > 1) {
      const first = merged[0];
      const last = merged[merged.length - 1];
      if (first[0] <= 0.1 && last[1] >= 360 - 0.1) {
        if (merged.length === 2 && first[1] >= last[0] - 0.1) {
          out.push({ kind: 'circle', cx, cy, r: radius });
          continue;
        }
        merged.pop();
        merged.shift();
        merged.push([last[0], 360 + first[1]]);
      }
    }
    for (const [s, e] of merged) {
      const span = e - s;
      if (span >= 359.9) {
        out.push({ kind: 'circle', cx, cy, r: radius });
      } else if (span > 0.05) {
        const start = mod360(s);
        out.push({ kind: 'arc', cx, cy, r: radius, start, end: start + span });
      }
    }
  }
  return out;
}

function mergeLines(lines) {
  const groups = [];
  const angleTol = 0.002;
  const offsetTol = 0.006;
  for (const line of lines) {
    if (dist(line.from, line.to) < 1e-5) continue;
    let u = unit(sub(line.to, line.from));
    if (u[0] < -1e-9 || (Math.abs(u[0]) <= 1e-9 && u[1] < 0)) u = [-u[0], -u[1]];
    const n = [-u[1], u[0]];
    const offset = dot(line.from, n);
    let group = groups.find(g => {
      const sameDir = Math.abs(cross(g.u, u)) <= angleTol;
      return sameDir && Math.abs(dot(line.from, g.n) - g.offset) <= offsetTol;
    });
    if (!group) {
      group = { u, n, offset, base: line.from, intervals: [] };
      groups.push(group);
    }
    const t0 = dot(sub(line.from, group.base), group.u);
    const t1 = dot(sub(line.to, group.base), group.u);
    group.intervals.push(t0 <= t1 ? [t0, t1] : [t1, t0]);
  }
  const out = [];
  for (const group of groups) {
    group.intervals.sort((a, b) => a[0] - b[0]);
    const merged = [];
    for (const [a, b] of group.intervals) {
      if (b - a < 1e-5) continue;
      if (!merged.length || a > merged[merged.length - 1][1] + 0.006) {
        merged.push([a, b]);
      } else {
        merged[merged.length - 1][1] = Math.max(merged[merged.length - 1][1], b);
      }
    }
    for (const [a, b] of merged) {
      if (b - a < 1e-5) continue;
      out.push({
        kind: 'line',
        from: add(group.base, scale(group.u, a)),
        to: add(group.base, scale(group.u, b)),
      });
    }
  }
  return out;
}

// --- Icon conversion --------------------------------------------------------

function convertIcon(kubaiIcon, opts) {
  const arcs = [];
  const lineChunks = [];
  const { tol, curveArcs, arcTol } = opts;

  for (const pathPart of kubaiIcon.w['2'].o) {
    if (!pathPart.d) continue;
    for (const sp of parsePath(pathPart.d)) {
      let polyline = null;
      const startChunk = pt => {
        if (polyline && polyline.length > 1) lineChunks.push(polyline);
        polyline = pt ? [[pt[0], pt[1]]] : null;
      };
      const append = pt => {
        if (!polyline) polyline = [[pt[0], pt[1]]];
        else {
          const last = polyline[polyline.length - 1];
          if (dist(last, pt) > 1e-7) polyline.push([pt[0], pt[1]]);
        }
      };
      startChunk(sp.start);

      for (const el of sp.elements) {
        if (el.type === 'line') {
          append(el.to);
          continue;
        }
        if (el.type === 'arc') {
          const center = svgArcToCenter(el.p0, el.rx, el.ry, el.rot, el.large, el.sweep, el.p1);
          if (!center) {
            append(el.p1);
            continue;
          }
          const circular = Math.abs(center.rx - center.ry) < 1e-3 && Math.abs(Math.sin(center.phi)) < 1e-3;
          const centerInGrid =
            center.cx >= -1e-9 &&
            center.cx <= GRID + 1e-9 &&
            center.cy >= -1e-9 &&
            center.cy <= GRID + 1e-9;
          if (circular && centerInGrid) {
            const span = Math.abs(center.dtheta) * DEG;
            if (span >= 359.9) {
              startChunk(null);
              arcs.push({ kind: 'circle', cx: center.cx, cy: center.cy, r: (center.rx + center.ry) / 2 });
            } else {
              const radius = (center.rx + center.ry) / 2;
              let startAngle;
              if (center.dtheta > 0) {
                startAngle = angleOf(el.p0, [center.cx, center.cy]) * DEG;
              } else {
                startAngle = angleOf(el.p1, [center.cx, center.cy]) * DEG;
              }
              const start = mod360(startAngle);
              startChunk(null);
              arcs.push({
                kind: 'arc',
                cx: center.cx,
                cy: center.cy,
                r: radius,
                start,
                end: start + span,
              });
            }
            startChunk(el.p1);
          } else {
            const maxR = Math.max(center.rx, center.ry);
            const step = maxR <= tol ? Math.PI / 2 : 2 * Math.acos(Math.max(-1, Math.min(1, 1 - tol / maxR)));
            const steps = Math.max(2, Math.min(64, Math.ceil(Math.abs(center.dtheta) / Math.max(step, 0.05))));
            const pts = sampleEllipseArc(center, steps);
            for (let k = 1; k < pts.length; k++) append(pts[k]);
          }
          continue;
        }
        const cubic = cubicToCubic(el);
        if (curveArcs) {
          const arc = fitCubicArc(cubic, arcTol);
          if (arc) {
            startChunk(null);
            arcs.push(arc);
            startChunk(cubic.p1);
            continue;
          }
        }
        const flat = [cubic.p0];
        flattenCubic(cubic, tol / 2, flat);
        for (let k = 1; k < flat.length; k++) append(flat[k]);
      }
      if (polyline && polyline.length > 1) lineChunks.push(polyline);
    }
  }

  const lines = [];
  for (const chunk of lineChunks) {
    const simplified = simplifyPolyline(chunk, tol);
    for (let i = 1; i < simplified.length; i++) {
      if (dist(simplified[i - 1], simplified[i]) > 1e-5) {
        lines.push({ kind: 'line', from: simplified[i - 1], to: simplified[i] });
      }
    }
  }

  const mergedLines = mergeLines(lines);
  const mergedArcs = mergeArcs(arcs);
  return [...mergedLines, ...mergedArcs];
}

function convertWithBudget(kubaiIcon, name) {
  const configs = [];
  for (const tol of [0.12, 0.18, 0.27, 0.4, 0.6, 0.9]) {
    configs.push({ curveArcs: true, arcTol: 0.06, tol });
  }
  for (const tol of [0.06, 0.09, 0.13, 0.18, 0.25, 0.35, 0.5, 0.7, 1.0, 1.4, 2.0, 3.0]) {
    configs.push({ curveArcs: false, arcTol: 0.06, tol });
  }
  let lastCount = Infinity;
  for (const opts of configs) {
    const shapes = convertIcon(kubaiIcon, opts);
    lastCount = shapes.length;
    if (shapes.length <= MAX_SHAPES) {
      return { shapes, opts };
    }
  }
  throw new Error(`${name}: cannot fit into ${MAX_SHAPES} shapes (last ${lastCount})`);
}

// --- Validation, rounding and Rust output -----------------------------------

const r3 = v => {
  const n = Math.round(v * 1000) / 1000;
  return Object.is(n, -0) ? 0 : n;
};
const r2 = v => {
  const n = Math.round(v * 100) / 100;
  return Object.is(n, -0) ? 0 : n;
};
const clamp3 = v => (Math.abs(v) < 0.0005 ? 0 : v);

function roundAndValidate(shapes, iconName) {
  const out = [];
  for (const s of shapes) {
    if (s.kind === 'line') {
      const from = [r3(clamp3(s.from[0])), r3(clamp3(s.from[1]))];
      const to = [r3(clamp3(s.to[0])), r3(clamp3(s.to[1]))];
      if (dist(from, to) < 0.01) continue;
      for (const p of [from, to]) {
        if (!Number.isFinite(p[0]) || !Number.isFinite(p[1])) throw new Error(`${iconName}: non-finite line`);
        if (p[0] < -0.001 || p[0] > GRID + 0.001 || p[1] < -0.001 || p[1] > GRID + 0.001) {
          throw new Error(`${iconName}: line out of bounds ${JSON.stringify(p)}`);
        }
      }
      out.push({ kind: 'line', from, to });
    } else if (s.kind === 'circle') {
      const cx = r3(clamp3(s.cx));
      const cy = r3(clamp3(s.cy));
      const radius = r3(s.r);
      if (!(radius > 0.01)) continue;
      if (cx - radius < -0.001 || cx + radius > GRID + 0.001 || cy - radius < -0.001 || cy + radius > GRID + 0.001) {
        throw new Error(`${iconName}: circle out of bounds ${JSON.stringify({ cx, cy, radius })}`);
      }
      out.push({ kind: 'circle', cx, cy, r: radius });
    } else if (s.kind === 'arc') {
      const cx = r3(clamp3(s.cx));
      const cy = r3(clamp3(s.cy));
      const radius = r3(s.r);
      const start = r2(mod360(s.start));
      const span = r2(s.end - s.start);
      if (!(radius > 0.01) || !(span > 0.01)) continue;
      if (cx < -0.001 || cx > GRID + 0.001 || cy < -0.001 || cy > GRID + 0.001) {
        throw new Error(`${iconName}: arc center out of bounds ${JSON.stringify({ cx, cy })}`);
      }
      if (endOutOfGrid(cx, cy, radius, start, span)) {
        throw new Error(
          `${iconName}: arc out of bounds ${JSON.stringify({ cx, cy, radius, start, span })}`,
        );
      }
      out.push({ kind: 'arc', cx, cy, r: radius, start, end: start + span });
    }
  }
  if (!out.length) throw new Error(`${iconName}: no shapes`);
  if (out.length > MAX_SHAPES) throw new Error(`${iconName}: ${out.length} shapes exceeds ${MAX_SHAPES}`);
  return out;
}

function endOutOfGrid(cx, cy, radius, start, span) {
  const samples = Math.max(8, Math.ceil(span / 2));
  for (let k = 0; k <= samples; k++) {
    const a = (start + (span * k) / samples) * RAD;
    const x = cx + radius * Math.cos(a);
    const y = cy + radius * Math.sin(a);
    if (x < -0.002 || x > GRID + 0.002 || y < -0.002 || y > GRID + 0.002) return true;
  }
  return false;
}

function inkBounds(shapes) {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  const add = (x, y) => {
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (y < minY) minY = y;
    if (y > maxY) maxY = y;
  };
  for (const shape of shapes) {
    if (shape.kind === 'line') {
      add(shape.from[0], shape.from[1]);
      add(shape.to[0], shape.to[1]);
    } else if (shape.kind === 'circle') {
      add(shape.cx - shape.r, shape.cy - shape.r);
      add(shape.cx + shape.r, shape.cy + shape.r);
    } else {
      const steps = Math.max(8, Math.ceil((shape.end - shape.start) * 4));
      for (let k = 0; k <= steps; k++) {
        const a = (shape.start + ((shape.end - shape.start) * k) / steps) * RAD;
        add(shape.cx + shape.r * Math.cos(a), shape.cy + shape.r * Math.sin(a));
      }
    }
  }
  const width = maxX - minX;
  const height = maxY - minY;
  return {
    minX,
    minY,
    maxX,
    maxY,
    centerX: (minX + maxX) / 2,
    centerY: (minY + maxY) / 2,
    larger: Math.max(width, height),
  };
}

function normalizeShapes(shapes, upstream) {
  const bounds = inkBounds(shapes);
  if (!(bounds.larger > 1e-6)) throw new Error('icon has no ink extent');
  const factor = upstream.larger / bounds.larger;
  const upstreamCenterX = (upstream.min[0] + upstream.max[0]) / 2;
  const upstreamCenterY = (upstream.min[1] + upstream.max[1]) / 2;
  const point = p => [
    (p[0] - bounds.centerX) * factor + upstreamCenterX,
    (p[1] - bounds.centerY) * factor + upstreamCenterY,
  ];
  return shapes.map(shape => {
    if (shape.kind === 'line') {
      return { kind: 'line', from: point(shape.from), to: point(shape.to) };
    }
    const center = point([shape.cx, shape.cy]);
    if (shape.kind === 'circle') {
      return { kind: 'circle', cx: center[0], cy: center[1], r: shape.r * factor };
    }
    return {
      kind: 'arc',
      cx: center[0],
      cy: center[1],
      r: shape.r * factor,
      start: shape.start,
      end: shape.end,
    };
  });
}

function fmt(v) {
  const n = Number(v.toFixed(3));
  const s = Number.isInteger(n) ? `${n}.0` : String(n);
  return s;
}

function shapeLiteral(s) {
  if (s.kind === 'line') {
    return `Shape::Line { from: (${fmt(s.from[0])}, ${fmt(s.from[1])}), to: (${fmt(s.to[0])}, ${fmt(s.to[1])}) }`;
  }
  if (s.kind === 'circle') {
    return `Shape::Circle { center: (${fmt(s.cx)}, ${fmt(s.cy)}), radius: ${fmt(s.r)} }`;
  }
  return `Shape::Arc { center: (${fmt(s.cx)}, ${fmt(s.cy)}), radius: ${fmt(s.r)}, start: ${fmt(s.start)}, end: ${fmt(s.end)} }`;
}

const results = new Map();
let maxShapes = 0;
let maxShapesVariant = '';
let mappedCount = 0;
const failures = [];
const unnormalized = [];

for (const { name } of api) {
  const spec = mapping[name];
  const kubaiName = typeof spec === 'string' ? spec : `${spec.kubai}[${spec.layers.join(',')}]`;
  let kubai;
  try {
    kubai = loadKubaiIcon(spec, name);
  } catch (err) {
    failures.push(err);
    continue;
  }
  let shapes;
  let opts;
  try {
    ({ shapes, opts } = convertWithBudget(kubai, name));
    let rounded;
    try {
      const normalized = normalizeShapes(shapes, upstreamExtents[name]);
      rounded = roundAndValidate(normalized, name);
    } catch (normalizeError) {
      rounded = roundAndValidate(shapes, name);
      unnormalized.push(`${name} (${normalizeError.message})`);
    }
    if (rounded.length > MAX_SHAPES) throw new Error(`${name}: ${rounded.length} shapes after rounding`);
    results.set(name, { shapes: rounded, kubaiName, opts });
    mappedCount++;
    if (rounded.length > maxShapes) {
      maxShapes = rounded.length;
      maxShapesVariant = `${name} (${kubaiName})`;
    }
  } catch (err) {
    failures.push(err);
  }
}

if (failures.length) {
  for (const err of failures) console.error(String(err.message ?? err));
  process.exit(1);
}

// --- Emit Rust --------------------------------------------------------------

const lines = [];
lines.push('// Generated by generate.mjs from Kubai Icons at');
lines.push(`// ${KUBAI_REVISION}. Do not edit by hand.`);
lines.push('//');
lines.push('// Icon metadata (names, categories, keywords) comes from cpui-icons 0.4.0,');
lines.push('// Apache-2.0. Icon geometry comes from Kubai Icons line icons, MIT.');
lines.push('');
lines.push('use crate::{Category, Shape, Shapes};');
lines.push('');
lines.push('#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]');
lines.push('#[non_exhaustive]');
lines.push('pub enum IconName {');
for (const item of api) {
  lines.push(`    /// ${item.doc}`);
  lines.push(`    ${item.name},`);
}
lines.push('}');
lines.push('');
lines.push('impl IconName {');
lines.push('    /// All icons, in alphabetical order of their names.');
lines.push("    pub const ALL: &'static [IconName] = &[");
for (const item of api) lines.push(`        IconName::${item.name},`);
lines.push('    ];');
lines.push('');
lines.push("    /// The icon's name, as written in code.");
lines.push("    pub const fn name(self) -> &'static str {");
lines.push('        match self {');
for (const item of api) lines.push(`            IconName::${item.name} => ${JSON.stringify(item.name)},`);
lines.push('        }');
lines.push('    }');
lines.push('');
lines.push('    /// The category the icon belongs to.');
lines.push('    pub const fn category(self) -> Category {');
lines.push('        match self {');
for (const item of api) lines.push(`            IconName::${item.name} => Category::${item.category},`);
lines.push('        }');
lines.push('    }');
lines.push('');
lines.push('    /// English words that describe the icon, for search.');
lines.push("    pub const fn keywords(self) -> &'static [&'static str] {");
lines.push('        match self {');
for (const item of api) {
  const kws = item.keywords.map(k => JSON.stringify(k)).join(', ');
  lines.push(`            IconName::${item.name} => &[${kws}],`);
}
lines.push('        }');
lines.push('    }');
lines.push('');
lines.push("    /// The icon's strokes.");
lines.push('    pub fn shapes(self) -> Shapes {');
lines.push('        Shapes(SHAPES[self as usize])');
lines.push('    }');
lines.push('}');
lines.push('');
lines.push('static SHAPES: &[&[Shape]] = &[');
for (const { name } of api) {
  const { shapes } = results.get(name);
  lines.push(`    &[ // ${name}`);
  for (const s of shapes) lines.push(`        ${shapeLiteral(s)},`);
  lines.push('    ],');
}
lines.push('];');
lines.push('');

fs.writeFileSync(path.join(HERE, 'src', 'data.rs'), lines.join('\n') + '\n');

const worst = [...results.entries()]
  .sort((a, b) => b[1].shapes.length - a[1].shapes.length)
  .slice(0, 10)
  .map(([name, r]) => `${name} (${r.kubaiName}): ${r.shapes.length} shapes tol=${r.opts.tol} arcs=${r.opts.curveArcs}`)
  .join('\n');
console.log(`Generated src/data.rs for ${mappedCount} icons.`);
console.log(`Largest icons (max shape payload is ${MAX_SHAPES}):\n${worst}`);
console.log(`Worst: ${maxShapes} shapes, ${maxShapesVariant}`);
if (unnormalized.length) {
  console.log(`Left unnormalized (${unnormalized.length}): ${unnormalized.join(', ')}`);
} else {
  console.log(`All ${mappedCount} icons normalized to upstream ink extents.`);
}

