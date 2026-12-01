'use client';

import type { Selection } from '@/lib/campus/types';

export function InfoCard({ s, onClose, onFly }: { s: Selection; onClose: () => void; onFly: () => void }) {
  return (
    <section className="card" aria-live="polite">
      <button className="x" aria-label="Close" onClick={onClose}>×</button>
      <h2>{s.name}</h2>
      <dl>
        {s.facts.map(([k, v]) => (
          <div key={k} className="fact"><dt>{k}</dt><dd>{v}</dd></div>
        ))}
      </dl>
      {s.note && <p className="cnote">{s.note}</p>}
      <p className="links">
        <button className="linkbtn" onClick={onFly}>Fly here</button> · <a href={s.osmUrl} target="_blank" rel="noopener">View on OpenStreetMap</a>
      </p>
    </section>
  );
}
