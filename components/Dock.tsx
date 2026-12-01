'use client';

import { useEffect, useState, type RefObject } from 'react';
import type { Controller } from '@/lib/campus/types';

const istNow = () => {
  const d = new Date(Date.now() + (330 + new Date().getTimezoneOffset()) * 60000);
  return d.getHours() + d.getMinutes() / 60;
};
const fmt = (t: number) => `${String(Math.floor(t) % 24).padStart(2, '0')}:${String(Math.round((t % 1) * 60) % 60).padStart(2, '0')}`;

export function Dock({ ctl, touring, onAbout, onUpdate }: { ctl: RefObject<Controller | null>; touring: boolean; onAbout: () => void; onUpdate: () => void }) {
  const [time, setTime] = useState(15.5);
  const [live, setLive] = useState(true);
  const [follow, setFollow] = useState(false);

  // Start at the current Hyderabad time, kept to daylight so the first view is clear.
  useEffect(() => setTime(Math.min(17.75, Math.max(7, Math.round(istNow() * 4) / 4))), []);
  useEffect(() => ctl.current?.setTime(time), [time, ctl]);
  useEffect(() => {
    const reduce = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    setLive(!reduce);
  }, []);
  useEffect(() => ctl.current?.setLive(live), [live, ctl]);
  useEffect(() => {
    if (!follow) return;
    setTime(istNow());
    const h = window.setInterval(() => setTime(istNow()), 30000);
    return () => window.clearInterval(h);
  }, [follow]);
  // The controller appears after the first render; push current settings once it exists.
  useEffect(() => {
    const h = window.setInterval(() => {
      if (ctl.current) { ctl.current.setTime(time); ctl.current.setLive(live); window.clearInterval(h); }
    }, 200);
    return () => window.clearInterval(h);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <footer className="dock">
      <button className="btn" aria-pressed={live} title="Play or pause campus life" onClick={() => setLive(!live)}>{live ? 'Pause' : 'Play'}</button>
      <button className="btn ghost" aria-pressed={touring} onClick={() => (touring ? ctl.current?.stopTour() : ctl.current?.startTour())}>{touring ? 'Stop tour' : 'Tour'}</button>
      <label className="time">
        <span>{fmt(time)}</span>
        <input type="range" min={0} max={23.75} step={0.25} value={time} aria-label="Time of day" onChange={(e) => { setFollow(false); setTime(+e.target.value); }} />
      </label>
      <button className="btn ghost" aria-pressed={follow} title="Follow the real time in Hyderabad" onClick={() => setFollow(!follow)}>Now</button>
      <button className="btn ghost" title="Rebuild the map from the latest OpenStreetMap data" onClick={onUpdate}>Update map</button>
      <button className="btn ghost" onClick={onAbout}>About</button>
    </footer>
  );
}
