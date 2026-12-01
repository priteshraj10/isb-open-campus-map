// ISB Open Campus Map viewer.
// Geometry is produced by the Rust engine (crates/campus-core): either baked ahead of time
// into data/<campus>/scene.bin, or built live in the browser by the WebAssembly build.
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';

{
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const reduceMotion = matchMedia('(prefers-reduced-motion: reduce)').matches;

// ------------------------------------------------------------------ renderer
const canvas = $('#c');
const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, powerPreference: 'high-performance', preserveDrawingBuffer: false });
renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
renderer.outputColorSpace = THREE.SRGBColorSpace;
renderer.toneMapping = THREE.ACESFilmicToneMapping;
renderer.toneMappingExposure = 1.0;
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = THREE.PCFSoftShadowMap;
renderer.shadowMap.autoUpdate = false;

const scene = new THREE.Scene();
const camera = new THREE.PerspectiveCamera(40, 1, 3, 14000);
const controls = new OrbitControls(camera, canvas);
controls.enableDamping = true;
controls.dampingFactor = 0.085;
controls.maxPolarAngle = 1.47;
controls.minDistance = 30;
controls.maxDistance = 3800;
controls.screenSpacePanning = false;
controls.zoomToCursor = true;

const hemi = new THREE.HemisphereLight(0xdde9f5, 0x8c7b5c, 1.15);
const sun = new THREE.DirectionalLight(0xfff0d8, 2.8);
sun.castShadow = true;
sun.shadow.mapSize.set(4096, 4096);
sun.shadow.bias = -0.0004;
sun.shadow.normalBias = 0.6;
scene.add(hemi, sun, sun.target);

// Sky dome
const skyU = { top: { value: new THREE.Color() }, horizon: { value: new THREE.Color() } };
const sky = new THREE.Mesh(
  new THREE.SphereGeometry(9000, 32, 16),
  new THREE.ShaderMaterial({
    side: THREE.BackSide, depthWrite: false, fog: false, uniforms: skyU,
    vertexShader: 'varying vec3 vP; void main(){ vP = position; gl_Position = projectionMatrix*modelViewMatrix*vec4(position,1.0); }',
    fragmentShader: 'uniform vec3 top; uniform vec3 horizon; varying vec3 vP; void main(){ float h = clamp(normalize(vP).y*2.2, 0.0, 1.0); gl_FragColor = vec4(mix(horizon, top, pow(h,0.7)),1.0); }',
  })
);
scene.add(sky);
scene.fog = new THREE.Fog(0xcfdde6, 1800, 6500);

let needs = true;
const requestRender = () => { needs = true; };
controls.addEventListener('change', requestRender);

function resize() {
  const w = innerWidth, h = innerHeight;
  renderer.setSize(w, h, false);
  camera.aspect = w / h;
  camera.updateProjectionMatrix();
  requestRender();
}
addEventListener('resize', resize);
resize();

// ------------------------------------------------------------------ materials
const srgbToLinear = new Float32Array(256).map((_, i) => { const c = i / 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; });

