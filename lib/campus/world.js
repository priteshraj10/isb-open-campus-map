// Turns a parsed scene into three.js objects: merged meshes for buildings, ground and roads,
// instanced trees and scenery, with shaders for windows, night lights, water and ground texture.
import * as THREE from 'three';

export const U = { uTime: { value: 0 }, uNight: { value: 0 } }; // shared shader uniforms

const srgbToLinear = new Float32Array(256).map((_, i) => { const c = i / 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; });

const NOISE = `
float hsh(vec2 p){ return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float vnoise(vec2 p){ vec2 i = floor(p), f = fract(p); f = f*f*(3.0-2.0*f);
  return mix(mix(hsh(i), hsh(i+vec2(1,0)), f.x), mix(hsh(i+vec2(0,1)), hsh(i+vec2(1,1)), f.x), f.y); }`;

// ------------------------------------------------------------------ materials
export const buildingMat = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.86, metalness: 0.0 });
buildingMat.onBeforeCompile = (sh) => {
  Object.assign(sh.uniforms, U);
  sh.vertexShader = sh.vertexShader
    .replace('#include <common>', '#include <common>\nattribute vec2 facade;\nvarying vec2 vFacade;')
    .replace('#include <begin_vertex>', '#include <begin_vertex>\nvFacade = facade * 0.1;');
  sh.fragmentShader = sh.fragmentShader
    .replace('#include <common>', `#include <common>\nvarying vec2 vFacade;\nuniform float uNight;\n${NOISE}`)
    .replace('void main() {', 'void main() {\n float gWin = 0.0; float gLit = 0.0;')
    .replace('#include <color_fragment>', `#include <color_fragment>
      if (vFacade.y > -1.5) {
        float h = vFacade.y;
        vec2 cell = vec2(floor(vFacade.x / 3.1), floor(h / 3.5));
        float row = fract(h / 3.5), col = fract(vFacade.x / 3.1);
        gWin = step(0.30, row) * step(row, 0.76) * step(0.16, col) * step(col, 0.84) * step(1.6, h);
        gLit = gWin * step(0.42, hsh(cell + 17.0));
        diffuseColor.rgb = mix(diffuseColor.rgb, vec3(0.15, 0.19, 0.24), gWin * 0.82);
        diffuseColor.rgb *= 1.0 - (1.0 - step(0.06, row)) * 0.10 * step(1.6, h);
        diffuseColor.rgb *= mix(0.72, 1.0, smoothstep(0.0, 1.4, h));
      }`)
    .replace('#include <roughnessmap_fragment>', '#include <roughnessmap_fragment>\nroughnessFactor = mix(roughnessFactor, 0.2, gWin);')
    .replace('#include <emissivemap_fragment>', '#include <emissivemap_fragment>\ntotalEmissiveRadiance += vec3(1.0, 0.72, 0.38) * gLit * uNight * 1.6;');
};

export const groundMat = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 1.0, metalness: 0 });
groundMat.onBeforeCompile = (sh) => {
  Object.assign(sh.uniforms, U);
  sh.vertexShader = sh.vertexShader
    .replace('#include <common>', '#include <common>\nvarying vec3 vW;')
    .replace('#include <worldpos_vertex>', '#include <worldpos_vertex>\nvW = (modelMatrix * vec4(transformed, 1.0)).xyz;');
  sh.fragmentShader = sh.fragmentShader
    .replace('#include <common>', `#include <common>\nvarying vec3 vW;\nuniform float uTime;\n${NOISE}`)
    .replace('void main() {', 'void main() {\n float gWater = 0.0;')
    .replace('#include <color_fragment>', `#include <color_fragment>
      vec3 c0 = diffuseColor.rgb;
      gWater = step(c0.r + 0.12, c0.b) * step(c0.g, c0.b);
      if (gWater < 0.5) {
        float n = vnoise(vW.xz / 23.0) * 0.6 + vnoise(vW.xz / 5.0) * 0.4;
        float dry = vnoise(vW.xz / 70.0 + 3.1);
        diffuseColor.rgb *= 0.86 + 0.24 * n;
        diffuseColor.rgb = mix(diffuseColor.rgb, diffuseColor.rgb * vec3(1.08, 0.97, 0.86), smoothstep(0.55, 0.8, dry) * 0.6);
      } else {
        float w = vnoise(vW.xz / 6.0 + vec2(uTime * 0.15, uTime * 0.11)) + vnoise(vW.xz / 2.5 - uTime * 0.2) * 0.5;
        diffuseColor.rgb *= 0.88 + 0.22 * w;
      }`)
    .replace('#include <roughnessmap_fragment>', '#include <roughnessmap_fragment>\nroughnessFactor = mix(roughnessFactor, 0.08, gWater);')
    .replace('#include <metalnessmap_fragment>', '#include <metalnessmap_fragment>\nmetalnessFactor = mix(metalnessFactor, 0.15, gWater);');
};

