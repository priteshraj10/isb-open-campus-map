// Shapes shared between the 3D controller (lib/campus/controller.js) and the React UI.

export interface View {
  name: string;
  osm?: string;
  target?: [number, number, number];
  distance?: number;
  pitch?: number;
  yaw?: number;
}

export interface CampusConfig {
  id: string;
  name: string;
  place: string;
  origin: [number, number];
  views: View[];
}

export interface Stats {
  buildings: number;
  trees: number;
  decor: number;
  pois: number;
  network_edges: number;
  triangles: number;
}

export interface Places {
  buildings: { i: number; name: string; height: number; onCampus: boolean }[];
  pois: { i: number; name: string; kind: string }[];
}

export interface Loaded {
  stats: Stats;
  traffic: { people?: number; cars?: number; bikes?: number };
  views: View[];
  places: Places;
}

export interface Selection {
  index: number;
  name: string;
  facts: [string, string][];
  note: string | null;
  osmUrl: string;
}

export interface RebuildResult {
  ms: number;
  stats: Stats;
  timestamp: string | null;
  /** Building changes on the ISB campus. */
  diff: { added: DiffPart; removed: DiffPart; renamed: DiffPart };
  bytes: number;
}

export interface DiffPart {
  count: number;
  text: string;
}

export interface DataInfo {
  timestamp: string | null;
  buildings: number;
  source: string;
}

export interface Layers {
  traffic: boolean;
  trees: boolean;
  decor: boolean;
  labels: boolean;
  pois: boolean;
}

/** The subset of CampusController the UI calls. */
export interface Controller {
  load(cfg: CampusConfig): Promise<void>;
  goView(i: number): void;
  goPoi(i: number): void;
  select(i: number | null, fly?: boolean): void;
  home(): void;
  zoom(k: number): void;
  rotate(deg: number): void;
  north(): void;
  toggleTopDown(): boolean;
  setTime(t: number): void;
  setLive(on: boolean): void;
  setSpeed(k: number): void;
  setLayers(l: Layers): void;
  setMeasuring(on: boolean): void;
  startTour(): void;
  stopTour(): void;
  shareUrl(): string;
  screenshot(): Promise<Blob | null>;
  rebuildFromOsm(text: string, status?: (msg: string) => void, source?: string): Promise<RebuildResult>;
  refreshFromOsm(status?: (msg: string) => void, signal?: AbortSignal): Promise<RebuildResult & { endpoint: string }>;
  resetToPublished(): Promise<void>;
  lastOsmBlob(): Blob | null;
  dataInfo(): DataInfo | null;
  dispose(): void;
}
