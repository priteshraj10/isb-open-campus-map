// HTML overlays projected from 3D: place labels and point-of-interest pins, plus a minimap.
import * as THREE from 'three';

const POI = {
  atm: ['₹', 'ATM'], pharmacy: ['+', 'Pharmacy'], parking: ['P', 'Parking'], bicycle_parking: ['B', 'Bicycle parking'],
  bus_station: ['Bus', 'Bus bay'], cafe: ['C', 'Café'], restaurant: ['R', 'Restaurant'], fast_food: ['R', 'Food'],
  fuel: ['F', 'Fuel'], fountain: ['~', 'Fountain'], bank: ['₹', 'Bank'], hospital: ['H', 'Hospital'], clinic: ['H', 'Clinic'],
  library: ['L', 'Library'], conference_centre: ['C', 'Conference centre'], swimming_pool: ['~', 'Swimming pool'],
  tennis: ['T', 'Tennis court'], basketball: ['B', 'Basketball court'], cricket: ['C', 'Cricket ground'], pitch: ['S', 'Sports ground'],
};
export const poiInfo = (k) => POI[k] || ['•', k.replace(/_/g, ' ')];

export function insideBoundary(boundary) {
  return (x, z) => !boundary.length || boundary.some((r) => {
    let c = false;
    for (let i = 0, j = r.length - 1; i < r.length; j = i++) {
      const [xi, zi] = r[i], [xj, zj] = r[j];
      if ((zi > z) !== (zj > z) && x < ((xj - xi) * (z - zi)) / (zj - zi) + xi) c = !c;
    }
    return c;
  });
}

export class Overlay {
  constructor(box, engine, onPick) {
    this.box = box;
    this.engine = engine;
    this.items = [];
    this.show = { labels: true, pois: true };
    box.addEventListener('click', (e) => { const el = e.target.closest('[data-i]'); if (el) onPick(this.items[+el.dataset.i]); });
  }

  set(meta, inside) {
    this.box.textContent = '';
    const seen = new Set();
    const labels = [];
    for (const l of meta.labels) {
      const key = l.name.trim().toLowerCase();
      if (seen.has(key) || l.name.length < 2) continue;
      seen.add(key);
      labels.push({ ...l, rank: l.rank * (inside(l.pos[0], l.pos[2]) ? 40 : 1) });
    }
    labels.sort((a, b) => b.rank - a.rank);
    const items = labels.slice(0, 100).map((l, i) => ({ type: 'label', l, big: i < 3 }));
    for (const p of meta.pois) items.push({ type: 'poi', l: p });
    this.items = items.map((it, i) => {
      const el = document.createElement('button');
      el.dataset.i = i;
      el.tabIndex = -1;
      if (it.type === 'label') {
        el.className = 'lab' + (it.big ? ' big' : '');
        el.textContent = it.l.name;
      } else {
        const [g, name] = poiInfo(it.l.kind);
        el.className = 'pin';
        el.title = it.l.name || name;
        el.innerHTML = `<b></b><span></span>`;
        el.querySelector('b').textContent = g;
        el.querySelector('span').textContent = it.l.name || name;
      }
      this.box.appendChild(el);
      return { ...it, el, p: new THREE.Vector3(...it.l.pos), w: 0 };
    });
  }

