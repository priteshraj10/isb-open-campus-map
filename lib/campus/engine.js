// Renderer, camera, map-style controls, sun & sky, camera flights and the frame loop.
import * as THREE from 'three';
import { MapControls } from 'three/addons/controls/MapControls.js';
import { U, lampHeadMat } from './world.js';

export class Engine {
  constructor(canvas) {
    this.canvas = canvas;
    const r = (this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true, powerPreference: 'high-performance', preserveDrawingBuffer: true }));
    r.setPixelRatio(Math.min(devicePixelRatio, 2));
    r.outputColorSpace = THREE.SRGBColorSpace;
    r.toneMapping = THREE.ACESFilmicToneMapping;
    r.shadowMap.enabled = true;
    r.shadowMap.type = THREE.PCFSoftShadowMap;
    r.shadowMap.autoUpdate = false;

    this.scene = new THREE.Scene();
    this.camera = new THREE.PerspectiveCamera(40, 1, 3, 14000);

    // Map-style controls: drag to pan, right-drag / two fingers to rotate & tilt, wheel/pinch to zoom.
    const c = (this.controls = new MapControls(this.camera, canvas));
    c.enableDamping = true;
    c.dampingFactor = 0.09;
    c.maxPolarAngle = 1.45;
    c.minDistance = 25;
    c.maxDistance = 4000;
    c.zoomToCursor = true;
    c.screenSpacePanning = false;
    c.panSpeed = 1.1;
    c.addEventListener('change', () => this.request());
    c.addEventListener('start', () => this.onUserMove?.());
    this.keys = new Set();
    this._on = [];
    const on = (t, ev, f) => { t.addEventListener(ev, f); this._on.push([t, ev, f]); };
    on(window, 'keydown', (e) => { if (!e.target.closest?.('input,textarea,dialog,select')) this.keys.add(e.key.toLowerCase()); });
    on(window, 'keyup', (e) => this.keys.delete(e.key.toLowerCase()));
    on(window, 'blur', () => this.keys.clear());
    on(window, 'resize', () => this.resize());

    this.hemi = new THREE.HemisphereLight(0xdde9f5, 0x8c7b5c, 1.15);
    const sun = (this.sun = new THREE.DirectionalLight(0xfff0d8, 2.8));
    sun.castShadow = true;
    sun.shadow.mapSize.set(4096, 4096);
    sun.shadow.bias = -0.0004;
    sun.shadow.normalBias = 0.6;
    this.scene.add(this.hemi, sun, sun.target);

    this.skyU = { top: { value: new THREE.Color() }, horizon: { value: new THREE.Color() }, sunDir: { value: new THREE.Vector3(0, 1, 0) }, sunCol: { value: new THREE.Color() } };
    this.sky = new THREE.Mesh(
      new THREE.SphereGeometry(9000, 32, 16),
      new THREE.ShaderMaterial({
        side: THREE.BackSide, depthWrite: false, fog: false, uniforms: this.skyU,
        vertexShader: 'varying vec3 vP; void main(){ vP = position; gl_Position = projectionMatrix*modelViewMatrix*vec4(position,1.0); }',
        fragmentShader: `uniform vec3 top; uniform vec3 horizon; uniform vec3 sunDir; uniform vec3 sunCol; varying vec3 vP;
          void main(){ vec3 d = normalize(vP); float h = clamp(d.y*2.2, 0.0, 1.0);
            vec3 c = mix(horizon, top, pow(h,0.7));
            float s = max(dot(d, normalize(sunDir)), 0.0);
            c += sunCol * (pow(s, 600.0) * 2.0 + pow(s, 12.0) * 0.18);
            gl_FragColor = vec4(c,1.0); }`,
      })
    );
    this.scene.add(this.sky);
    this.scene.fog = new THREE.Fog(0xcfdde6, 1800, 6500);
    this.center = new THREE.Vector3();
    this.needs = true;
    this.live = false; // continuous rendering for moving traffic
    this.tickers = new Set();
    this.afterRender = new Set();
    this.flight = null;
    this.clock = new THREE.Clock();
    this.alive = true;
    this.resize();
    requestAnimationFrame((t) => this.loop(t));
  }

  request() { this.needs = true; }

  resize() {
    const w = innerWidth, h = innerHeight;
    this.renderer.setSize(w, h, false);
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    this.request();
  }

  frame(bounds) {
    const [x0, z0, x1, z1] = bounds;
    this.center.set((x0 + x1) / 2, 0, (z0 + z1) / 2);
    const r = Math.max(x1 - x0, z1 - z0) / 2 + 250;
    const sc = this.sun.shadow.camera;
    Object.assign(sc, { left: -r, right: r, top: r, bottom: -r, near: 10, far: 6000 });
    sc.updateProjectionMatrix();
    this.sun.target.position.copy(this.center);
    this.controls.maxDistance = Math.max(1500, r * 3);
  }

  // ---------------------------------------------------------------- time of day
  setTime(t, lat = 17.4) {
    const SKY = [
      [0, '#0b1430', '#1a2747', '#6f86b8', 0.0, 0.42],
      [5.2, '#14214a', '#3a4a76', '#8fa2cc', 0.05, 0.45],
      [6.3, '#2c3e66', '#f0a072', '#ffb27a', 0.45, 0.55],
      [7.5, '#4f79b0', '#f3c9a0', '#ffd3a6', 1.6, 0.85],
      [10, '#5d97d0', '#cfe0ea', '#fff3e2', 2.9, 1.15],
      [15, '#5a93cc', '#d6e3ea', '#fff0dc', 2.8, 1.15],
      [17.5, '#4e75ab', '#f2c79c', '#ffc993', 1.7, 0.85],
      [18.6, '#27365c', '#e08a6a', '#ff9d6b', 0.45, 0.5],
      [19.6, '#111c3d', '#2c3a63', '#7f93c4', 0.04, 0.42],
      [24, '#0b1430', '#1a2747', '#6f86b8', 0.0, 0.42],
    ];
    let a = SKY[0], b = SKY[1];
    for (let i = 0; i < SKY.length - 1; i++) if (t >= SKY[i][0] && t <= SKY[i + 1][0]) { a = SKY[i]; b = SKY[i + 1]; }
    const k = b[0] === a[0] ? 0 : (t - a[0]) / (b[0] - a[0]);
    const mix = (x, y) => new THREE.Color(x).lerp(new THREE.Color(y), k);
    this.skyU.top.value.copy(mix(a[1], b[1]));
    this.skyU.horizon.value.copy(mix(a[2], b[2]));
    this.scene.fog.color.copy(this.skyU.horizon.value);
    this.sun.color.copy(mix(a[3], b[3]));
    this.sun.intensity = a[4] + (b[4] - a[4]) * k;
    this.hemi.intensity = a[5] + (b[5] - a[5]) * k;
    this.hemi.color.set(t < 5.5 || t > 19.3 ? 0x8fa2d0 : 0xdde9f5);
    // Sun path: east → west, culminating a little south of zenith at this latitude
    const f = (t - 6) / 12.6;
    const day = f > 0 && f < 1;
    const elev = day ? Math.max(0.05, Math.sin(Math.PI * f) * ((90 - lat + 8) * Math.PI / 180)) : 0.6;
    const az = day ? Math.PI * f : Math.PI * 0.5; // moon-ish light at night
    const d = 3000, c = this.center;
    const dir = new THREE.Vector3(Math.cos(az) * Math.cos(elev), Math.sin(elev), Math.cos(elev) * 0.35 + Math.sin(az) * 0.1).normalize();
    this.sun.position.copy(c).addScaledVector(dir, d);
    this.skyU.sunDir.value.copy(dir);
    this.skyU.sunCol.value.copy(day ? this.sun.color : new THREE.Color(0x000000));
    const night = t < 6.2 || t > 18.4 ? Math.min(1, Math.min(Math.abs(t - 6.2), Math.abs(t - 18.4)) / 0.8 + 0.2) : 0;
    U.uNight.value = Math.min(1, night);
    lampHeadMat.emissiveIntensity = U.uNight.value * 3.0;
    this.renderer.toneMappingExposure = 1.0 + U.uNight.value * 0.35;
    this.renderer.shadowMap.needsUpdate = true;
    this.request();
  }

  // ---------------------------------------------------------------- camera
  pose({ target, yaw = -30, pitch = 40, distance = 400 }) {
    const T = new THREE.Vector3(...target);
    const y = (yaw * Math.PI) / 180, p = (pitch * Math.PI) / 180;
    return { P: new THREE.Vector3(T.x + Math.sin(y) * Math.cos(p) * distance, T.y + Math.sin(p) * distance, T.z + Math.cos(y) * Math.cos(p) * distance), T };
  }
  /** Current view as {target, yaw, pitch, distance}. */
  view() {
    const T = this.controls.target, P = this.camera.position;
    const off = P.clone().sub(T), d = off.length();
    return { target: [T.x, T.y, T.z], distance: d, pitch: (Math.asin(off.y / d) * 180) / Math.PI, yaw: (Math.atan2(off.x, off.z) * 180) / Math.PI };
  }
  flyTo(pose, ms = 1400) {
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) ms = 0;
    this.flight = { P0: this.camera.position.clone(), T0: this.controls.target.clone(), P1: pose.P, T1: pose.T, t0: performance.now(), ms };
    this.request();
  }
  /** Orbit around the target by `dYaw` degrees and tilt by `dPitch`. */
  orbit(dYaw, dPitch = 0, zoom = 1, ms = 350) {
    const v = this.view();
    this.flyTo(this.pose({ ...v, yaw: v.yaw + dYaw, pitch: Math.min(83, Math.max(12, v.pitch + dPitch)), distance: Math.min(this.controls.maxDistance, Math.max(this.controls.minDistance, v.distance * zoom)) }), ms);
  }
  stepFlight(now) {
    const f = this.flight;
    if (!f) return false;
    const k = f.ms ? Math.min(1, (now - f.t0) / f.ms) : 1;
    const e = k < 0.5 ? 4 * k * k * k : 1 - (-2 * k + 2) ** 3 / 2;
    const lift = f.ms > 600 ? Math.sin(Math.PI * e) * Math.min(400, f.P0.distanceTo(f.P1) * 0.25) : 0;
    this.camera.position.lerpVectors(f.P0, f.P1, e).y += lift;
    this.controls.target.lerpVectors(f.T0, f.T1, e);
    if (k >= 1) this.flight = null;
    return true;
  }
  keyboard(dt) {
    if (!this.keys.size) return false;
    const k = this.keys, c = this.controls;
    const dist = this.camera.position.distanceTo(c.target);
    const sp = dist * 0.9 * dt;
    const fwd = new THREE.Vector3().subVectors(c.target, this.camera.position).setY(0).normalize();
    const right = new THREE.Vector3().crossVectors(fwd, new THREE.Vector3(0, 1, 0));
    const move = new THREE.Vector3();
    if (k.has('w') || k.has('arrowup')) move.add(fwd);
    if (k.has('s') || k.has('arrowdown')) move.sub(fwd);
    if (k.has('d') || k.has('arrowright')) move.add(right);
    if (k.has('a') || k.has('arrowleft')) move.sub(right);
    let changed = false;
    if (move.lengthSq()) { move.normalize().multiplyScalar(sp); this.camera.position.add(move); c.target.add(move); changed = true; }
    const rot = (k.has('q') ? 1 : 0) - (k.has('e') ? 1 : 0);
    const zoom = (k.has('-') || k.has('_') ? 1 : 0) - (k.has('=') || k.has('+') ? 1 : 0);
    if (rot || zoom) {
      const off = this.camera.position.clone().sub(c.target);
      off.applyAxisAngle(new THREE.Vector3(0, 1, 0), rot * dt * 1.2).multiplyScalar(1 + zoom * dt * 1.4);
      const len = Math.min(c.maxDistance, Math.max(c.minDistance, off.length()));
      this.camera.position.copy(c.target).add(off.setLength(len));
      changed = true;
    }
    if (changed) this.onUserMove?.();
    return changed;
  }
  /** Compass bearing of the view in degrees (0 = looking north). */
  bearing() {
    const d = new THREE.Vector3().subVectors(this.controls.target, this.camera.position);
    return (Math.atan2(d.x, -d.z) * 180) / Math.PI;
  }

  // ---------------------------------------------------------------- loop
  dispose() {
    this.alive = false;
    for (const [t, ev, f] of this._on) t.removeEventListener(ev, f);
    this.controls.dispose();
    this.renderer.dispose();
  }

  loop(now) {
    if (!this.alive) return;
    requestAnimationFrame((t) => this.loop(t));
    if (document.hidden) return;
    const dt = Math.min(0.1, this.clock.getDelta());
    const flying = this.stepFlight(now);
    const keyed = this.keyboard(dt);
    const moved = this.controls.update(dt);
    if (this.live) {
      U.uTime.value += dt;
      for (const f of this.tickers) f(dt);
    }
    if (!(this.needs || flying || moved || keyed || this.live)) return;
    this.needs = false;
    const d = this.camera.position.distanceTo(this.controls.target);
    this.camera.near = Math.max(1, d * 0.015);
    this.camera.far = Math.max(9000, d * 6);
    this.camera.updateProjectionMatrix();
    this.sky.position.copy(this.camera.position);
    this.renderer.render(this.scene, this.camera);
    for (const f of this.afterRender) f();
  }
}
