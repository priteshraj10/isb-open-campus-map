# ISB Open Campus Map

An open, to-scale 3D model of the **Indian School of Business** campuses in **Hyderabad** and **Mohali** that you can explore in the browser. It's built entirely from [OpenStreetMap](https://www.openstreetmap.org), with a geometry engine written in Rust.

Inspired by the [Stanford Open Campus Map](https://huggingface.co/datasets/Alexanderyue/stanford-open-campus-map) ([map.stanfood.live](https://map.stanfood.live)). This project follows that dataset's conventions: metres, +X east / +Y up / +Z south, one glTF node per building named `w<osm id>-<name>`, and `metadata/{buildings,frame,release}.json`.

> Unofficial. Not affiliated with or endorsed by the Indian School of Business.

## What you get

- **Viewer** (`web/`): fly around either campus, search buildings, click one for its details, play a guided tour, and drag the time-of-day slider to move the sun and shadows.
- **Rust engine** (`crates/campus-core`): turns Overpass JSON into meshes. It extrudes footprints with holes (earcut), builds flat roof slabs and canopy undersides, lays ground cover by land use, makes road ribbons with round joins and centre dashes, and places trees from OSM plus rule-based scattering that avoids buildings, roads, water and pitches.
- **Baker** (`crates/campus-bake`): runs the engine natively and writes
  - `web/data/<campus>/scene.bin`, a compact binary (int16 positions, int8 normals, uint8 colours) that the browser uploads straight to the GPU, with no parsing or meshing at load time;
  - `dataset/<campus>/`: `buildings.glb`, `ground.glb`, `trees-instances.csv` and `metadata/`, an open dataset you can use in Blender, Unity, Godot or three.js.
- **WebAssembly build** (`crates/campus-wasm`): the same engine in the browser. In the viewer, **About → Rebuild from an OSM file** re-meshes a campus from a fresh export in tens of milliseconds.

| Campus | Buildings | Trees | Triangles | Native build |
|---|---:|---:|---:|---:|
| ISB Hyderabad | 992 | 14,411 | 61,800 | ~80 ms |
| ISB Mohali | 42 | 4,142 | 40,010 | ~7 ms |

## Why it's smooth

- Geometry is baked by Rust ahead of time, so loading is one `fetch` and three GPU uploads (~2.4 MB for Hyderabad).
- Each layer is a single merged mesh, and trees are instanced (3 draw calls for ~14k trees).
- The renderer draws **only when something changes**: camera movement, a flight, or a time change. The page sits idle at 0% GPU otherwise.
- Shadow maps re-render only when the sun moves.
- Labels use cheap screen-space collision and are capped per frame.

## Run it locally

```sh
# Bake the viewer bundle and the open dataset (needs Rust)
cargo run --release -p campus-bake -- web/campuses.json --web web/data --out dataset

# Optional: the in-browser Rust engine
rustup target add wasm32-unknown-unknown
cargo install wasm-pack
wasm-pack build crates/campus-wasm --release --target web --out-dir ../../web/pkg --no-typescript

# Serve
cd web && python3 -m http.server 8000   # open http://localhost:8000/#hyderabad
```

## Update the map data

```sh
python3 scripts/fetch_osm.py          # refreshes data/osm/*.json from Overpass
cargo run --release -p campus-bake -- web/campuses.json --web web/data
```

Campus settings (origin, boundary, facade palette, viewpoints) live in `web/campuses.json`.

## Known gaps

- **ISB Mohali buildings aren't mapped in OpenStreetMap yet.** Only the roads, parking and sports pitches appear, and the campus outline is approximated from the convex hull of the mapped internal roads (drawn dashed). Trace the buildings on [openstreetmap.org](https://www.openstreetmap.org/#map=17/30.6685/76.7265), run the fetch script, and they'll show up.
- Heights come from OSM `height` / `building:levels` where mapped; otherwise they're estimated from building type and footprint, and the info card marks them "est.".
- Facades, roofs and trees are generic and rule-based; they aren't modelled from photos.

## Deploy

`.github/workflows/pages.yml` tests the engine, bakes both campuses, builds the WebAssembly engine, zips the open dataset and publishes `web/` to GitHub Pages. Enable it under **Settings → Pages → Source: GitHub Actions**.

## Deploy on Vercel

`vercel.json` and `scripts/vercel-build.sh` let Vercel build the project: they install Rust, re-bake both campuses and build the WebAssembly engine, then serve `web/`. Import the repo at [vercel.com/new](https://vercel.com/new) and keep the defaults (Framework: Other). Every push to `main` redeploys.

## Licences

- Code: MIT (`LICENSE`).
- Map data and the derived dataset (`data/osm`, `web/data`, `dataset/`): © OpenStreetMap contributors, [ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/) (`DATA-LICENSE.md`). Any produced work must credit "© OpenStreetMap contributors".
- three.js (vendored in `web/vendor`): MIT.
