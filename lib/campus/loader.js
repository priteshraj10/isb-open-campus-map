// Reads the Rust engine's packed scene (see crates/campus-core/src/pack.rs).

export function parseScene(buf) {
  const dv = new DataView(buf);
  const magic = String.fromCharCode(dv.getUint8(0), dv.getUint8(1), dv.getUint8(2), dv.getUint8(3));
  if (magic !== 'ISB2') throw new Error(`This page needs a newer scene file (got ${magic}). Please reload.`);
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
  const trees = new Float32Array(buf, o + 4, nt * 6); o += 4 + nt * 24;
  const nd = dv.getUint32(o, true);
  const decor = new Float32Array(buf, o + 4, nd * 8); o += 4 + nd * 32;
  const nn = dv.getUint32(o, true);
  const nodes = new Float32Array(buf, o + 4, nn * 2); o += 4 + nn * 8;
  const ne = dv.getUint32(o, true);
  const edges = new Uint32Array(buf, o + 4, ne * 3);
  return { layers, owners, trees, decor, nodes, edges };
}

export async function fetchWithProgress(url, onP) {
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
    if (got + value.length > out.length) return new Blob([out.subarray(0, got), value]).arrayBuffer();
    out.set(value, got);
    got += value.length;
    onP(got / total);
  }
  return out.buffer;
}

// Hosts that can't serve .bin get the same bytes as base64 text (scene.b64.txt).
export function decodeScene(buf, ext) {
  if (ext === 'bin') return buf;
  const s = atob(new TextDecoder().decode(buf).trim());
  const out = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
  return out.buffer;
}
