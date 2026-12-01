'use client';

import { useEffect, useMemo, useState, type RefObject } from 'react';
import type { CampusConfig, Controller, Loaded } from '@/lib/campus/types';

export function Panel({ campus, loaded, ctl }: { campus: CampusConfig; loaded: Loaded | null; ctl: RefObject<Controller | null> }) {
  const [q, setQ] = useState('');
  const [collapsed, setCollapsed] = useState(false);
  useEffect(() => setCollapsed(window.innerWidth < 700), []);

  const list = useMemo(() => {
    if (!loaded) return null;
    const s = q.trim().toLowerCase();
    const match = (n: string) => !s || n.toLowerCase().includes(s);
    const b = loaded.places.buildings.filter((x) => match(x.name));
    return {
      campus: b.filter((x) => x.onCampus),
      near: b.filter((x) => !x.onCampus),
      pois: loaded.places.pois.filter((x) => match(x.name) || match(x.kind)),
    };
  }, [loaded, q]);

  const after = () => { if (window.innerWidth < 700) setCollapsed(true); };
  const st = loaded?.stats;

  return (
    <header className={`panel${collapsed ? ' collapsed' : ''}`}>
      <div className="head">
        <div className="brand">
          <h1>ISB Open Campus Map</h1>
          <p className="sub">{st ? `${campus.place} · ${st.buildings} buildings · ${st.trees.toLocaleString()} trees` : 'Opening campus…'}</p>
        </div>
        <button className="chip" aria-expanded={!collapsed} onClick={() => setCollapsed(!collapsed)}>{collapsed ? 'Show places' : 'Hide'}</button>
      </div>
      <div className="body">
        <div className="search">
          <input type="search" value={q} onChange={(e) => setQ(e.target.value)} placeholder="Find a building, amenity or court" autoComplete="off" aria-label="Find a place" />
        </div>
        <nav className="places" aria-label="Places">
          {loaded && !q && (
            <>
              <h3>Viewpoints</h3>
              {loaded.views.map((v, i) => (
                <button key={v.name} onClick={() => { ctl.current?.goView(i); after(); }}><span>{v.name}</span></button>
              ))}
            </>
          )}
          {list && list.campus.length > 0 && (
            <>
              <h3>{q ? 'On campus' : 'Campus buildings'} ({list.campus.length})</h3>
              {list.campus.slice(0, 160).map((b) => (
                <button key={b.i} onClick={() => { ctl.current?.select(b.i, true); after(); }}><span>{b.name}</span><small>{b.height.toFixed(0)} m</small></button>
              ))}
            </>
          )}
          {list && list.pois.length > 0 && (
            <>
              <h3>Amenities & sports ({list.pois.length})</h3>
              {list.pois.map((p) => (
                <button key={`p${p.i}`} onClick={() => { ctl.current?.goPoi(p.i); after(); }}><span>{p.name}</span><small>{p.kind}</small></button>
              ))}
            </>
          )}
          {list && list.near.length > 0 && (
            <>
              <h3>Nearby ({list.near.length})</h3>
              {list.near.slice(0, 60).map((b) => (
                <button key={b.i} onClick={() => { ctl.current?.select(b.i, true); after(); }}><span>{b.name}</span><small>{b.height.toFixed(0)} m</small></button>
              ))}
            </>
          )}
          {list && q && !list.campus.length && !list.near.length && !list.pois.length && <h3>No matches</h3>}
        </nav>
      </div>
    </header>
  );
}
