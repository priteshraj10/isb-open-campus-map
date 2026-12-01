// Imperative heart of the map, driven by React (components/CampusMap.tsx).
// Owns the engine, world, traffic and overlays; reports state changes through `events`.
import * as THREE from 'three';
import { Engine } from './engine.js';
import { parseScene, fetchWithProgress, decodeScene } from './loader.js';
import { buildWorld } from './world.js';
import { Traffic, busyness } from './traffic.js';
import { Overlay, Minimap, insideBoundary, poiInfo } from './overlay.js';
import { fetchCampusOsm, diffBuildings, describe } from './osmfetch.js';

export { poiInfo };
export const BASE = process.env.NEXT_PUBLIC_BASE_PATH || '';
const V = process.env.NEXT_PUBLIC_DATA_VERSION || '0';

export const prettyKind = (k) => (!k || k === 'yes' ? 'Building' : k === 'landmark' ? 'Landmark' : k.replace(/_/g, ' ').replace(/^./, (c) => c.toUpperCase()));

/** Current time in Hyderabad as fractional hours. */
export const istNow = () => {
  const d = new Date(Date.now() + (330 + new Date().getTimezoneOffset()) * 60000);
  return d.getHours() + d.getMinutes() / 60;
};

export class CampusController {
  /**
   * @param {{canvas: HTMLCanvasElement, labels: HTMLElement, minimap: HTMLCanvasElement}} els
   * @param {Record<string, Function>} events onProgress, onLoaded, onSelect, onMeasure, onToast, onBearing, onTour, onError
   */
  constructor(els, events) {
    this.els = els;
    this.ev = events;
    this.engine = new Engine(els.canvas);
    this.overlay = new Overlay(els.labels, this.engine, (it) => {
      if (it.type === 'label' && it.l.building != null) this.select(it.l.building, true);
      else this.fly({ target: it.l.pos, distance: 220, pitch: 38, yaw: this.engine.view().yaw });
    });
    this.engine.afterRender.add(() => this.overlay.place());
    this.engine.afterRender.add(() => this.S?.minimap?.draw());
    this.engine.afterRender.add(() => this.ev.onBearing?.(this.engine.bearing()));
    this.engine.onUserMove = () => this.stopTour();
    this.S = null;
    this.speed = 1;
    this.selected = null;
    this.measuring = null;
    this.measureLine = null;
    this.tour = null;
    this.ray = new THREE.Raycaster();
    this.ground = new THREE.Plane(new THREE.Vector3(0, 1, 0), 0);
    this._bindPointer();
  }

  // ---------------------------------------------------------------- loading
  async load(cfg, prebuilt) {
    this.stopTour();
    this.ev.onProgress?.(0.05, `Opening ${cfg.name}…`);
    const ext = typeof window !== 'undefined' && window.SCENE_EXT ? window.SCENE_EXT : 'bin';
    let buf, meta;
    if (prebuilt) ({ buf, meta } = prebuilt);
    else {
      [buf, meta] = await Promise.all([
        fetchWithProgress(`${BASE}/data/${cfg.id}/scene.${ext}?v=${V}`, (p) => this.ev.onProgress?.(0.05 + p * 0.85, `Opening ${cfg.name}…`)).then((b) => decodeScene(b, ext)),
        fetch(`${BASE}/data/${cfg.id}/meta.json?v=${V}`).then((r) => r.json()),
      ]);
    }
    const parsed = parseScene(buf);
    const e = this.engine;
    if (this.S) {
      e.scene.remove(this.S.world.group);
      e.scene.remove(this.S.traffic.group);
      this.S.traffic.dispose();
      e.tickers.clear();
    }
    const inside = insideBoundary(meta.boundary);
    const world = buildWorld(parsed, meta);
    e.scene.add(world.group);
    e.frame(meta.bounds);
    const traffic = new Traffic(parsed, meta, inside);
    e.scene.add(traffic.group);
    const S = (this.S = { cfg: { ...meta.config, ...cfg }, meta, parsed, world, traffic, inside });
    e.tickers.add((dt) => traffic.update(dt * this.speed));
    this.setTime(this.time ?? 15.5);
    this.overlay.set(meta, inside);
    this.select(null);
    const fromUrl = this.readUrlView();
    this.fly(fromUrl || this.viewFor(S.cfg.views[0]), 0);
    e.stepFlight(performance.now());
    e.controls.update();
    S.minimap = new Minimap(this.els.minimap, e, world, meta.bounds);
    e.request();
    this.ev.onProgress?.(1, '');
    this.ev.onLoaded?.({
      stats: meta.stats,
      traffic: traffic.counts(),
      views: S.cfg.views,
      places: this.places(),
    });
  }