const buildingMat = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.86, metalness: 0.0 });
buildingMat.onBeforeCompile = (sh) => {
  sh.vertexShader = sh.vertexShader
    .replace('#include <common>', '#include <common>\nattribute vec2 facade;\nvarying vec2 vFacade;')
    .replace('#include <begin_vertex>', '#include <begin_vertex>\nvFacade = facade * 0.1;');
  sh.fragmentShader = sh.fragmentShader
    .replace('#include <common>', '#include <common>\nvarying vec2 vFacade;')
    .replace('void main() {', 'void main() {\n float gWin = 0.0;')
    .replace('#include <color_fragment>', `#include <color_fragment>
      if (vFacade.y > -1.5) {
        float h = vFacade.y;
        float row = fract(h / 3.5);
        float col = fract(vFacade.x / 3.1);
        gWin = step(0.30, row) * step(row, 0.76) * step(0.16, col) * step(col, 0.84) * step(1.6, h);
        diffuseColor.rgb = mix(diffuseColor.rgb, vec3(0.16, 0.20, 0.25), gWin * 0.82);
        float band = 1.0 - step(0.06, fract(h / 3.5)) * 1.0;
        diffuseColor.rgb *= 1.0 - band * 0.10 * step(1.6, h);
        diffuseColor.rgb *= mix(0.7, 1.0, smoothstep(0.0, 1.4, h));
      }`)
    .replace('#include <roughnessmap_fragment>', '#include <roughnessmap_fragment>\nroughnessFactor = mix(roughnessFactor, 0.22, gWin);');
};
const groundMat = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 1.0, metalness: 0 });
const roadMat = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.95, metalness: 0, polygonOffset: true, polygonOffsetFactor: -1, polygonOffsetUnits: -2 });
const pickMat = new THREE.MeshStandardMaterial({ color: 0xe2733f, emissive: 0xb4532a, emissiveIntensity: 0.35, roughness: 0.7, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -4 });

// ------------------------------------------------------------------ trees
function mergeParts(parts) {
  const pos = [], nrm = [], col = [];
  for (const [geo, color, m] of parts) {
    const g = geo.toNonIndexed();
    g.applyMatrix4(m);
    const c = new THREE.Color(color).convertSRGBToLinear();
    const p = g.attributes.position.array, n = g.attributes.normal.array;
    for (let i = 0; i < p.length; i += 3) { pos.push(p[i], p[i + 1], p[i + 2]); nrm.push(n[i], n[i + 1], n[i + 2]); col.push(c.r, c.g, c.b); }
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  g.setAttribute('normal', new THREE.Float32BufferAttribute(nrm, 3));
  g.setAttribute('color', new THREE.Float32BufferAttribute(col, 3));
  return g;
}
const M = (x, y, z, sx = 1, sy = 1, sz = 1, rx = 0) => new THREE.Matrix4().compose(new THREE.Vector3(x, y, z), new THREE.Quaternion().setFromEuler(new THREE.Euler(rx, 0, 0)), new THREE.Vector3(sx, sy, sz));
const treeGeos = [
  // 0 round canopy (neem / rain tree)
  mergeParts([
    [new THREE.CylinderGeometry(0.22, 0.34, 3.4, 6), '#6b5240', M(0, 1.7, 0)],
    [new THREE.IcosahedronGeometry(2.9, 1), '#6a9a45', M(0, 5.3, 0, 1.05, 0.78, 1.05)],
    [new THREE.IcosahedronGeometry(1.9, 1), '#7aa84f', M(1.0, 6.4, 0.6, 1, 0.8, 1)],
  ]),
  // 1 columnar (ashoka / mast tree)
  mergeParts([
    [new THREE.CylinderGeometry(0.16, 0.24, 2.0, 6), '#5d4838', M(0, 1.0, 0)],
    [new THREE.CylinderGeometry(0.9, 1.6, 8.5, 8), '#4f8040', M(0, 6.2, 0)],
    [new THREE.ConeGeometry(0.9, 1.8, 8), '#4f8040', M(0, 11.3, 0)],
  ]),
  // 2 palm
  mergeParts([
    [new THREE.CylinderGeometry(0.17, 0.26, 7.5, 6), '#8a7458', M(0, 3.75, 0)],
    [new THREE.ConeGeometry(3.4, 1.4, 9, 1, true), '#6f9e45', M(0, 7.4, 0, 1, 1, 1, Math.PI)],
    [new THREE.IcosahedronGeometry(0.7, 0), '#6d5a3a', M(0, 7.6, 0)],
  ]),
];
const treeMat = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.9, side: THREE.DoubleSide });

// ------------------------------------------------------------------ scene loading
const world = new THREE.Group();
scene.add(world);
let S = null; // current campus state