  place() {
    const W = innerWidth, H = innerHeight, cam = this.engine.camera;
    const dist = cam.position.distanceTo(this.engine.controls.target);
    const taken = [];
    const maxLabels = W < 600 ? 9 : 22;
    let shown = 0;
    const v = new THREE.Vector3();
    for (const it of this.items) {
      const on = it.type === 'poi' ? this.show.pois : this.show.labels;
      v.copy(it.p).project(cam);
      const x = (v.x * 0.5 + 0.5) * W, y = (-v.y * 0.5 + 0.5) * H;
      const d = cam.position.distanceTo(it.p);
      let ok = on && v.z < 1 && x > 10 && x < W - 10 && y > 20 && y < H - 10;
      if (ok && it.type === 'label') ok = shown < maxLabels && d < (it.l.rank > 20000 ? 2800 : 900 + 0.2 * dist);
      if (ok && it.type === 'poi') ok = d < 1100;
      if (ok) {
        const w = it.w || (it.w = it.el.offsetWidth || 60);
        const r = [x - w / 2 - 3, y - 26, x + w / 2 + 3, y];
        if (taken.some((t) => r[0] < t[2] && r[2] > t[0] && r[1] < t[3] && r[3] > t[1])) ok = false;
        else {
          taken.push(r);
          if (it.type === 'label') shown++;
          it.el.style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px) translate(-50%,-100%)`;
        }
      }
      it.el.classList.toggle('on', ok);
    }
  }
}

/** Minimap: a top-down render of the campus with the current view drawn on top. Click to move there. */
export class Minimap {
  constructor(canvas, engine, world, bounds) {
    this.c = canvas;
    this.engine = engine;
    const [x0, z0, x1, z1] = bounds;
    const pad = 120;
    this.b = [x0 - pad, z0 - pad, x1 + pad, z1 + pad];
    const size = 360;
    const span = Math.max(this.b[2] - this.b[0], this.b[3] - this.b[1]);
    this.span = span;
    this.cx = (this.b[0] + this.b[2]) / 2;
    this.cz = (this.b[1] + this.b[3]) / 2;
    const cam = new THREE.OrthographicCamera(-span / 2, span / 2, span / 2, -span / 2, 1, 4000);
    cam.position.set(this.cx, 2000, this.cz);
    cam.up.set(0, 0, -1);
    cam.lookAt(this.cx, 0, this.cz);
    const rt = new THREE.WebGLRenderTarget(size, size, { colorSpace: THREE.SRGBColorSpace });
    const r = engine.renderer;
    const hidden = [];
    world.layers.decor.visible = false;
    world.layers.trees.traverse((o) => o.isMesh && (o.castShadow = o.castShadow));
    engine.sky.visible = false;
    const fog = engine.scene.fog;
    engine.scene.fog = null;
    r.setRenderTarget(rt);
    r.render(engine.scene, cam);
    r.setRenderTarget(null);
    engine.scene.fog = fog;
    engine.sky.visible = true;
    world.layers.decor.visible = true;
    hidden.length = 0;
    const px = new Uint8Array(size * size * 4);
    r.readRenderTargetPixels(rt, 0, 0, size, size, px);
    rt.dispose();
    const img = new ImageData(size, size);
    for (let y = 0; y < size; y++) img.data.set(px.subarray((size - 1 - y) * size * 4, (size - y) * size * 4), y * size * 4);
    this.base = document.createElement('canvas');
    this.base.width = this.base.height = size;
    this.base.getContext('2d').putImageData(img, 0, 0);
    canvas.width = canvas.height = size;
    canvas.addEventListener('click', (e) => {
      const rect = canvas.getBoundingClientRect();
      const x = this.cx + ((e.clientX - rect.left) / rect.width - 0.5) * span;
      const z = this.cz + ((e.clientY - rect.top) / rect.height - 0.5) * span;
      const v = engine.view();
      engine.flyTo(engine.pose({ ...v, target: [x, 0, z] }), 900);
    });
    this.draw();
  }

  draw() {
    const g = this.c.getContext('2d'), s = this.c.width, e = this.engine;
    g.drawImage(this.base, 0, 0);
    const toPx = (x, z) => [((x - this.cx) / this.span + 0.5) * s, ((z - this.cz) / this.span + 0.5) * s];
    const T = e.controls.target, P = e.camera.position;
    const [tx, ty] = toPx(T.x, T.z);
    const dist = P.distanceTo(T);
    const half = Math.tan((e.camera.fov * Math.PI) / 360) * dist * e.camera.aspect;
    const yaw = Math.atan2(T.x - P.x, T.z - P.z);
    const [px, py] = toPx(P.x, P.z);
    const r = (half / this.span) * s;
    g.save();
    g.translate(tx, ty);
    g.rotate(-yaw);
    g.fillStyle = 'rgba(180,83,42,.18)';
    g.strokeStyle = '#b4532a';
    g.lineWidth = 2.5;
    g.beginPath();
    g.rect(-r, -r * 0.7, r * 2, r * 1.4);
    g.fill();
    g.stroke();
    g.restore();
    g.fillStyle = '#b4532a';
    g.beginPath();
    g.arc(Math.min(s, Math.max(0, px)), Math.min(s, Math.max(0, py)), 5, 0, 6.283);
    g.fill();
  }
}
