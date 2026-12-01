// Live campus: people, cars and two-wheelers moving along the OSM road and path network.
// Agents random-walk the graph built by the Rust engine (crates/campus-core/src/network.rs),
// keep left like Indian traffic, and thin out at night.
import * as THREE from 'three';
import { mergeParts, M, carGeo } from './world.js';

const MAJOR = 0, MINOR = 1, WALK = 2;
const SHIRTS = ['#2f5d8a', '#c0392b', '#f2f2f2', '#2d6a4f', '#e1a32a', '#6c4f9c', '#1f2a36', '#d97b52', '#8fb3c9', '#b8336a'];
const CARS = ['#f2f2f0', '#f2f2f0', '#c9cbcf', '#c9cbcf', '#8d9196', '#3a3d42', '#8b1f22', '#24426e', '#e7d9b8'];
const BIKES = ['#1d1d1d', '#a3201f', '#1f3f75', '#d9d9d9', '#3f3f3f'];

const personGeo = mergeParts([
  [new THREE.CylinderGeometry(0.17, 0.2, 0.85, 6), '#ffffff', M(0, 1.12, 0)],
  [new THREE.CylinderGeometry(0.11, 0.1, 0.78, 5), '#2b2f36', M(-0.09, 0.39, 0)],
  [new THREE.CylinderGeometry(0.11, 0.1, 0.78, 5), '#2b2f36', M(0.09, 0.39, 0)],
  [new THREE.SphereGeometry(0.13, 8, 6), '#9a6a48', M(0, 1.7, 0)],
]);
const bikeGeo = mergeParts([
  [new THREE.BoxGeometry(0.28, 0.45, 1.6), '#ffffff', M(0, 0.55, 0)],
  [new THREE.CylinderGeometry(0.28, 0.28, 0.1, 10), '#151515', M(0, 0.28, 0.62, 1, 1, 1, 0, 0, Math.PI / 2)],
  [new THREE.CylinderGeometry(0.28, 0.28, 0.1, 10), '#151515', M(0, 0.28, -0.62, 1, 1, 1, 0, 0, Math.PI / 2)],
  [new THREE.CylinderGeometry(0.16, 0.18, 0.6, 6), '#3d5a80', M(0, 1.15, -0.1)],
  [new THREE.SphereGeometry(0.15, 8, 6), '#202020', M(0, 1.58, -0.08)],
]);

/** How busy the campus is at hour `t` (0–24), 0..1. */
export function busyness(t) {
  const peaks = [[8.8, 1.0], [13.2, 0.85], [17.8, 1.0], [20.5, 0.7]];
  let v = 0.08;
  for (const [h, a] of peaks) v += a * Math.exp(-((t - h) ** 2) / 3.2);
  return Math.min(1, v);
}