function parseScene(buf) {
  const dv = new DataView(buf);
  const magic = String.fromCharCode(dv.getUint8(0), dv.getUint8(1), dv.getUint8(2), dv.getUint8(3));
  if (magic !== 'ISB1') throw new Error('Not a campus scene file');
  const pad = (o) => (o + 3) & ~3;
  let o = 12;
  const layers = [];
  for (let l = 0; l < 3; l++) {
    const v = dv.getUint32(o, true), i = dv.getUint32(o + 4, true), f = dv.getUint32(o + 8, true);
    o += 12;
    const pos = new Int16Array(buf, o, v * 3); o = pad(o + v * 6);
    const nrm = new Int8Array(buf, o, v * 3); o = pad(o + v * 3);
    const col = new Uint8Array(buf, o, v * 3); o = pad(o + v * 3);
    let uv = null;
    if (f & 1) { uv = new Int16Array(buf, o, v * 2); o = pad(o + v * 4); }
    const idx = new Uint32Array(buf, o, i); o += i * 4;
    layers.push({ pos, nrm, col, uv, idx });
  }
  const no = dv.getUint32(o, true);
  const owners = new Uint16Array(buf, o + 4, no); o = pad(o + 4 + no * 2);
  const nt = dv.getUint32(o, true);
  const trees = new Float32Array(buf, o + 4, nt * 6);
  return { layers, owners, trees };
}

function layerGeometry(L) {
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.BufferAttribute(L.pos, 3));
  g.setAttribute('normal', new THREE.BufferAttribute(L.nrm, 3, true));
  const lin = new Float32Array(L.col.length);
  for (let i = 0; i < lin.length; i++) lin[i] = srgbToLinear[L.col[i]];
  g.setAttribute('color', new THREE.BufferAttribute(lin, 3));
  if (L.uv) g.setAttribute('facade', new THREE.BufferAttribute(L.uv, 2));
  g.setIndex(new THREE.BufferAttribute(L.idx, 1));
  g.computeBoundingSphere();
  g.computeBoundingBox();
  return g;
}

function buildWorld(parsed, meta) {
  for (const c of [...world.children]) { world.remove(c); c.geometry?.dispose(); }
  const [bL, gL, rL] = parsed.layers;
  const dm = (geo, mat, cast, recv) => { const m = new THREE.Mesh(geo, mat); m.scale.setScalar(0.1); m.castShadow = cast; m.receiveShadow = recv; world.add(m); return m; };
  const buildings = dm(layerGeometry(bL), buildingMat, true, true);
  dm(layerGeometry(gL), groundMat, false, true);
  dm(layerGeometry(rL), roadMat, false, true);

  // Building triangle ranges (owners are contiguous per building)
  const ranges = new Map();
  const ow = parsed.owners;
  for (let t = 0; t < ow.length; t++) {
    const r = ranges.get(ow[t]);
    if (r) r[1] = t + 1; else ranges.set(ow[t], [t, t + 1]);
  }

  // Trees: one instanced mesh per kind
  const tr = parsed.trees, n = tr.length / 6;
  const counts = [0, 0, 0];
  for (let i = 0; i < n; i++) counts[tr[i * 6 + 4] | 0]++;
  const inst = treeGeos.map((g, k) => { const m = new THREE.InstancedMesh(g, treeMat, Math.max(1, counts[k])); m.count = counts[k]; m.castShadow = true; m.receiveShadow = true; world.add(m); return m; });
  const fill = [0, 0, 0];
  const mtx = new THREE.Matrix4(), q = new THREE.Quaternion(), e = new THREE.Euler(), c = new THREE.Color();
  for (let i = 0; i < n; i++) {
    const x = tr[i * 6], y = tr[i * 6 + 1], z = tr[i * 6 + 2], s = tr[i * 6 + 3], k = tr[i * 6 + 4] | 0, t = tr[i * 6 + 5];
    e.set(0, (x * 12.9898 + z * 78.233) % 6.283, 0);
    q.setFromEuler(e);
    mtx.compose(new THREE.Vector3(x, y, z), q, new THREE.Vector3(s, s * (0.9 + 0.2 * Math.abs(t)), s));
    const j = fill[k]++;
    inst[k].setMatrixAt(j, mtx);
    c.setRGB(0.92 + t * 0.10, 0.98 + t * 0.06, 0.86 - t * 0.08);
    inst[k].setColorAt(j, c);
  }
  inst.forEach((m) => { m.instanceMatrix.needsUpdate = true; if (m.instanceColor) m.instanceColor.needsUpdate = true; m.computeBoundingSphere(); });

  // Approximate boundary as a dashed line
  if (meta.boundary_approximate && meta.boundary.length) {
    for (const ring of meta.boundary) {
      const pts = ring.concat([ring[0]]).map((p) => new THREE.Vector3(p[0], 0.6, p[1]));
      const line = new THREE.Line(new THREE.BufferGeometry().setFromPoints(pts), new THREE.LineDashedMaterial({ color: 0xb4532a, dashSize: 9, gapSize: 6, fog: true }));
      line.computeLineDistances();
      world.add(line);
    }
  }

  // Highlight mesh shares the building buffers and just changes its draw range
  const hg = new THREE.BufferGeometry();
  for (const k of ['position', 'normal']) hg.setAttribute(k, buildings.geometry.attributes[k]);
  hg.setIndex(buildings.geometry.index);
  hg.setDrawRange(0, 0);
  hg.boundingSphere = buildings.geometry.boundingSphere;
  const hl = new THREE.Mesh(hg, pickMat);
  hl.scale.setScalar(0.1);
  hl.visible = false;
  world.add(hl);

  return { buildings, ranges, hl, trees: n };
}

