// Fetches fresh OpenStreetMap data for a campus straight from the public Overpass API,
// in the browser. Mirrors scripts/fetch_osm.py so browser and CLI rebuilds match.

export const ENDPOINTS = [
  'https://overpass-api.de/api/interpreter',
  'https://maps.mail.ru/osm/tools/overpass/api/interpreter',
  'https://overpass.private.coffee/api/interpreter',
];

// Area fetched around the campus origin (metres north/south, east/west).
const HALF = { hyderabad: [950, 1100] };

export function bbox([lat, lon], [dn, de]) {
  const dlat = dn / 111320;
  const dlon = de / (111320 * Math.cos((lat * Math.PI) / 180));
  return [lat - dlat, lon - dlon, lat + dlat, lon + dlon].map((v) => v.toFixed(5)).join(',');
}

export function overpassQuery(cfg) {
  // Same area as the published data (config `osm_bbox`), so "what changed" compares like with like.
  const b = cfg.osm_bbox ? cfg.osm_bbox.join(',') : bbox(cfg.origin, HALF[cfg.id] || [1000, 1000]);
  const sel = ['way[building]', 'relation[building]', 'way[highway]', 'way[landuse]', 'relation[landuse]', 'way[leisure]', 'relation[leisure]', 'way[natural]', 'relation[natural]', 'way[amenity]', 'relation[amenity]', 'way[water]', 'way[waterway]', 'node[natural=tree]', 'way[natural=tree_row]', 'node[amenity]', 'way[barrier=wall]'];
  // `out geom;` keeps relation members and their geometry (the Academic Centre is a relation).
  return `[out:json][timeout:120];(${sel.map((s) => `${s}(${b});`).join('')});out geom;`;
}

/**
 * Download the campus extract. Tries each public endpoint in turn.
 * @param {object} cfg campus config (id, origin)
 * @param {(msg: string) => void} status progress messages
 * @param {AbortSignal} [signal]
 * @returns {Promise<{text: string, endpoint: string, timestamp: string|null, elements: number}>}
 */
export async function fetchCampusOsm(cfg, status, signal) {
  const body = new URLSearchParams({ data: overpassQuery(cfg) });
  const errors = [];
  for (let round = 0; round < 2; round++) {
    for (const ep of ENDPOINTS) {
      const host = new URL(ep).host;
      if (signal?.aborted) throw new DOMException('Cancelled', 'AbortError');
      status(`Asking ${host} for the latest map data…`);
      const ctl = new AbortController();
      const stop = () => ctl.abort();
      signal?.addEventListener('abort', stop);
      const timer = setTimeout(stop, 90000);
      try {
        const res = await fetch(ep, { method: 'POST', body, signal: ctl.signal });
        if (!res.ok) throw new Error(`${res.status} ${res.statusText}`);
        const reader = res.body?.getReader();
        let text = '';
        if (reader) {
          const dec = new TextDecoder();
          let got = 0;
          for (;;) {
            const { done, value } = await reader.read();
            if (done) break;
            got += value.length;
            text += dec.decode(value, { stream: true });
            status(`Downloading from ${host}… ${(got / 1024).toFixed(0)} KB`);
          }
          text += dec.decode();
        } else {
          text = await res.text();
        }
        if (!text.trimStart().startsWith('{')) throw new Error(text.slice(0, 80).replace(/\s+/g, ' '));
        const doc = JSON.parse(text);
        return { text, endpoint: host, timestamp: doc.osm3s?.timestamp_osm_base ?? null, elements: doc.elements?.length ?? 0 };
      } catch (e) {
        if (signal?.aborted) throw new DOMException('Cancelled', 'AbortError');
        errors.push(`${host}: ${e.message || e}`);
        status(`${host} is busy, trying the next server…`);
      } finally {
        clearTimeout(timer);
        signal?.removeEventListener('abort', stop);
      }
    }
    if (round === 0) { status('All servers busy; retrying in 8 seconds…'); await new Promise((r) => setTimeout(r, 8000)); }
  }
  throw new Error(`OpenStreetMap servers are busy right now. Try again in a minute. (${errors.slice(-3).join('; ')})`);
}

/** What changed between two builds, by OSM building id. */
export function diffBuildings(before, after) {
  const a = new Map(before.map((b) => [b.id, b]));
  const z = new Map(after.map((b) => [b.id, b]));
  const added = after.filter((b) => !a.has(b.id));
  const removed = before.filter((b) => !z.has(b.id));
  const renamed = after.filter((b) => a.has(b.id) && (a.get(b.id).name || '') !== (b.name || ''));
  return { added, removed, renamed };
}

/** Human list: named buildings first, then a count of unnamed ones. */
export function describe(buildings) {
  const named = buildings.filter((b) => b.name).map((b) => b.name);
  const unnamed = buildings.length - named.length;
  const shown = named.slice(0, 6);
  const extraNamed = named.length - shown.length;
  const parts = [...shown];
  if (extraNamed > 0) parts.push(`${extraNamed} more named`);
  if (unnamed > 0) parts.push(`${unnamed} unnamed`);
  return parts.join(', ');
}
