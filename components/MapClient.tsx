'use client';

import dynamic from 'next/dynamic';

// WebGL needs the browser: render the map on the client only.
const CampusMap = dynamic(() => import('./CampusMap'), { ssr: false });

export default function MapClient() {
  return <CampusMap />;
}