function frameShadows(bounds) {
  const [x0, z0, x1, z1] = bounds;
  const cx = (x0 + x1) / 2, cz = (z0 + z1) / 2;
  const r = Math.max(x1 - x0, z1 - z0) / 2 + 250;
  const sc = sun.shadow.camera;
  sc.left = -r; sc.right = r; sc.top = r; sc.bottom = -r; sc.near = 10; sc.far = 6000;
  sc.updateProjectionMatrix();
  sun.target.position.set(cx, 0, cz);
  S.center = new THREE.Vector3(cx, 0, cz);
  S.radius = r;
}

// ------------------------------------------------------------------ sun & sky
const SKY = [
  [6, '#2c3e66', '#f0a072', '#ffb27a', 0.35, 0.6],
  [7.5, '#4f79b0', '#f3c9a0', '#ffd3a6', 1.6, 0.85],
  [10, '#5d97d0', '#cfe0ea', '#fff3e2', 2.9, 1.15],
  [15, '#5a93cc', '#d6e3ea', '#fff0dc', 2.8, 1.15],
  [17.5, '#4e75ab', '#f2c79c', '#ffc993', 1.7, 0.85],
  [19, '#27365c', '#e08a6a', '#ff9d6b', 0.3, 0.55],
];
function setTime(t) {
  let a = SKY[0], b = SKY[SKY.length - 1];
  for (let i = 0; i < SKY.length - 1; i++) if (t >= SKY[i][0] && t <= SKY[i + 1][0]) { a = SKY[i]; b = SKY[i + 1]; }
  const k = b[0] === a[0] ? 0 : (t - a[0]) / (b[0] - a[0]);
  const mix = (x, y) => new THREE.Color(x).lerp(new THREE.Color(y), k);
  skyU.top.value.copy(mix(a[1], b[1]));
  skyU.horizon.value.copy(mix(a[2], b[2]));
  scene.fog.color.copy(skyU.horizon.value);
  sun.color.copy(mix(a[3], b[3]));
  sun.intensity = a[4] + (b[4] - a[4]) * k;
  hemi.intensity = a[5] + (b[5] - a[5]) * k;
  // Sun path: rises in the east, sets in the west, peaks a little south (northern tropics/subtropics)
  const lat = S?.cfg?.origin?.[0] ?? 20;
  const f = (t - 6) / 13;
  const elev = Math.max(0.06, Math.sin(Math.PI * f) * ((90 - lat + 8) * Math.PI / 180));
  const az = Math.PI * f; // 0 = east, π = west
  const d = 3000;
  const c = S?.center ?? new THREE.Vector3();
  sun.position.set(c.x + Math.cos(az) * Math.cos(elev) * d, Math.sin(elev) * d, c.z + Math.sin(az) * Math.cos(elev) * d * 0.35 + Math.cos(elev) * d * 0.25);
  renderer.shadowMap.needsUpdate = true;
  const hh = Math.floor(t), mm = Math.round((t - hh) * 60);
  $('#time-label').textContent = `${String(hh).padStart(2, '0')}:${String(mm).padStart(2, '0')}`;
  requestRender();
}