export const roadMat = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.93, metalness: 0, polygonOffset: true, polygonOffsetFactor: -1, polygonOffsetUnits: -2 });
export const pickMat = new THREE.MeshStandardMaterial({ color: 0xe2733f, emissive: 0xb4532a, emissiveIntensity: 0.35, roughness: 0.7, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -4 });

// ------------------------------------------------------------------ small geometry kit
export function mergeParts(parts) {
  const pos = [], nrm = [], col = [];
  for (const [geo, color, m] of parts) {
    const g = geo.index ? geo.toNonIndexed() : geo.clone();
    g.applyMatrix4(m);
    g.computeVertexNormals();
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
export const M = (x, y, z, sx = 1, sy = 1, sz = 1, rx = 0, ry = 0, rz = 0) =>
  new THREE.Matrix4().compose(new THREE.Vector3(x, y, z), new THREE.Quaternion().setFromEuler(new THREE.Euler(rx, ry, rz)), new THREE.Vector3(sx, sy, sz));
const box = (w, h, d) => new THREE.BoxGeometry(w, h, d);
const cyl = (r0, r1, h, s = 6) => new THREE.CylinderGeometry(r0, r1, h, s);

const treeGeos = [
  mergeParts([ // rain tree / neem
    [cyl(0.22, 0.34, 3.4), '#6b5240', M(0, 1.7, 0)],
    [new THREE.IcosahedronGeometry(2.9, 1), '#6a9a45', M(0, 5.3, 0, 1.05, 0.78, 1.05)],
    [new THREE.IcosahedronGeometry(1.9, 1), '#7aa84f', M(1.0, 6.4, 0.6, 1, 0.8, 1)],
  ]),
  mergeParts([ // ashoka
    [cyl(0.16, 0.24, 2.0), '#5d4838', M(0, 1.0, 0)],
    [cyl(0.9, 1.6, 8.5, 8), '#4f8040', M(0, 6.2, 0)],
    [new THREE.ConeGeometry(0.9, 1.8, 8), '#4f8040', M(0, 11.3, 0)],
  ]),
  mergeParts([ // palm
    [cyl(0.17, 0.26, 7.5), '#8a7458', M(0, 3.75, 0)],
    [new THREE.ConeGeometry(3.4, 1.4, 9, 1, true), '#6f9e45', M(0, 7.4, 0, 1, 1, 1, Math.PI)],
    [new THREE.IcosahedronGeometry(0.7, 0), '#6d5a3a', M(0, 7.6, 0)],
  ]),
];
const treeMat = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.9, side: THREE.DoubleSide });

function boulderGeo() {
  const g = new THREE.IcosahedronGeometry(0.5, 1);
  const p = g.attributes.position;
  for (let i = 0; i < p.count; i++) {
    const v = new THREE.Vector3().fromBufferAttribute(p, i);
    const k = 0.82 + 0.3 * Math.abs(Math.sin(v.x * 9.1 + v.y * 5.3 + v.z * 7.7));
    p.setXYZ(i, v.x * k, v.y * k, v.z * k);
  }
  return mergeParts([[g, '#a59d90', M(0, 0, 0)]]);
}