  /** Buildings and amenities for the side panel. */
  places() {
    const S = this.S;
    const seen = new Set();
    const buildings = S.meta.buildings
      .map((b, i) => ({ i, name: b.name, height: b.height, onCampus: S.inside(b.center[0], b.center[1]) }))
      .filter((b) => b.name && !seen.has(b.name.toLowerCase()) && seen.add(b.name.toLowerCase()))
      .sort((a, z) => a.name.localeCompare(z.name, undefined, { numeric: true }));
    const pois = S.meta.pois.map((p, i) => ({ i, name: p.name || poiInfo(p.kind)[1], kind: poiInfo(p.kind)[1] }));
    return { buildings, pois };
  }

  /** When the currently shown OpenStreetMap data was captured. */
  dataInfo() {
    const m = this.S?.meta;
    return m ? { timestamp: m.osm_timestamp ?? null, buildings: m.stats.buildings, source: this.S.source ?? 'published' } : null;
  }

  /** Load the Rust engine compiled to WebAssembly (built into public/pkg). */
  async wasm() {
    if (!this._wasm) {
      this._wasm = (async () => {
        const w = await import(/* webpackIgnore: true */ `${BASE}/pkg/campus_wasm.js?v=${V}`);
        await w.default();
        return w;
      })().catch((e) => { this._wasm = null; throw new Error(`The in-browser Rust engine isn't available (${e.message || e}).`); });
    }
    return this._wasm;
  }