// ------------------------------------------------------------------ camera flights
let flight = null;
function viewPose(v) {
  let T = v.target ? new THREE.Vector3(...v.target) : null;
  if (v.osm) {
    const b = S.meta.buildings.find((x) => x.id === v.osm);
    if (b) T = new THREE.Vector3(b.center[0], b.height * 0.35, b.center[1]);
  }
  if (!T) T = S.center.clone();
  const yaw = (v.yaw ?? -30) * Math.PI / 180, pitch = (v.pitch ?? 40) * Math.PI / 180, d = v.distance ?? 400;
  const P = new THREE.Vector3(T.x + Math.sin(yaw) * Math.cos(pitch) * d, T.y + Math.sin(pitch) * d, T.z + Math.cos(yaw) * Math.cos(pitch) * d);
  return { P, T };
}
function flyTo(pose, ms = 1400) {
  if (reduceMotion) ms = 0;
  flight = { P0: camera.position.clone(), T0: controls.target.clone(), P1: pose.P, T1: pose.T, t0: performance.now(), ms };
  requestRender();
}
function stepFlight(now) {
  if (!flight) return false;
  let k = flight.ms ? Math.min(1, (now - flight.t0) / flight.ms) : 1;
  const e = k < 0.5 ? 4 * k * k * k : 1 - (-2 * k + 2) ** 3 / 2;
  // Arc up a little mid-flight so long hops read as flying, not sliding
  const lift = Math.sin(Math.PI * e) * Math.min(400, flight.P0.distanceTo(flight.P1) * 0.25);
  camera.position.lerpVectors(flight.P0, flight.P1, e).y += lift;
  controls.target.lerpVectors(flight.T0, flight.T1, e);
  if (k >= 1) flight = null;
  return true;
}