export const carGeo = mergeParts([
  [box(1.75, 0.7, 4.2), '#ffffff', M(0, 0.62, 0)],
  [box(1.55, 0.55, 2.2), '#ffffff', M(0, 1.2, -0.2)],
  [box(1.5, 0.45, 2.1), '#1f2a33', M(0, 1.22, -0.2, 1.03, 0.95, 0.9)],
  [cyl(0.32, 0.32, 1.85, 8), '#1a1a1a', M(0, 0.32, 1.35, 1, 1, 1, 0, 0, Math.PI / 2)],
  [cyl(0.32, 0.32, 1.85, 8), '#1a1a1a', M(0, 0.32, -1.35, 1, 1, 1, 0, 0, Math.PI / 2)],
]);

// Decor kinds match crates/campus-core/src/decor.rs
const DECOR = {
  0: { geo: mergeParts([[cyl(0.07, 0.1, 6.2), '#3d4246', M(0, 3.1, 0)], [box(0.12, 0.08, 1.4), '#3d4246', M(0, 6.15, 0.6)]]), cast: false },
  1: { geo: mergeParts([[box(1.7, 0.08, 0.45), '#8a6a4c', M(0, 0.45, 0)], [box(1.7, 0.4, 0.06), '#8a6a4c', M(0, 0.7, -0.2)], [box(0.08, 0.45, 0.4), '#4a4a4a', M(-0.75, 0.22, 0)], [box(0.08, 0.45, 0.4), '#4a4a4a', M(0.75, 0.22, 0)]]), cast: false },
  2: { geo: mergeParts([[box(1, 0.05, 1), '#6a7fa3', M(0, 0.45, 0, 1, 1, 1, 0.21, 0, 0)], [box(0.05, 0.45, 0.05), '#9aa0a6', M(0, 0.22, 0.35)]]), cast: true, mat: new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.35, metalness: 0.15 }) },
  3: { geo: carGeo, cast: true },
  4: { geo: boulderGeo(), cast: true },
  5: { geo: mergeParts([[box(1, 1, 1), '#b9b6ae', M(0, 0.5, 0)], [cyl(0.3, 0.3, 0.1, 10), '#6b6b6b', M(0, 1.02, 0)]]), cast: true },
};
const CAR_COLORS = ['#f2f2f0', '#f2f2f0', '#c9cbcf', '#c9cbcf', '#8d9196', '#3a3d42', '#8b1f22', '#24426e', '#d8d2c2'];
const decorMat = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.8 });
export const lampHeadMat = new THREE.MeshStandardMaterial({ color: 0xf2efe6, emissive: 0xffc674, emissiveIntensity: 0, roughness: 0.5 });

// ------------------------------------------------------------------ build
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
  return g;
}

