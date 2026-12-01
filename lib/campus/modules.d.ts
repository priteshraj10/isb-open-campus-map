// The 3D engine modules are plain JavaScript (lib/campus/*.js); the UI talks to them through
// the typed `Controller` interface in ./types.ts.
declare module '@/lib/campus/controller.js' {
  export const CampusController: new (els: { canvas: HTMLCanvasElement; labels: HTMLElement; minimap: HTMLCanvasElement }, events: Record<string, unknown>) => unknown;
}