// ------------------------------------------------------------------ labels
const inside = (x, z) => S.meta.boundary.some((r) => { let c = false; for (let i = 0, j = r.length - 1; i < r.length; j = i++) { const [xi, zi] = r[i], [xj, zj] = r[j]; if ((zi > z) !== (zj > z) && x < ((xj - xi) * (z - zi)) / (zj - zi) + xi) c = !c; } return c; });
const labelBox = $('#labels');
let labelEls = [];
function setupLabels() {
  labelBox.textContent = '';
  const seen = new Set();
  const list = [];
  for (const l of S.meta.labels) {
    const key = l.name.trim().toLowerCase();
    if (seen.has(key) || l.name.length < 2) continue;
    seen.add(key);
    list.push(l);
    if (list.length >= 90) break;
  }
  for (const l of list) if (inside(l.pos[0], l.pos[2])) l.rank *= 40;
  list.sort((a, b) => b.rank - a.rank);
  labelEls = list.map((l, i) => {
    const el = document.createElement('div');
    el.className = 'lab' + (i < 3 ? ' big' : '');
    el.textContent = l.name;
    labelBox.appendChild(el);
    return { el, p: new THREE.Vector3(...l.pos), w: 0, rank: l.rank };
  });
}
const tmp = new THREE.Vector3();
function placeLabels() {
  const W = innerWidth, H = innerHeight;
  const taken = [];
  const dist = camera.position.distanceTo(controls.target);
  const maxN = W < 600 ? 10 : 22;
  let shown = 0;
  for (const L of labelEls) {
    tmp.copy(L.p).project(camera);
    const x = (tmp.x * 0.5 + 0.5) * W, y = (-tmp.y * 0.5 + 0.5) * H;
    const d = camera.position.distanceTo(L.p);
    const big = L.rank > 20000;
    let ok = tmp.z < 1 && x > 20 && x < W - 20 && y > 30 && y < H - 10 && shown < maxN && d < (big ? 2600 : 900 + 0.2 * dist);
    if (ok) {
      const w = L.w || (L.w = L.el.offsetWidth || 80);
      const r = [x - w / 2 - 4, y - 26, x + w / 2 + 4, y];
      if (taken.some((t) => r[0] < t[2] && r[2] > t[0] && r[1] < t[3] && r[3] > t[1])) ok = false;
      else { taken.push(r); shown++; L.el.style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px) translate(-50%,-100%)`; }
    }
    L.el.style.opacity = ok ? '1' : '0';
  }
}

// ------------------------------------------------------------------ picking & card
const ray = new THREE.Raycaster();
let downAt = null;
canvas.addEventListener('pointerdown', (e) => { downAt = [e.clientX, e.clientY]; stopTour(); });
canvas.addEventListener('pointerup', (e) => {
  if (!downAt || Math.hypot(e.clientX - downAt[0], e.clientY - downAt[1]) > 5 || !S) return;
  const m = new THREE.Vector2((e.clientX / innerWidth) * 2 - 1, -(e.clientY / innerHeight) * 2 + 1);
  ray.setFromCamera(m, camera);
  const hit = ray.intersectObject(S.w.buildings, false)[0];
  if (hit) select(S.parsed.owners[hit.faceIndex]); else select(null);
});
function select(i, fly) {
  const card = $('#card');
  if (i == null || !S.meta.buildings[i]) { S.w.hl.visible = false; card.hidden = true; requestRender(); return; }
  const b = S.meta.buildings[i];
  const r = S.w.ranges.get(i);
  if (r) { S.w.hl.geometry.setDrawRange(r[0] * 3, (r[1] - r[0]) * 3); S.w.hl.visible = true; }
  $('#card-name').textContent = b.name || prettyKind(b.kind);
  const facts = [
    ['Type', prettyKind(b.kind)],
    ['Height', `${b.height.toFixed(0)} m${b.tags?.height ? '' : ' (est.)'}`],
    b.levels ? ['Floors', b.levels] : null,
    ['Footprint', `${Math.round(b.area).toLocaleString()} m²`],
    b.tags?.operator ? ['Operator', b.tags.operator] : null,
  ].filter(Boolean);
  $('#card-facts').innerHTML = facts.map(([k, v]) => `<dt>${esc(k)}</dt><dd>${esc(v)}</dd>`).join('');
  const type = b.id[0] === 'r' ? 'relation' : b.id[0] === 'n' ? 'node' : 'way';
  $('#card-osm').href = `https://www.openstreetmap.org/${type}/${b.id.slice(1)}`;
  card.hidden = false;
  if (fly) flyTo(viewPose({ osm: b.id, distance: Math.max(160, Math.sqrt(b.area) * 3.2 + b.height * 3), pitch: 34, yaw: -35 }));
  requestRender();
}
const prettyKind = (k) => (!k || k === 'yes' ? 'Building' : k.replace(/_/g, ' ').replace(/^./, (c) => c.toUpperCase()));
$('#card-x').addEventListener('click', () => select(null));

// ------------------------------------------------------------------ panel
function renderPlaces(filter = '') {
  const q = filter.trim().toLowerCase();
  const views = S.cfg.views || [];
  let html = '';
  if (!q) {
    html += '<h3>Viewpoints</h3>' + views.map((v, i) => `<button data-view="${i}"><span>${esc(v.name)}</span></button>`).join('');
  }
  const seen = new Set();
  const named = S.meta.buildings
    .map((b, i) => ({ b, i, on: !S.meta.boundary.length || inside(b.center[0], b.center[1]) }))
    .filter(({ b }) => b.name && !seen.has(b.name.toLowerCase()) && seen.add(b.name.toLowerCase()))
    .filter(({ b }) => !q || b.name.toLowerCase().includes(q))
    .sort((a, z) => a.b.name.localeCompare(z.b.name, undefined, { numeric: true }));
  const row = ({ b, i }) => `<button data-b="${i}"><span>${esc(b.name)}</span><small>${b.height.toFixed(0)} m</small></button>`;
  const campus = named.filter((x) => x.on), near = named.filter((x) => !x.on);
  if (campus.length) html += `<h3>${q ? 'On campus' : 'Campus buildings'} (${campus.length})</h3>` + campus.slice(0, 150).map(row).join('');
  if (near.length) html += `<h3>Nearby (${near.length})</h3>` + near.slice(0, 60).map(row).join('');
  if (!named.length && q) html += '<h3>No matches</h3>';
  $('#places').innerHTML = html;
}
$('#places').addEventListener('click', (e) => {
  const btn = e.target.closest('button');
  if (!btn) return;
  stopTour();
  if (btn.dataset.view != null) { select(null); flyTo(viewPose(S.cfg.views[+btn.dataset.view])); }
  else select(+btn.dataset.b, true);
});
$('#q').addEventListener('input', (e) => renderPlaces(e.target.value));

// ------------------------------------------------------------------ tour
let tour = null;
function startTour() {
  const views = S.cfg.views || [];
  if (!views.length) return;
  let i = 0;
  const next = () => { flyTo(viewPose(views[i % views.length]), 2600); i++; };
  next();
  tour = setInterval(next, 7000);
  $('#tour').setAttribute('aria-pressed', 'true');
  $('#tour').textContent = 'Stop tour';
}
function stopTour() {
  if (!tour) return;
  clearInterval(tour);
  tour = null;
  $('#tour').setAttribute('aria-pressed', 'false');
  $('#tour').textContent = 'Play tour';
}
$('#tour').addEventListener('click', () => (tour ? stopTour() : startTour()));
$('#time').addEventListener('input', (e) => setTime(+e.target.value));
$('#about-btn').addEventListener('click', () => $('#about').showModal());

// ------------------------------------------------------------------ campus switching
let campuses = [];
async function fetchWithProgress(url, onP) {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url}: ${res.status}`);
  const total = +res.headers.get('content-length') || 0;
  if (!res.body || !total) return res.arrayBuffer();
  const reader = res.body.getReader();
  const out = new Uint8Array(total);
  let got = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    out.set(value, got);
    got += value.length;
    onP(got / total);
  }
  return out.buffer;
}

// Hosts that can't serve .bin get the same bytes as base64 text (scene.b64.txt).
const SCENE_EXT = window.SCENE_EXT || 'bin';
function decodeScene(buf) {
  if (SCENE_EXT === 'bin') return buf;
  const s = atob(new TextDecoder().decode(buf).trim());
  const out = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
  return out.buffer;
}

async function loadCampus(id, fromBuffers) {
  const cfg = campuses.find((c) => c.id === id) || campuses[0];
  stopTour();
  const loader = $('#loader');
  loader.classList.remove('done');
  $('#loadtxt').textContent = `Opening ${cfg.name}…`;
  $('#bar').style.width = '5%';
  try {
    let buf, meta;
    if (fromBuffers) ({ buf, meta } = fromBuffers);
    else {
      [buf, meta] = await Promise.all([
        fetchWithProgress(`data/${cfg.id}/scene.${SCENE_EXT}`, (p) => ($('#bar').style.width = `${5 + p * 90}%`)).then(decodeScene),
        fetch(`data/${cfg.id}/meta.json`).then((r) => r.json()),
      ]);
    }
    const t0 = performance.now();
    const parsed = parseScene(buf);
    S = { cfg: { ...cfg, ...meta.config, views: cfg.views }, meta, parsed };
    S.w = buildWorld(parsed, meta);
    frameShadows(meta.bounds);
    setTime(+$('#time').value);
    setupLabels();
    renderPlaces($('#q').value);
    select(null);
    for (const c of campuses) {
      const tab = $(`#tab-${c.id}`);
      if (tab) tab.setAttribute('aria-selected', String(c.id === cfg.id));
    }
    $('#place').textContent = `${cfg.place} · ${meta.stats.buildings} buildings · ${S.w.trees.toLocaleString()} trees`;
    const note = $('#note');
    note.hidden = !cfg.note;
    if (cfg.note) note.innerHTML = `${esc(cfg.note)} <a href="https://www.openstreetmap.org/#map=17/${cfg.origin[0]}/${cfg.origin[1]}" target="_blank" rel="noopener">Help map it</a>.`;
    const ov = viewPose((cfg.views || [])[0] || {});
    flyTo(ov, 0);
    stepFlight(performance.now());
    controls.update();
    document.title = `${cfg.name} · ISB Open Campus Map`;
    if (location.hash !== `#${cfg.id}`) history.replaceState(null, '', `#${cfg.id}`);
    console.info(`[campus] ${cfg.name}: GPU upload in ${(performance.now() - t0).toFixed(1)} ms`);
    $('#bar').style.width = '100%';
    requestRender();
    setTimeout(() => loader.classList.add('done'), 120);
  } catch (err) {
    console.error(err);
    $('#loadtxt').textContent = `Couldn't open ${cfg.name}: ${err.message}`;
  }
}
document.querySelectorAll('.seg button').forEach((b) => b.addEventListener('click', () => loadCampus(b.dataset.campus)));
addEventListener('hashchange', () => { const id = location.hash.slice(1); if (campuses.some((c) => c.id === id) && id !== S?.cfg.id) loadCampus(id); });

