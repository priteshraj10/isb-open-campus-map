'use client';

import { useEffect, useRef, useState, type RefObject } from 'react';
import type { Controller } from '@/lib/campus/types';

export function AboutDialog({ open, onClose, ctl }: { open: boolean; onClose: () => void; ctl: RefObject<Controller | null> }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [msg, setMsg] = useState('Runs the same Rust engine in your browser via WebAssembly. Export data with scripts/fetch_osm.py.');

  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) d.showModal();
    if (!open && d.open) d.close();
  }, [open]);

  const rebuild = async (file?: File) => {
    if (!file || !ctl.current) return;
    try {
      setMsg('Loading the Rust engine…');
      const { ms, stats } = await ctl.current.rebuildFromOsm(await file.text());
      setMsg(`Rebuilt ${stats.buildings} buildings, ${stats.trees.toLocaleString()} trees and a ${stats.network_edges.toLocaleString()}-edge traffic network in ${ms.toFixed(0)} ms.`);
    } catch (e) {
      setMsg(`Couldn't rebuild: ${e instanceof Error ? e.message : String(e)}`);
    }
  };

  return (
    <dialog ref={ref} onClose={onClose}>
      <h2>About this map</h2>
      <p>A live, to-scale 3D model of the Indian School of Business campus in Gachibowli, Hyderabad. Footprints, names, roads, paths, courts, water, parking and amenities come from OpenStreetMap. Heights come from OSM where mapped; otherwise they are estimates, marked &ldquo;est.&rdquo;.</p>
      <p>Generated, not surveyed: trees, lamps, benches, rooftop solar rows, parked cars, granite boulders, and the people, cars and two-wheelers moving along the real road and path network. The dome in the Academic Centre courtyard is modelled to fill the space OSM leaves empty.</p>
      <h3>Moving around</h3>
      <ul className="keys">
        <li><b>Drag</b> to move · <b>right-drag</b> or <b>two fingers</b> to rotate and tilt · <b>scroll</b> or <b>pinch</b> to zoom</li>
        <li><kbd>W</kbd><kbd>A</kbd><kbd>S</kbd><kbd>D</kbd> or arrow keys to move · <kbd>Q</kbd>/<kbd>E</kbd> rotate · <kbd>+</kbd>/<kbd>−</kbd> zoom</li>
        <li>Click a building or a pin for details · click the minimap to jump</li>
      </ul>
      <div className="rebuild">
        <label className="btn">
          Rebuild from an OSM file
          <input type="file" accept=".json,application/json" hidden onChange={(e) => rebuild(e.target.files?.[0])} />
        </label>
        <span>{msg}</span>
      </div>
      <p className="small">
        Unofficial project, not affiliated with or endorsed by the Indian School of Business. Map data © <a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener">OpenStreetMap contributors</a>, ODbL 1.0. Missing something? Add it on OpenStreetMap and it appears on the next rebuild. Source on <a href="https://github.com/priteshraj10/isb-open-campus-map" target="_blank" rel="noopener">GitHub</a>.
      </p>
      <button className="btn" onClick={onClose}>Close</button>
    </dialog>
  );
}