  /**
   * Rebuild the campus from Overpass JSON with the Rust engine, in this browser.
   * @param {string} text Overpass JSON
   * @param {(msg: string) => void} [status]
   * @param {string} [source] label for where the data came from
   */
  async rebuildFromOsm(text, status = () => {}, source = 'file') {
    const onCampus = (inside) => (b) => !b.modelled && inside(b.center[0], b.center[1]);
    const before = this.S.meta.buildings.filter(onCampus(this.S.inside));
    status('Starting the Rust engine…');
    const w = await this.wasm();
    status('Building 3D geometry in Rust…');
    await new Promise((r) => setTimeout(r, 30)); // let the status paint
    const t0 = performance.now();
    let built;
    try {
      built = w.build_scene(text, JSON.stringify(this.S.meta.config));
    } catch (e) {
      throw new Error(`That file isn't usable OpenStreetMap data: ${e?.message || e}`);
    }
    const bytes = built.packed();
    const meta = JSON.parse(built.meta());
    built.free();
    const ms = performance.now() - t0;
    if (!meta.stats.buildings) throw new Error('No buildings found in that data. Is it an export of the campus area?');
    status('Uploading to the GPU…');
    this.lastOsm = text;
    await this.load(this.S.cfg, { buf: bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength), meta });
    this.S.source = source;
    // Compare buildings on the ISB campus only, so edits elsewhere in the area don't drown the signal.
    const diff = diffBuildings(before, meta.buildings.filter(onCampus(this.S.inside)));
    const pack = (list) => ({ count: list.length, text: describe(list) });
    return { ms, stats: meta.stats, timestamp: meta.osm_timestamp ?? null, diff: { added: pack(diff.added), removed: pack(diff.removed), renamed: pack(diff.renamed) }, bytes: text.length };
  }

  /** Download the latest OpenStreetMap data in the browser and rebuild from it. */
  async refreshFromOsm(status = () => {}, signal) {
    const got = await fetchCampusOsm(this.S.cfg, status, signal);
    status(`Got ${got.elements.toLocaleString()} map features from ${got.endpoint}.`);
    return { ...(await this.rebuildFromOsm(got.text, status, `OpenStreetMap (${got.endpoint})`)), endpoint: got.endpoint };
  }

  /** Go back to the version published with the site. */
  async resetToPublished() {
    this.lastOsm = null;
    await this.load(this.S.cfg);
  }

  /** The OSM data behind the current rebuild, for download. */
  lastOsmBlob() {
    return this.lastOsm ? new Blob([this.lastOsm], { type: 'application/json' }) : null;
  }

  // ---------------------------------------------------------------- camera
  fly(v, ms) { this.engine.flyTo(this.engine.pose(v), ms); }
  viewFor(v) {
    if (v.osm) {
      const b = this.S.meta.buildings.find((x) => x.id === v.osm);
      if (b) return { ...v, target: [b.center[0], b.height * 0.35, b.center[1]] };
    }
    return { ...v, target: v.target || [this.engine.center.x, 0, this.engine.center.z] };
  }
  goView(i) { this.stopTour(); this.select(null); this.fly(this.viewFor(this.S.cfg.views[i])); }
  goPoi(i) { this.stopTour(); const p = this.S.meta.pois[i]; this.select(null); this.fly({ target: p.pos, distance: 200, pitch: 38, yaw: this.engine.view().yaw }); }
  home() { this.fly(this.viewFor(this.S.cfg.views[0]), 1200); }
  zoom(k) { this.engine.orbit(0, 0, k); }
  rotate(deg) { this.engine.orbit(deg); }
  north() { const v = this.engine.view(); this.engine.flyTo(this.engine.pose({ ...v, yaw: 0 }), 600); }
  /** Toggle between 3D and a top-down view; returns true when now top-down. */
  toggleTopDown() {
    const v = this.engine.view();
    const flat = v.pitch > 70;
    this.engine.flyTo(this.engine.pose({ ...v, pitch: flat ? 40 : 82 }), 600);
    return !flat;
  }

  // ---------------------------------------------------------------- time, life, layers
  setTime(t) {
    this.time = t;
    this.engine.setTime(t, this.S?.cfg.origin?.[0] ?? 17.4);
    if (this.S) this.S.traffic.density = busyness(t);
  }
  setLive(on) { this.engine.live = on; this.engine.request(); }
  setSpeed(k) { this.speed = k; }
  setLayers(l) {
    const S = this.S;
    if (!S) return;
    S.world.layers.trees.visible = l.trees;
    S.world.layers.decor.visible = l.decor;
    S.traffic.group.visible = l.traffic;
    this.overlay.show.labels = l.labels;
    this.overlay.show.pois = l.pois;
    this.engine.renderer.shadowMap.needsUpdate = true;
    this.engine.request();
  }

  // ---------------------------------------------------------------- selection & measuring
  _bindPointer() {
    const c = this.els.canvas;
    let down = null;
    c.addEventListener('pointerdown', (e) => { down = [e.clientX, e.clientY]; });
    c.addEventListener('pointerup', (e) => {
      if (!down || Math.hypot(e.clientX - down[0], e.clientY - down[1]) > 5 || !this.S) return;
      const r = c.getBoundingClientRect();
      const m = new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1);
      this.ray.setFromCamera(m, this.engine.camera);
      if (this.measuring) {
        const p = this.ray.ray.intersectPlane(this.ground, new THREE.Vector3());
        if (p) this._measurePoint(p);
        return;
      }
      const hit = this.ray.intersectObject(this.S.world.buildings, false)[0];
      this.select(hit ? this.S.parsed.owners[hit.faceIndex] : null);
    });
  }

  select(i, flyThere = false) {
    const S = this.S;
    this.selected = i;
    if (i == null || !S.meta.buildings[i]) {
      S.world.hl.visible = false;
      this.ev.onSelect?.(null);
      this.engine.request();
      return;
    }
    const b = S.meta.buildings[i];
    const r = S.world.ranges.get(i);
    if (r) { S.world.hl.geometry.setDrawRange(r[0] * 3, (r[1] - r[0]) * 3); S.world.hl.visible = true; }
    const osm = b.id.replace(/-.*$/, '');
    const type = osm[0] === 'r' ? 'relation' : osm[0] === 'n' ? 'node' : 'way';
    this.ev.onSelect?.({
      index: i,
      name: b.name || prettyKind(b.kind),
      facts: [
        ['Type', prettyKind(b.kind)],
        ['Height', `${b.height.toFixed(0)} m${b.mapped ? '' : ' (est.)'}`],
        b.levels ? ['Floors', `${b.levels}${b.mapped ? '' : ' (est.)'}`] : null,
        ['Footprint', `${Math.round(b.area).toLocaleString()} m²`],
        b.tags?.operator ? ['Operator', b.tags.operator] : null,
        ['Where', S.inside(b.center[0], b.center[1]) ? 'On the ISB campus' : 'Outside the campus'],
      ].filter(Boolean),
      note: b.modelled ? 'Modelled by this project to fill the courtyard mapped in OpenStreetMap; its size and height are estimates.' : null,
      osmUrl: `https://www.openstreetmap.org/${type}/${osm.slice(1)}`,
    });
    if (flyThere) {
      this.stopTour();
      this.fly({ target: [b.center[0], b.height * 0.35, b.center[1]], distance: Math.max(160, Math.sqrt(b.area) * 3.2 + b.height * 3), pitch: 34, yaw: this.engine.view().yaw }, 1200);
    }
    this.engine.request();
  }

  setMeasuring(on) {
    this.measuring = on ? [] : null;
    this.els.canvas.classList.toggle('crosshair', on);
    if (!on && this.measureLine) { this.engine.scene.remove(this.measureLine); this.measureLine = null; }
    this.ev.onMeasure?.(on ? 'Click points on the map to measure' : null);
    this.engine.request();
  }
  _measurePoint(p) {
    const pts = this.measuring;
    pts.push(p.setY(0.6));
    if (this.measureLine) { this.engine.scene.remove(this.measureLine); this.measureLine.geometry.dispose(); }
    this.measureLine = new THREE.Line(new THREE.BufferGeometry().setFromPoints(pts), new THREE.LineBasicMaterial({ color: 0xb4532a, depthTest: false }));
    this.measureLine.renderOrder = 10;
    this.engine.scene.add(this.measureLine);
    let d = 0;
    for (let i = 1; i < pts.length; i++) d += pts[i].distanceTo(pts[i - 1]);
    this.ev.onMeasure?.(pts.length < 2 ? 'Click another point' : `${d >= 1000 ? (d / 1000).toFixed(2) + ' km' : Math.round(d) + ' m'} · about ${Math.max(1, Math.round(d / 80))} min walk`);
    this.engine.request();
  }

  // ---------------------------------------------------------------- tour
  startTour() {
    const views = this.S.cfg.views;
    let i = 1;
    const next = () => { this.fly(this.viewFor(views[i % views.length]), 2600); i++; };
    next();
    this.tour = setInterval(next, 7000);
    this.ev.onTour?.(true);
  }
  stopTour() {
    if (!this.tour) return;
    clearInterval(this.tour);
    this.tour = null;
    this.ev.onTour?.(false);
  }

  // ---------------------------------------------------------------- sharing
  shareUrl() {
    const v = this.engine.view();
    const u = new URL(location.href);
    u.search = `?v=${[...v.target.map((n) => n.toFixed(0)), v.distance.toFixed(0), v.yaw.toFixed(0), v.pitch.toFixed(0)].join(',')}`;
    return u.toString();
  }
  readUrlView() {
    const v = new URLSearchParams(location.search).get('v');
    if (!v) return null;
    const [x, y, z, distance, yaw, pitch] = v.split(',').map(Number);
    return [x, y, z, distance, yaw, pitch].every(Number.isFinite) ? { target: [x, y, z], distance, yaw, pitch } : null;
  }
  screenshot() {
    const e = this.engine;
    e.renderer.render(e.scene, e.camera);
    return new Promise((res) => e.canvas.toBlob(res, 'image/png'));
  }

  dispose() {
    this.stopTour();
    this.engine.dispose?.();
  }
}
