'use client';

import { useEffect, useState, type RefObject } from 'react';
import type { Controller, Layers } from '@/lib/campus/types';

const LAYER_LABELS: [keyof Layers, string][] = [
  ['traffic', 'People & vehicles'],
  ['trees', 'Trees'],
  ['decor', 'Lamps, benches, solar, boulders'],
  ['labels', 'Names'],
  ['pois', 'Amenities & courts'],
];

export function Toolbar({ ctl, bearingRef, onLayers, measuring, say }: {
  ctl: RefObject<Controller | null>;
  bearingRef: RefObject<HTMLElement | null>;
  onLayers: (l: Layers) => void;
  measuring: boolean;
  say: (msg: string, ms?: number) => void;
}) {
  const [layers, setLayers] = useState<Layers>({ traffic: true, trees: true, decor: true, labels: true, pois: true });
  const [open, setOpen] = useState(false);
  const [topDown, setTopDown] = useState(false);
  const [speed, setSpeed] = useState(1);
  useEffect(() => onLayers(layers), [layers, onLayers]);

  const c = () => ctl.current;
  const share = async () => {
    const url = c()?.shareUrl();
    if (!url) return;
    try { await navigator.clipboard.writeText(url); say('Link to this view copied'); } catch { say(url, 8000); }
  };
  const shot = async () => {
    const blob = await c()?.screenshot();
    if (!blob) return;
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = `isb-campus-${Date.now()}.png`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 4000);
  };
  const fullscreen = async () => {
    try { if (document.fullscreenElement) await document.exitFullscreen(); else await document.documentElement.requestFullscreen(); } catch { say('Fullscreen is not available here'); }
  };

  return (
    <>
      <div className="tools" role="toolbar" aria-label="Map controls">
        <button className="tool" title="Point north" onClick={() => c()?.north()}><i ref={bearingRef} aria-hidden="true" className="needle">▲</i><span className="sr">North</span></button>
        <button className="tool" title="Zoom in" onClick={() => c()?.zoom(0.6)}>+</button>
        <button className="tool" title="Zoom out" onClick={() => c()?.zoom(1.6)}>−</button>
        <button className="tool rot" title="Rotate left" onClick={() => c()?.rotate(-30)}>⟲</button>
        <button className="tool rot" title="Rotate right" onClick={() => c()?.rotate(30)}>⟳</button>
        <button className="tool txt" title="Switch between 3D and top-down" onClick={() => setTopDown(!!c()?.toggleTopDown())}>{topDown ? '3D' : '2D'}</button>
        <button className="tool" title="Back to the overview" onClick={() => c()?.home()}>⌂</button>
        <button className="tool" title="Layers" aria-expanded={open} onClick={() => setOpen(!open)}>≡</button>
        <button className="tool" title="Measure a distance" aria-pressed={measuring} onClick={() => c()?.setMeasuring(!measuring)}>↔</button>
        <button className="tool" title="Copy a link to this view" onClick={share}>⇪</button>
        <button className="tool shot" title="Save a picture of this view" onClick={shot}>◉</button>
        <button className="tool" title="Fullscreen" onClick={fullscreen}>⛶</button>
      </div>
      {open && (
        <div className="popover">
          <h3>Layers</h3>
          {LAYER_LABELS.map(([k, label]) => (
            <label key={k}>
              <input type="checkbox" checked={layers[k]} onChange={(e) => setLayers({ ...layers, [k]: e.target.checked })} /> {label}
            </label>
          ))}
          <label className="speed">
            Traffic speed ×{speed}
            <input type="range" min={0.5} max={4} step={0.5} value={speed} aria-label="Traffic speed" onChange={(e) => { setSpeed(+e.target.value); c()?.setSpeed(+e.target.value); }} />
          </label>
        </div>
      )}
    </>
  );
}