export class Traffic {
  constructor(parsed, meta, inCampus) {
    this.group = new THREE.Group();
    const N = parsed.nodes, E = parsed.edges;
    this.nodes = N;
    const nn = N.length / 2;
    this.adj = Array.from({ length: nn }, () => []);
    this.edges = [];
    for (let i = 0; i < E.length; i += 3) {
      const a = E[i], b = E[i + 1], cls = E[i + 2] >>> 16, w = (E[i + 2] & 0xffff) / 10;
      const dx = N[b * 2] - N[a * 2], dz = N[b * 2 + 1] - N[a * 2 + 1];
      const len = Math.hypot(dx, dz);
      if (len < 0.2) continue;
      const id = this.edges.length;
      const mid = [(N[a * 2] + N[b * 2]) / 2, (N[a * 2 + 1] + N[b * 2 + 1]) / 2];
      this.edges.push({ a, b, cls, w, len, campus: inCampus(mid[0], mid[1]) });
      this.adj[a].push(id);
      this.adj[b].push(id);
    }
    const pick = (ok, campusBias) => {
      const list = this.edges.map((e, i) => [e, i]).filter(([e]) => ok(e.cls));
      const weights = list.map(([e]) => e.len * (e.campus ? campusBias : 1));
      const total = weights.reduce((a, b) => a + b, 0);
      return () => { let r = Math.random() * total; for (let k = 0; k < list.length; k++) { r -= weights[k]; if (r <= 0) return list[k][1]; } return list[list.length - 1][1]; };
    };
    const roadLen = this.edges.filter((e) => e.cls !== WALK).reduce((a, e) => a + e.len, 0);
    const walkLen = this.edges.reduce((a, e) => a + (e.cls === MAJOR ? 0 : e.len), 0);
    const types = [
      { key: 'people', n: Math.min(600, Math.round(walkLen / 24)), geo: personGeo, colors: SHIRTS, allow: (c) => c !== MAJOR, speed: [1.1, 1.6], start: pick((c) => c !== MAJOR, 8) },
      { key: 'cars', n: Math.min(110, Math.round(roadLen / 220)), geo: carGeo, colors: CARS, allow: (c) => c !== WALK, speed: [6, 11], start: pick((c) => c !== WALK, 1.5) },
      { key: 'bikes', n: Math.min(120, Math.round(roadLen / 240)), geo: bikeGeo, colors: BIKES, allow: (c) => c !== WALK, speed: [5, 9], start: pick((c) => c !== WALK, 1.5) },
    ];
    this.types = [];
    const mat = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.7 });
    const color = new THREE.Color();
    for (const t of types) {
      if (!t.n || !this.edges.some((e) => t.allow(e.cls))) continue;
      const mesh = new THREE.InstancedMesh(t.geo, mat, t.n);
      mesh.frustumCulled = false;
      const agents = [];
      for (let i = 0; i < t.n; i++) {
        const id = t.start();
        const e = this.edges[id];
        agents.push({ edge: id, from: Math.random() < 0.5 ? e.a : e.b, s: Math.random() * e.len, v: t.speed[0] + Math.random() * (t.speed[1] - t.speed[0]), phase: Math.random() * 6.28, lane: Math.random() });
        mesh.setColorAt(i, color.set(t.colors[(i * 7 + 3) % t.colors.length]).convertSRGBToLinear());
      }
      mesh.instanceColor.needsUpdate = true;
      this.group.add(mesh);
      this.types.push({ ...t, mesh, agents });
    }
    this.mtx = new THREE.Matrix4();
    this.q = new THREE.Quaternion();
    this.e = new THREE.Euler();
    this.v = new THREE.Vector3();
    this.s = new THREE.Vector3(1, 1, 1);
    this.density = 1;
    this.update(0);
  }

  counts() {
    return Object.fromEntries(this.types.map((t) => [t.key, t.mesh.count]));
  }

  next(agent, at, allow) {
    const opts = this.adj[at].filter((id) => id !== agent.edge && allow(this.edges[id].cls));
    if (!opts.length) return agent.edge; // dead end: turn back
    // Prefer staying on campus and going straight-ish
    const cur = this.edges[agent.edge];
    const N = this.nodes;
    const other = (e, n) => (e.a === n ? e.b : e.a);
    const prev = other(cur, at);
    const hx = N[at * 2] - N[prev * 2], hz = N[at * 2 + 1] - N[prev * 2 + 1];
    let best = opts[0], bestScore = -1e9;
    for (const id of opts) {
      const e = this.edges[id], o = other(e, at);
      const dx = N[o * 2] - N[at * 2], dz = N[o * 2 + 1] - N[at * 2 + 1];
      const straight = (hx * dx + hz * dz) / (Math.hypot(hx, hz) * Math.hypot(dx, dz) + 1e-6);
      const score = straight * 0.6 + (e.campus ? 0.5 : 0) + Math.random() * 1.4;
      if (score > bestScore) { bestScore = score; best = id; }
    }
    return best;
  }

  update(dt) {
    const N = this.nodes;
    const time = performance.now() / 1000;
    for (const t of this.types) {
      const active = Math.max(1, Math.round(t.agents.length * this.density));
      t.mesh.count = active;
      for (let i = 0; i < active; i++) {
        const a = t.agents[i];
        let e = this.edges[a.edge];
        a.s += a.v * dt;
        let guard = 0;
        while (a.s > e.len && guard++ < 8) {
          a.s -= e.len;
          const at = a.from === e.a ? e.b : e.a;
          a.edge = this.next(a, at, t.allow);
          e = this.edges[a.edge];
          a.from = at;
        }
        const to = a.from === e.a ? e.b : e.a;
        const fx = N[a.from * 2], fz = N[a.from * 2 + 1], tx = N[to * 2], tz = N[to * 2 + 1];
        const k = Math.min(1, a.s / e.len);
        const dx = (tx - fx) / e.len, dz = (tz - fz) / e.len;
        // keep left: offset towards the left-hand side of travel
        let off;
        if (t.key === 'people') off = e.cls === WALK ? (a.lane - 0.5) * Math.min(1.6, e.w * 0.6) : e.w / 2 + 0.7 + a.lane * 0.6;
        else if (t.key === 'cars') off = e.w * 0.25;
        else off = e.w * 0.36 + a.lane * 0.3;
        const x = fx + (tx - fx) * k + dz * off, z = fz + (tz - fz) * k - dx * off;
        let y = e.cls === WALK ? 0.15 : 0.18;
        if (t.key === 'people') y += Math.abs(Math.sin(time * a.v * 4.2 + a.phase)) * 0.05;
        this.q.setFromEuler(this.e.set(0, Math.atan2(dx, dz), t.key === 'people' ? Math.sin(time * a.v * 4.2 + a.phase) * 0.04 : 0));
        this.mtx.compose(this.v.set(x, y, z), this.q, this.s);
        t.mesh.setMatrixAt(i, this.mtx);
      }
      t.mesh.instanceMatrix.needsUpdate = true;
    }
  }

  dispose() {
    for (const t of this.types) t.mesh.dispose();
  }
}
