'use client';

import { useCallback, useEffect, useRef, useState } from 'react';
import campuses from '@/config/campuses.json';
import type { CampusConfig, Controller, Layers, Loaded, Selection } from '@/lib/campus/types';
import { Panel } from './Panel';
import { Toolbar } from './Toolbar';
import { Dock } from './Dock';
import { InfoCard } from './InfoCard';
import { AboutDialog } from './AboutDialog';
import { UpdateDialog } from './UpdateDialog';

const campus = campuses[0] as unknown as CampusConfig;

export default function CampusMap() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const labels = useRef<HTMLDivElement>(null);
  const minimap = useRef<HTMLCanvasElement>(null);
  const ctl = useRef<Controller | null>(null);

  const [progress, setProgress] = useState<{ p: number; text: string }>({ p: 0.02, text: 'Opening campus…' });
  const [error, setError] = useState<string | null>(null);
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [selection, setSelection] = useState<Selection | null>(null);
  const [measure, setMeasure] = useState<string | null>(null);
  const [touring, setTouring] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const [aboutOpen, setAboutOpen] = useState(false);
  const [updateOpen, setUpdateOpen] = useState(false);
  const bearingRef = useRef<HTMLElement>(null);

  const say = useCallback((msg: string, ms = 2600) => {
    setToast(msg);
    window.clearTimeout((say as unknown as { h?: number }).h);
    (say as unknown as { h?: number }).h = window.setTimeout(() => setToast(null), ms);
  }, []);

  useEffect(() => {
    let alive = true;
    let c: Controller | null = null;
    (async () => {
      const { CampusController } = await import('@/lib/campus/controller.js');
      if (!alive || !canvas.current || !labels.current || !minimap.current) return;
      c = new CampusController(
        { canvas: canvas.current, labels: labels.current, minimap: minimap.current },
        {
          onProgress: (p: number, text: string) => setProgress({ p, text }),
          onLoaded: (l: Loaded) => setLoaded(l),
          onSelect: (s: Selection | null) => setSelection(s),
          onMeasure: (m: string | null) => setMeasure(m),
          onTour: (on: boolean) => setTouring(on),
          onBearing: (deg: number) => { if (bearingRef.current) bearingRef.current.style.transform = `rotate(${-deg}deg)`; },
        }
      ) as unknown as Controller;
      ctl.current = c;
      (window as unknown as { __campus?: unknown }).__campus = c; // handy for debugging and automated checks
      try {
        await c.load(campus);
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
      }
    })();
    return () => {
      alive = false;
      c?.dispose();
      ctl.current = null;
    };
  }, []);

  const onLayers = useCallback((l: Layers) => ctl.current?.setLayers(l), []);

  return (
    <>
      <canvas ref={canvas} id="c" tabIndex={0} aria-label="3D map of the ISB Hyderabad campus. Drag to move, right-drag or two fingers to rotate, scroll or pinch to zoom." />
      <div ref={labels} id="labels" />

      <Panel campus={campus} loaded={loaded} ctl={ctl} />
      <Toolbar ctl={ctl} bearingRef={bearingRef} onLayers={onLayers} measuring={measure !== null} say={say} />
      {measure && <p className="measure-out">{measure}</p>}
      <canvas ref={minimap} className="minimap" aria-label="Minimap: click to move there" title="Click to move there" />
      {selection && <InfoCard s={selection} onClose={() => ctl.current?.select(null)} onFly={() => ctl.current?.select(selection.index, true)} />}
      <Dock ctl={ctl} touring={touring} onAbout={() => setAboutOpen(true)} onUpdate={() => setUpdateOpen(true)} />
      {loaded && (
        <p className="live-stats">
          {loaded.traffic.people ?? 0} people · {loaded.traffic.cars ?? 0} cars · {loaded.traffic.bikes ?? 0} two-wheelers
        </p>
      )}
      {toast && <p className="toast" role="status">{toast}</p>}
      <AboutDialog open={aboutOpen} onClose={() => setAboutOpen(false)} onUpdate={() => { setAboutOpen(false); setUpdateOpen(true); }} />
      <UpdateDialog open={updateOpen} onClose={() => setUpdateOpen(false)} ctl={ctl} origin={campus.origin} />
      <div className={`loader${progress.p >= 1 && !error ? ' done' : ''}`}>
        <div className="bar"><i style={{ width: `${Math.round(progress.p * 100)}%` }} /></div>
        <span id="loadtxt">{error ? `Couldn't open the map: ${error}` : progress.text}</span>
      </div>
      <p className="credit">© <a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener">OpenStreetMap contributors</a></p>
    </>
  );
}