// ------------------------------------------------------------------ WebAssembly rebuild
let wasm = null;
async function getWasm() {
  if (wasm) return wasm;
  const mod = await import('./pkg/campus_wasm.js');
  await mod.default();
  wasm = mod;
  return wasm;
}
$('#osmfile').addEventListener('change', async (e) => {
  const file = e.target.files[0];
  if (!file || !S) return;
  const msg = $('#rebuild-msg');
  try {
    msg.textContent = 'Loading the Rust engine…';
    const w = await getWasm();
    const text = await file.text();
    const t0 = performance.now();
    const built = w.build_scene(text, JSON.stringify(S.cfg));
    const bytes = built.packed();
    const meta = JSON.parse(built.meta());
    built.free();
    const ms = performance.now() - t0;
    await loadCampus(S.cfg.id, { buf: bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength), meta });
    msg.textContent = `Rebuilt ${meta.stats.buildings} buildings and ${meta.stats.trees.toLocaleString()} trees in ${ms.toFixed(0)} ms with Rust/WebAssembly.`;
  } catch (err) {
    msg.textContent = `Couldn't rebuild: ${err.message || err}. The WebAssembly build is produced by the GitHub Pages workflow.`;
  }
});

// ------------------------------------------------------------------ loop (renders only when something changed)
function loop(now) {
  requestAnimationFrame(loop);
  const flying = stepFlight(now);
  const moved = controls.update();
  if (!(needs || flying || moved)) return;
  needs = false;
  const d = camera.position.distanceTo(controls.target);
  camera.near = Math.max(2, d * 0.02);
  camera.far = Math.max(9000, d * 6);
  camera.updateProjectionMatrix();
  sky.position.copy(camera.position);
  renderer.render(scene, camera);
  placeLabels();
}

(async () => {
  campuses = await fetch('campuses.json').then((r) => r.json());
  const start = campuses.find((c) => c.id === location.hash.slice(1))?.id || campuses[0].id;
  await loadCampus(start);
  requestAnimationFrame(loop);
  window.__campus = { get state() { return S; }, camera, controls, flyTo, viewPose, select, setTime };
})();
}
