'use client';

import { useEffect, useRef, useState, type RefObject } from 'react';
import type { Controller, DataInfo, RebuildResult } from '@/lib/campus/types';

type Phase = 'idle' | 'working' | 'done' | 'error';

const fmtTime = (iso: string | null) => {
  if (!iso) return 'an unknown date';
  const d = new Date(iso);
  return d.toLocaleString('en-IN', { timeZone: 'Asia/Kolkata', day: 'numeric', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit' }) + ' IST';
};

const list = (names: string[], max = 6) => names.slice(0, max).join(', ') + (names.length > max ? ` and ${names.length - max} more` : '');

export function UpdateDialog({ open, onClose, ctl, origin }: { open: boolean; onClose: () => void; ctl: RefObject<Controller | null>; origin: [number, number] }) {
  const ref = useRef<HTMLDialogElement>(null);
  const file = useRef<HTMLInputElement>(null);
  const abort = useRef<AbortController | null>(null);
  const [phase, setPhase] = useState<Phase>('idle');
  const [steps, setSteps] = useState<string[]>([]);
  const [result, setResult] = useState<(RebuildResult & { endpoint?: string }) | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [info, setInfo] = useState<DataInfo | null>(null);

  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) { setInfo(ctl.current?.dataInfo() ?? null); d.showModal(); }
    if (!open && d.open) d.close();
  }, [open, ctl]);

  const status = (msg: string) => setSteps((s) => (s[s.length - 1]?.split('…')[0] === msg.split('…')[0] ? [...s.slice(0, -1), msg] : [...s, msg]));

  const run = async (job: () => Promise<RebuildResult & { endpoint?: string }>) => {
    setPhase('working');
    setSteps([]);
    setResult(null);
    setError(null);
    try {
      const r = await job();
      setResult(r);
      setPhase('done');
      setInfo(ctl.current?.dataInfo() ?? null);
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      setError(e instanceof DOMException && e.name === 'AbortError' ? 'Cancelled.' : msg);
      setPhase('error');
    } finally {
      abort.current = null;
    }
  };

  const latest = () => {
    const c = ctl.current;
    if (!c) return;
    abort.current = new AbortController();
    run(() => c.refreshFromOsm(status, abort.current!.signal));
  };
  const fromFile = (f?: File) => {
    const c = ctl.current;
    if (!f || !c) return;
    run(async () => c.rebuildFromOsm(await f.text(), status, f.name));
    if (file.current) file.current.value = '';
  };
  const download = () => {
    const blob = ctl.current?.lastOsmBlob();
    if (!blob) return;
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = `isb-hyderabad-osm-${new Date().toISOString().slice(0, 10)}.json`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 4000);
  };
  const reset = async () => {
    await ctl.current?.resetToPublished();
    setResult(null);
    setSteps([]);
    setPhase('idle');
    setInfo(ctl.current?.dataInfo() ?? null);
  };

  const working = phase === 'working';
  const d = result?.diff;
  const changes = d ? d.added.length + d.removed.length + d.renamed.length : 0;

  return (
    <dialog ref={ref} onClose={onClose} className="update" aria-labelledby="update-title">
      <h2 id="update-title">Update the map</h2>
      <p className="now">
        {info ? <>Showing OpenStreetMap data from <b>{fmtTime(info.timestamp)}</b> · {info.buildings} buildings · {info.source === 'published' ? 'published version' : `rebuilt from ${info.source}`}</> : 'Loading…'}
      </p>

      <div className="actions">
        {working ? (
          <button className="btn" onClick={() => abort.current?.abort()}>Cancel</button>
        ) : (
          <button className="btn primary" onClick={latest} disabled={!ctl.current}>Get the latest from OpenStreetMap</button>
        )}
        <button className="btn ghost" disabled={working} onClick={() => file.current?.click()}>Use a file…</button>
        <input ref={file} type="file" accept=".json,.osm.json,application/json" hidden onChange={(e) => fromFile(e.target.files?.[0])} />
      </div>

      {steps.length > 0 && (
        <ol className="steps" aria-live="polite">
          {steps.map((s, i) => (
            <li key={i} className={i === steps.length - 1 && working ? 'active' : 'ok'}>{s}</li>
          ))}
        </ol>
      )}

      {phase === 'done' && result && (
        <div className="result" role="status">
          <p className="big">
            Rebuilt {result.stats.buildings} buildings, {result.stats.trees.toLocaleString()} trees and a {result.stats.network_edges.toLocaleString()}-segment traffic network in <b>{result.ms.toFixed(0)} ms</b> with Rust/WebAssembly.
          </p>
          {changes === 0 ? (
            <p>No building changes compared with the previous version.</p>
          ) : (
            <ul className="diff">
              {d!.added.length > 0 && <li><b className="add">+{d!.added.length} added</b> {list(d!.added)}</li>}
              {d!.removed.length > 0 && <li><b className="del">−{d!.removed.length} removed</b> {list(d!.removed)}</li>}
              {d!.renamed.length > 0 && <li><b>{d!.renamed.length} renamed</b> {list(d!.renamed)}</li>}
            </ul>
          )}
          <p className="small">Data captured {fmtTime(result.timestamp)}. This rebuild lives only in this tab; reloading shows the published version.</p>
          <div className="actions">
            {ctl.current?.lastOsmBlob() && <button className="btn ghost" onClick={download}>Download this data</button>}
            <button className="btn ghost" onClick={reset}>Back to the published version</button>
          </div>
        </div>
      )}

      {phase === 'error' && error && <p className="err" role="alert">{error}</p>}

      <details className="how">
        <summary>How this works</summary>
        <p>
          Your browser asks OpenStreetMap&rsquo;s public Overpass servers for everything mapped around the campus: buildings, roads, paths, courts, water and amenities. The
          same Rust engine that builds the published site then runs here as WebAssembly. It extrudes the buildings, lays out the ground, places trees and scenery, and rebuilds the
          network that the people and vehicles move on. Nothing is uploaded anywhere.
        </p>
        <p>
          Something missing or wrong? <a href={`https://www.openstreetmap.org/edit#map=18/${origin[0]}/${origin[1]}`} target="_blank" rel="noopener">Fix it on OpenStreetMap</a>, wait a
          few minutes, then press <i>Get the latest</i>. Developers can do the same offline with <code>scripts/fetch_osm.py</code> and <code>npm run rust</code>.
        </p>
      </details>

      <div className="actions end">
        <button className="btn ghost" onClick={onClose}>Close</button>
      </div>
    </dialog>
  );
}