export function buildWorld(parsed, meta) {
  const group = new THREE.Group();
  const layers = { trees: new THREE.Group(), decor: new THREE.Group() };
  group.add(layers.trees, layers.decor);
  const [bL, gL, rL] = parsed.layers;
  const dm = (geo, mat, cast, recv) => { const m = new THREE.Mesh(geo, mat); m.scale.setScalar(0.1); m.castShadow = cast; m.receiveShadow = recv; group.add(m); return m; };
  const buildings = dm(layerGeometry(bL), buildingMat, true, true);
  const ground = dm(layerGeometry(gL), groundMat, false, true);
  dm(layerGeometry(rL), roadMat, false, true);

  const ranges = new Map();
  const ow = parsed.owners;
  for (let t = 0; t < ow.length; t++) { const r = ranges.get(ow[t]); if (r) r[1] = t + 1; else ranges.set(ow[t], [t, t + 1]); }

  const mtx = new THREE.Matrix4(), q = new THREE.Quaternion(), e = new THREE.Euler(), c = new THREE.Color(), v = new THREE.Vector3(), s = new THREE.Vector3();

  // Trees
  const tr = parsed.trees, n = tr.length / 6;
  const counts = [0, 0, 0];
  for (let i = 0; i < n; i++) counts[tr[i * 6 + 4] | 0]++;
  const inst = treeGeos.map((g, k) => { const m = new THREE.InstancedMesh(g, treeMat, Math.max(1, counts[k])); m.count = counts[k]; m.castShadow = true; m.receiveShadow = true; layers.trees.add(m); return m; });
  const fill = [0, 0, 0];
  for (let i = 0; i < n; i++) {
    const x = tr[i * 6], y = tr[i * 6 + 1], z = tr[i * 6 + 2], sc = tr[i * 6 + 3], k = tr[i * 6 + 4] | 0, t = tr[i * 6 + 5];
    q.setFromEuler(e.set(0, (x * 12.9898 + z * 78.233) % 6.283, 0));
    mtx.compose(v.set(x, y, z), q, s.set(sc, sc * (0.9 + 0.2 * Math.abs(t)), sc));
    const j = fill[k]++;
    inst[k].setMatrixAt(j, mtx);
    inst[k].setColorAt(j, c.setRGB(0.92 + t * 0.1, 0.98 + t * 0.06, 0.86 - t * 0.08));
  }
  inst.forEach((m) => { m.instanceMatrix.needsUpdate = true; if (m.instanceColor) m.instanceColor.needsUpdate = true; m.computeBoundingSphere(); });

  // Scenery
  const d = parsed.decor, nd = d.length / 8;
  const byKind = {};
  for (let i = 0; i < nd; i++) (byKind[d[i * 8] | 0] ||= []).push(i);
  let lampHeads = null;
  for (const [kind, idxs] of Object.entries(byKind)) {
    const spec = DECOR[kind];
    if (!spec) continue;
    const m = new THREE.InstancedMesh(spec.geo, spec.mat || decorMat, idxs.length);
    m.castShadow = spec.cast; m.receiveShadow = true;
    const heads = +kind === 0 ? new THREE.InstancedMesh(new THREE.BoxGeometry(0.45, 0.16, 0.7), lampHeadMat, idxs.length) : null;
    idxs.forEach((i, j) => {
      const o = i * 8;
      q.setFromEuler(e.set(0, d[o + 4], 0));
      mtx.compose(v.set(d[o + 1], d[o + 2], d[o + 3]), q, s.set(d[o + 5], d[o + 6], d[o + 7]));
      m.setMatrixAt(j, mtx);
      if (+kind === 3) m.setColorAt(j, c.set(CAR_COLORS[(i * 7) % CAR_COLORS.length]).convertSRGBToLinear());
      if (heads) { const hm = new THREE.Matrix4().compose(v.set(d[o + 1], 6.08, d[o + 3]), q, s.set(1, 1, 1)).multiply(new THREE.Matrix4().makeTranslation(0, 0, 1.2)); heads.setMatrixAt(j, hm); }
    });
    m.instanceMatrix.needsUpdate = true;
    if (m.instanceColor) m.instanceColor.needsUpdate = true;
    m.computeBoundingSphere();
    layers.decor.add(m);
    if (heads) { heads.instanceMatrix.needsUpdate = true; heads.computeBoundingSphere(); layers.decor.add(heads); lampHeads = heads; }
  }

  // Approximate boundary (dashed)
  if (meta.boundary_approximate) {
    for (const ring of meta.boundary) {
      const line = new THREE.Line(new THREE.BufferGeometry().setFromPoints(ring.concat([ring[0]]).map((p) => new THREE.Vector3(p[0], 0.6, p[1]))), new THREE.LineDashedMaterial({ color: 0xb4532a, dashSize: 9, gapSize: 6 }));
      line.computeLineDistances();
      group.add(line);
    }
  }

  // Selection highlight shares the building buffers and changes only its draw range
  const hg = new THREE.BufferGeometry();
  for (const k of ['position', 'normal']) hg.setAttribute(k, buildings.geometry.attributes[k]);
  hg.setIndex(buildings.geometry.index);
  hg.setDrawRange(0, 0);
  hg.boundingSphere = buildings.geometry.boundingSphere;
  const hl = new THREE.Mesh(hg, pickMat);
  hl.scale.setScalar(0.1);
  hl.visible = false;
  group.add(hl);

  return { group, buildings, ground, ranges, hl, layers, trees: n, decorCount: nd };
}
