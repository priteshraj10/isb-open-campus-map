//! campus-core: OpenStreetMap → 3D campus scene.
//!
//! Frame (same convention as the Stanford Open Campus Map): metres, +X east, +Y up,
//! +Z south, origin at the campus `origin` from the config, at ground level.
//!
//! Modules: [`osm`] reads Overpass JSON, [`style`] maps tags to looks, [`geom`] builds
//! meshes, [`site`] answers "is this spot free?", [`network`] builds the traffic graph,
//! [`decor`] places generated scenery, [`pack`] writes the viewer's binary.

pub mod decor;
pub mod geom;
pub mod network;
pub mod osm;
pub mod pack;
pub mod scene;
pub mod site;
pub mod style;

pub use pack::pack;
pub use scene::{BuildingInfo, Label, Poi, Scene, Stats};

use decor::{Item, Rng};
use geom::{assemble_rings, bbox, circle, normalize_ring, Poly, P2};
use osm::{parse_len, Element, LatLon};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use style::{building_dims, hex, road_style, shade, Area, NET_WALK};

// ------------------------------------------------------------------ config

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct LevelRule {
    /// Matches when the building's OSM id equals this…
    #[serde(default)]
    pub id: Option<String>,
    /// …or its name contains this text.
    #[serde(default)]
    pub name_contains: Option<String>,
    pub levels: f32,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Landmark {
    /// OSM multipolygon whose first inner ring holds the landmark.
    pub osm: String,
    pub name: String,
    /// Drum radius as a fraction of the inner ring's half width.
    #[serde(default = "one")]
    pub radius_frac: f64,
    pub height: f32,
    #[serde(default)]
    pub dome: bool,
}
fn one() -> f64 {
    1.0
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Config {
    pub id: String,
    pub name: String,
    /// [lat, lon] of the scene origin.
    pub origin: [f64; 2],
    /// OSM id of the mapped campus outline, e.g. "w159299915".
    #[serde(default)]
    pub boundary: Option<String>,
    /// When the outline isn't mapped: OSM ids whose convex hull (plus `boundary_buffer` metres) approximates it.
    #[serde(default)]
    pub boundary_hull: Vec<String>,
    #[serde(default = "default_buffer")]
    pub boundary_buffer: f64,
    /// Facade colours (sRGB hex), picked per building.
    pub walls: Vec<String>,
    pub roof: String,
    #[serde(default = "default_seed")]
    pub seed: u64,
    #[serde(default = "one")]
    pub tree_density: f64,
    /// Ground colour inside the campus where OSM maps no land use.
    #[serde(default = "default_campus_ground")]
    pub campus_ground: String,
    /// Estimated storeys for buildings OSM gives no height for.
    #[serde(default)]
    pub levels: Vec<LevelRule>,
    /// Display names for unnamed OSM features (from public sources).
    #[serde(default)]
    pub names: BTreeMap<String, String>,
    #[serde(default)]
    pub landmarks: Vec<Landmark>,
    /// Boulder clusters per 1000 m² of open campus ground.
    #[serde(default)]
    pub boulders: f64,
}
fn default_buffer() -> f64 {
    25.0
}
fn default_seed() -> u64 {
    7
}
fn default_campus_ground() -> String {
    "#bdb58a".into()
}

pub fn config_from_json(s: &str) -> Result<Config, String> {
    serde_json::from_str(s).map_err(|e| format!("config: {e}"))
}

// ------------------------------------------------------------------ projection

struct Frame {
    lat0: f64,
    lon0: f64,
    kx: f64,
    kn: f64,
}
impl Frame {
    fn new(lat0: f64, lon0: f64) -> Self {
        let r = 6_378_137.0f64;
        let d = std::f64::consts::PI / 180.0;
        Frame {
            lat0,
            lon0,
            kx: r * d * (lat0 * d).cos(),
            kn: r * d,
        }
    }
    fn p(&self, ll: LatLon) -> P2 {
        [
            (ll.lon - self.lon0) * self.kx,
            -(ll.lat - self.lat0) * self.kn,
        ]
    }
    fn line(&self, pts: &[LatLon]) -> Vec<P2> {
        pts.iter().map(|&l| self.p(l)).collect()
    }
}

fn polys_of(e: &Element, f: &Frame) -> Vec<Poly> {
    match e.kind.as_str() {
        "way" => {
            let pts = e.points();
            if pts.len() < 4 {
                return vec![];
            }
            let r = f.line(&pts);
            let (a, b) = (r[0], r[r.len() - 1]);
            if (a[0] - b[0]).abs() > 0.05 || (a[1] - b[1]).abs() > 0.05 {
                return vec![];
            }
            Poly::new(r, vec![]).into_iter().collect()
        }
        "relation" => {
            let seg = |role: &str| -> Vec<Vec<P2>> {
                e.members
                    .iter()
                    .filter(|m| {
                        m.kind == "way"
                            && (m.role == role || (role == "outer" && m.role.is_empty()))
                    })
                    .map(|m| f.line(&m.geometry.iter().flatten().copied().collect::<Vec<_>>()))
                    .collect()
            };
            let mut out: Vec<Poly> = assemble_rings(seg("outer"))
                .into_iter()
                .filter_map(|o| Poly::new(o, vec![]))
                .collect();
            for h in assemble_rings(seg("inner")) {
                if let Some(hp) = Poly::new(h.clone(), vec![]) {
                    let c = hp.outer[0];
                    if let Some(o) = out.iter_mut().find(|o| o.contains(c)) {
                        o.holes.push(normalize_ring(h, false));
                    }
                }
            }
            out
        }
        _ => vec![],
    }
}

fn hash01(id: i64, salt: u64) -> f32 {
    Rng((id as u64).wrapping_mul(31).wrapping_add(salt)).next() as f32
}

/// Line markings drawn on the road layer.
fn dashes(line: &[P2], dash: f64, gap: f64) -> Vec<[P2; 2]> {
    let mut out = Vec::new();
    let mut acc = 0.0;
    for s in line.windows(2) {
        let (a, b) = (s[0], s[1]);
        let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let mut t = 0.0;
        while t < l {
            let phase = (acc + t) % (dash + gap);
            if phase < dash {
                let k0 = t / l;
                let k1 = ((t + dash - phase) / l).min(1.0);
                out.push([
                    [a[0] + (b[0] - a[0]) * k0, a[1] + (b[1] - a[1]) * k0],
                    [a[0] + (b[0] - a[0]) * k1, a[1] + (b[1] - a[1]) * k1],
                ]);
                t += dash - phase;
            } else {
                t += dash + gap - phase;
            }
        }
        acc += l;
    }
    out
}

// ------------------------------------------------------------------ build

pub fn build(osm_json: &str, cfg: &Config) -> Result<Scene, String> {
    let doc = osm::parse(osm_json)?;
    let f = Frame::new(cfg.origin[0], cfg.origin[1]);
    let walls: Vec<[f32; 3]> = cfg.walls.iter().map(|s| hex(s)).collect();
    let walls = if walls.is_empty() {
        vec![hex("#c99a74")]
    } else {
        walls
    };
    let roof = hex(&cfg.roof);
    let mut sc = Scene {
        osm_timestamp: doc.timestamp(),
        ..Scene::default()
    };
    let mut rng = Rng(cfg.seed);

    // Campus outline
    let mut boundary: Vec<Poly> = Vec::new();
    if let Some(bid) = &cfg.boundary {
        if let Some(e) = doc.elements.iter().find(|e| &e.short_id() == bid) {
            boundary = polys_of(e, &f);
        }
    }
    if boundary.is_empty() && !cfg.boundary_hull.is_empty() {
        let mut pts: Vec<P2> = Vec::new();
        for e in doc
            .elements
            .iter()
            .filter(|e| cfg.boundary_hull.contains(&e.short_id()))
        {
            if let (Some(lat), Some(lon)) = (e.lat, e.lon) {
                pts.push(f.p(LatLon { lat, lon }));
            }
            pts.extend(f.line(&e.points()));
        }
        let hull = geom::convex_hull(pts);
        if let Some(p) = Poly::new(hull.clone(), vec![]) {
            let c = p.centroid();
            let grown = hull
                .iter()
                .map(|q| {
                    let (dx, dz) = (q[0] - c[0], q[1] - c[1]);
                    let d = (dx * dx + dz * dz).sqrt().max(1e-6);
                    [
                        c[0] + dx * (1.0 + cfg.boundary_buffer / d),
                        c[1] + dz * (1.0 + cfg.boundary_buffer / d),
                    ]
                })
                .collect();
            boundary = Poly::new(grown, vec![]).into_iter().collect();
            sc.boundary_approximate = true;
        }
    }
    sc.boundary = boundary
        .iter()
        .map(|p| p.outer.iter().map(|q| [q[0] as f32, q[1] as f32]).collect())
        .collect();
    let in_campus = |p: P2| boundary.is_empty() || boundary.iter().any(|q| q.contains(p));

    // Land cover
    let mut areas: Vec<(Area, Poly, String)> = Vec::new();
    for e in doc
        .elements
        .iter()
        .filter(|e| !e.tags.contains_key("building"))
    {
        if let Some(a) = Area::of(e) {
            for p in polys_of(e, &f) {
                areas.push((a, p, e.short_id()));
            }
        }
    }
    for p in &boundary {
        if !areas
            .iter()
            .any(|(a, q, _)| *a == Area::Campus && (q.area() - p.area()).abs() < 1.0)
        {
            areas.push((Area::Campus, p.clone(), String::new()));
        }
    }
    areas.sort_by(|a, b| {
        a.0.style()
            .0
            .partial_cmp(&b.0.style().0)
            .unwrap()
            .then(b.1.area().partial_cmp(&a.1.area()).unwrap())
    });

    // World bounds
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut grow = |bb: [f64; 4]| {
        b[0] = b[0].min(bb[0]);
        b[1] = b[1].min(bb[1]);
        b[2] = b[2].max(bb[2]);
        b[3] = b[3].max(bb[3]);
    };
    if !boundary.is_empty() {
        boundary.iter().for_each(|p| grow(p.bbox()));
    } else {
        for e in &doc.elements {
            let pts = e.points();
            if !pts.is_empty() {
                grow(bbox(&f.line(&pts)));
            }
        }
    }
    if b[0] > b[2] {
        b = [-500.0, -500.0, 500.0, 500.0];
    }
    sc.bounds = [b[0] as f32, b[1] as f32, b[2] as f32, b[3] as f32];
    let m = 600.0;
    let world = [b[0] - m, b[1] - m, b[2] + m, b[3] + m];

    // Ground
    let base = Poly::new(
        vec![
            [world[0], world[1]],
            [world[2], world[1]],
            [world[2], world[3]],
            [world[0], world[3]],
        ],
        vec![],
    )
    .unwrap();
    sc.ground.flat(&base, 0.0, hex("#cbb894"), -1.0);
    for (a, p, _) in &areas {
        let (y, mut c) = a.style();
        if *a == Area::Campus {
            c = hex(&cfg.campus_ground);
        }
        if sc.ground.flat(p, y, c, -1.0) {
            sc.stats.areas += 1;
        }
        if let Area::Pitch(_) = a {
            for l in decor::court_lines(p) {
                sc.ground.ribbon(&l, 0.12, y + 0.01, hex("#f1efe6"));
            }
        }
        if *a == Area::Pool {
            // pool coping
            sc.ground.ribbon(
                &[p.outer.clone(), vec![p.outer[0]]].concat(),
                1.2,
                y - 0.005,
                hex("#e8e1d2"),
            );
        }
    }
    for p in boundary.iter().filter(|_| !sc.boundary_approximate) {
        let mut r = p.outer.clone();
        r.reverse();
        sc.ground.walls(&p.outer, 0.0, 1.8, hex("#b38b6d"));
        sc.ground.walls(&r, 0.0, 1.8, hex("#b38b6d"));
    }

    // Roads, markings and the traffic network
    let mut roads: Vec<(Vec<P2>, f64, u8)> = Vec::new();
    for e in doc.elements.iter().filter(|e| e.kind == "way") {
        let Some(rs) = road_style(e) else { continue };
        let line = f.line(&e.points());
        if line.len() < 2 {
            continue;
        }
        sc.roads.ribbon(&line, rs.width as f32, rs.y, rs.color);
        if rs.width >= 5.0 && rs.net != NET_WALK {
            for d in dashes(&line, 3.0, 6.0) {
                sc.roads.ribbon(&d, 0.18, rs.y + 0.01, hex("#e8e2d0"));
            }
        }
        let inside = |p: P2| {
            p[0] > world[0] + 50.0
                && p[0] < world[2] - 50.0
                && p[1] > world[1] + 50.0
                && p[1] < world[3] - 50.0
        };
        sc.network.add(&line, rs.net, rs.width, inside);
        roads.push((line, rs.width, rs.net));
        sc.stats.roads += 1;
    }

    // Buildings
    let mut bpolys: Vec<Poly> = Vec::new();
    let mut roof_decor: Vec<Item> = Vec::new();
    for e in doc
        .elements
        .iter()
        .filter(|e| e.tags.contains_key("building") && !e.is("building", "no") && e.kind != "node")
    {
        let sid = e.short_id();
        let name = cfg
            .names
            .get(&sid)
            .cloned()
            .or_else(|| e.tag("name").or(e.tag("name:en")).map(str::to_string));
        for p in polys_of(e, &f) {
            let area = p.area();
            let rule = cfg.levels.iter().find(|r| {
                r.id.as_deref() == Some(sid.as_str())
                    || r.name_contains
                        .as_deref()
                        .is_some_and(|t| name.as_deref().is_some_and(|n| n.contains(t)))
            });
            let d = building_dims(e, area, rule.map(|r| r.levels));
            let k = (hash01(e.id, 3) * walls.len() as f32) as usize % walls.len();
            let mut wall = shade(walls[k], 0.93 + hash01(e.id, 9) * 0.12);
            if let Some(c) = e.tag("building:colour").filter(|c| c.starts_with('#')) {
                wall = hex(c);
            }
            let canopy = matches!(d.kind.as_str(), "roof" | "carport" | "canopy");
            if canopy {
                wall = hex("#d8d4cc");
            }
            let rf = e
                .tag("roof:colour")
                .filter(|c| c.starts_with('#'))
                .map(hex)
                .unwrap_or(shade(roof, 0.96 + hash01(e.id, 5) * 0.08));
            let vstart = sc.buildings.vcount();
            let istart = sc.buildings.idx.len() as u32;
            sc.buildings.walls(&p.outer, d.min_height, d.height, wall);
            for hole in &p.holes {
                sc.buildings.walls(hole, d.min_height, d.height, wall);
            }
            sc.buildings.flat(&p, d.height, rf, -2.0);
            if !canopy && d.height > 5.0 {
                // parapet: a 0.9 m lip, faced on both sides
                let top = d.height + 0.9;
                let mut inner = p.outer.clone();
                inner.reverse();
                sc.buildings
                    .walls_flagged(&p.outer, d.height, top, shade(wall, 1.04));
                sc.buildings
                    .walls_flagged(&inner, d.height, top, shade(rf, 0.92));
            }
            if d.min_height > 0.0 {
                sc.buildings
                    .flat_dir(&p, d.min_height, shade(wall, 0.7), -2.0, -1.0);
            }
            if !canopy {
                decor::rooftops(
                    &p,
                    d.height,
                    in_campus(p.centroid()),
                    &mut rng,
                    &mut roof_decor,
                );
            }
            let c = p.centroid();
            let bb = p.bbox();
            let idx = sc.info.len() as u32;
            let icount = sc.buildings.idx.len() as u32 - istart;
            sc.tri_owner
                .extend(std::iter::repeat_n(idx, icount as usize / 3));
            if let Some(n) = &name {
                sc.labels.push(Label {
                    name: n.clone(),
                    kind: d.kind.clone(),
                    pos: [c[0] as f32, d.height + 4.0, c[1] as f32],
                    rank: area as f32,
                    building: Some(idx),
                });
            }
            sc.info.push(BuildingInfo {
                id: sid.clone(),
                name: name.clone(),
                kind: d.kind,
                height: d.height,
                min_height: d.min_height,
                levels: d.levels,
                mapped: d.mapped,
                modelled: false,
                center: [c[0] as f32, c[1] as f32],
                area: area as f32,
                bounds: [bb[0] as f32, bb[1] as f32, bb[2] as f32, bb[3] as f32],
                vstart,
                vcount: sc.buildings.vcount() - vstart,
                istart,
                icount,
                tags: e.tags.clone(),
            });
            bpolys.push(p);
        }
    }

    // Modelled landmarks (e.g. the atrium drum inside the Academic Centre courtyard)
    for lm in &cfg.landmarks {
        let Some(e) = doc.elements.iter().find(|e| e.short_id() == lm.osm) else {
            continue;
        };
        let Some(hole) = polys_of(e, &f).into_iter().flat_map(|p| p.holes).next() else {
            continue;
        };
        let hp = Poly::new(hole, vec![]).unwrap();
        let c = hp.centroid();
        let bb = hp.bbox();
        let r = ((bb[2] - bb[0]).min(bb[3] - bb[1]) / 2.0) * lm.radius_frac;
        let ring = circle(c, r, 48);
        let wall = shade(walls[0], 1.02);
        let vstart = sc.buildings.vcount();
        let istart = sc.buildings.idx.len() as u32;
        sc.buildings.walls(&ring, 0.0, lm.height, wall);
        let disk = Poly::new(ring.clone(), vec![]).unwrap();
        if lm.dome {
            let rim = Poly::new(ring.clone(), vec![circle(c, r * 0.78, 48)]).unwrap();
            sc.buildings.flat(&rim, lm.height, shade(roof, 0.95), -2.0);
            sc.buildings.walls_flagged(
                &circle(c, r * 0.78, 48),
                lm.height,
                lm.height + 2.2,
                shade(wall, 0.9),
            );
            sc.buildings.dome(
                c,
                r * 0.78,
                lm.height + 2.2,
                (r * 0.32) as f32,
                hex("#9fc3cf"),
                48,
                8,
            );
        } else {
            sc.buildings.flat(&disk, lm.height, roof, -2.0);
        }
        let idx = sc.info.len() as u32;
        let icount = sc.buildings.idx.len() as u32 - istart;
        sc.tri_owner
            .extend(std::iter::repeat_n(idx, icount as usize / 3));
        sc.labels.push(Label {
            name: lm.name.clone(),
            kind: "landmark".into(),
            pos: [c[0] as f32, lm.height + 10.0, c[1] as f32],
            rank: 1.0e6,
            building: Some(idx),
        });
        sc.info.push(BuildingInfo {
            id: format!("{}-drum", lm.osm),
            name: Some(lm.name.clone()),
            kind: "landmark".into(),
            height: lm.height,
            min_height: 0.0,
            levels: None,
            mapped: false,
            modelled: true,
            center: [c[0] as f32, c[1] as f32],
            area: disk.area() as f32,
            bounds: [
                (c[0] - r) as f32,
                (c[1] - r) as f32,
                (c[0] + r) as f32,
                (c[1] + r) as f32,
            ],
            vstart,
            vcount: sc.buildings.vcount() - vstart,
            istart,
            icount,
            tags: BTreeMap::new(),
        });
    }
    sc.stats.buildings = sc.info.len();

    // Labels and points of interest
    for e in &doc.elements {
        if e.tags.contains_key("building")
            || e.tags.contains_key("highway")
            || Some(e.short_id()) == cfg.boundary
        {
            continue;
        }
        let sid = e.short_id();
        let name = cfg
            .names
            .get(&sid)
            .cloned()
            .or_else(|| e.tag("name").map(str::to_string));
        let kind = e
            .tag("amenity")
            .or(e.tag("leisure"))
            .or(e.tag("natural"))
            .or(e.tag("landuse"))
            .or(e.tag("shop"))
            .unwrap_or("place")
            .to_string();
        if matches!(kind.as_str(), "university" | "college") {
            continue;
        }
        let (pos, rank) = if let (Some(lat), Some(lon)) = (e.lat, e.lon) {
            let p = f.p(LatLon { lat, lon });
            ([p[0] as f32, 0.0, p[1] as f32], 50.0)
        } else if let Some(p) = polys_of(e, &f).into_iter().next() {
            let c = p.centroid();
            ([c[0] as f32, 0.0, c[1] as f32], p.area() as f32 * 0.5)
        } else {
            continue;
        };
        if pos[0] < world[0] as f32
            || pos[0] > world[2] as f32
            || pos[2] < world[1] as f32
            || pos[2] > world[3] as f32
        {
            continue;
        }
        let poi_kind = match (e.tag("amenity"), e.tag("leisure"), e.tag("sport")) {
            (
                Some(
                    a @ ("atm" | "pharmacy" | "parking" | "bicycle_parking" | "bus_station"
                    | "cafe" | "restaurant" | "fuel" | "fountain" | "bank" | "hospital"
                    | "clinic" | "library" | "conference_centre" | "fast_food"),
                ),
                _,
                _,
            ) => Some(a.to_string()),
            (_, Some("swimming_pool"), _) => Some("swimming_pool".into()),
            (_, Some("pitch"), Some(s)) => Some(s.to_string()),
            (_, Some("pitch"), None) => Some("pitch".into()),
            _ => None,
        };
        if let Some(k) = poi_kind {
            if in_campus([pos[0] as f64, pos[2] as f64]) || name.is_some() {
                sc.pois.push(Poi {
                    kind: k,
                    name: name.clone(),
                    pos: [pos[0], 3.0, pos[2]],
                    osm: sid.clone(),
                });
            }
        }
        if let Some(n) = name {
            sc.labels.push(Label {
                name: n,
                kind,
                pos: [pos[0], if e.lat.is_some() { 6.0 } else { 4.0 }, pos[2]],
                rank,
                building: None,
            });
        }
    }
    sc.labels
        .sort_by(|a, b| b.rank.partial_cmp(&a.rank).unwrap());
    sc.stats.pois = sc.pois.len();

    // Placement index
    let blockers: Vec<Poly> = areas
        .iter()
        .filter(|(a, _, _)| a.blocks())
        .map(|(_, p, _)| p.clone())
        .collect();
    let road_widths: Vec<(Vec<P2>, f64)> = roads.iter().map(|(l, w, _)| (l.clone(), *w)).collect();
    let site = site::Site::new(
        world,
        boundary.clone(),
        bpolys.clone(),
        &road_widths,
        blockers,
    );

    // Scenery
    let mut items = roof_decor;
    let campus_roads: Vec<_> = roads
        .iter()
        .filter(|(l, _, _)| l.iter().any(|p| site.in_campus(*p)))
        .cloned()
        .collect();
    decor::street_furniture(&site, &campus_roads, &mut rng, &mut items);
    for (a, p, _) in &areas {
        if *a == Area::Paved && site.in_campus(p.centroid()) {
            decor::parking(p, &mut rng, &mut items);
        }
    }
    if cfg.boulders > 0.0 {
        let zones: Vec<(Poly, f64)> = areas
            .iter()
            .filter(|(a, _, _)| matches!(a, Area::Campus | Area::Wood | Area::Grass | Area::Dirt))
            .map(|(a, p, _)| {
                (
                    p.clone(),
                    cfg.boulders * if *a == Area::Wood { 1.6 } else { 1.0 },
                )
            })
            .collect();
        decor::boulders(&site, &zones, &mut rng, &mut items);
    }
    for e in doc
        .elements
        .iter()
        .filter(|e| e.is("natural", "rock") || e.is("natural", "stone"))
    {
        if let (Some(lat), Some(lon)) = (e.lat, e.lon) {
            let p = f.p(LatLon { lat, lon });
            items.push(Item {
                kind: decor::BOULDER,
                pos: [p[0] as f32, -0.4, p[1] as f32],
                rot: 0.0,
                scale: [3.0, 2.0, 3.0],
            });
        }
    }
    sc.stats.decor = items.len();
    sc.decor = items;

    // Trees
    let mut trees: Vec<[f32; 6]> = Vec::new();
    fn push_tree(trees: &mut Vec<[f32; 6]>, p: P2, rng: &mut Rng, kind: Option<f32>, scale: f32) {
        let k = kind.unwrap_or_else(|| {
            let r = rng.next();
            if r < 0.72 {
                0.0
            } else if r < 0.9 {
                1.0
            } else {
                2.0
            }
        });
        let s = scale * (0.75 + rng.next() as f32 * 0.6);
        trees.push([
            p[0] as f32,
            0.0,
            p[1] as f32,
            s,
            k,
            rng.next() as f32 * 2.0 - 1.0,
        ]);
    }
    let boulder_spots: Vec<P2> = sc
        .decor
        .iter()
        .filter(|d| d.kind == decor::BOULDER)
        .map(|d| [d.pos[0] as f64, d.pos[2] as f64])
        .collect();
    let near_boulder = |p: P2| {
        boulder_spots
            .iter()
            .any(|b| (b[0] - p[0]).abs() < 4.0 && (b[1] - p[1]).abs() < 4.0)
    };
    for e in &doc.elements {
        if e.is("natural", "tree") {
            if let (Some(lat), Some(lon)) = (e.lat, e.lon) {
                let p = f.p(LatLon { lat, lon });
                let s = e
                    .tag("height")
                    .and_then(parse_len)
                    .map(|h| h / 9.0)
                    .unwrap_or(1.0);
                push_tree(&mut trees, p, &mut rng, None, s.clamp(0.5, 2.5));
                sc.stats.osm_trees += 1;
            }
        } else if e.is("natural", "tree_row") {
            let line = f.line(&e.points());
            for s in line.windows(2) {
                let l = ((s[1][0] - s[0][0]).powi(2) + (s[1][1] - s[0][1]).powi(2)).sqrt();
                let n = (l / 8.0).ceil() as usize;
                for i in 0..n {
                    let t = i as f64 / n as f64;
                    push_tree(
                        &mut trees,
                        [
                            s[0][0] + (s[1][0] - s[0][0]) * t,
                            s[0][1] + (s[1][1] - s[0][1]) * t,
                        ],
                        &mut rng,
                        None,
                        1.0,
                    );
                }
            }
        }
    }
    for (line, w, net) in &roads {
        if *w < 4.5 || *net == NET_WALK {
            continue;
        }
        for s in line.windows(2) {
            let (a, bq) = (s[0], s[1]);
            let (dx, dz) = (bq[0] - a[0], bq[1] - a[1]);
            let l = (dx * dx + dz * dz).sqrt();
            if l < 1.0 {
                continue;
            }
            let (nx, nz) = (-dz / l, dx / l);
            let off = w / 2.0 + 3.2;
            let mut t = 5.0 + rng.next() * 4.0;
            while t < l - 3.0 {
                for side in [-1.0, 1.0] {
                    let p = [
                        a[0] + dx * t / l + nx * off * side,
                        a[1] + dz * t / l + nz * off * side,
                    ];
                    if site.in_campus(p)
                        && site.free(p, 2.0)
                        && rng.next() < 0.85 * cfg.tree_density.min(1.0)
                    {
                        let k = if rng.next() < 0.3 { 1.0 } else { 0.0 };
                        push_tree(&mut trees, p, &mut rng, Some(k), 1.05);
                    }
                }
                t += 10.0 + rng.next() * 4.0;
            }
        }
    }
    for (a, p, _) in &areas {
        let d = a.tree_density() * cfg.tree_density;
        if d <= 0.0 {
            continue;
        }
        let n = ((p.area() / 1000.0) * d) as usize;
        let bb = p.bbox();
        let (mut placed, mut tries) = (0, 0);
        while placed < n && tries < n * 6 && trees.len() < 80_000 {
            tries += 1;
            let q = [
                bb[0] + rng.next() * (bb[2] - bb[0]),
                bb[1] + rng.next() * (bb[3] - bb[1]),
            ];
            if !p.contains(q) || !site.free(q, 1.5) || near_boulder(q) {
                continue;
            }
            if *a != Area::Campus && !boundary.is_empty() && !site.in_campus(q) && rng.next() < 0.6
            {
                continue;
            }
            push_tree(
                &mut trees,
                q,
                &mut rng,
                None,
                if *a == Area::Wood { 0.9 } else { 1.0 },
            );
            placed += 1;
        }
    }
    let outside_n = (((world[2] - world[0]) * (world[3] - world[1])) / 1000.0
        * 0.5
        * cfg.tree_density) as usize;
    for _ in 0..outside_n.min(16_000) {
        let q = [
            world[0] + rng.next() * (world[2] - world[0]),
            world[1] + rng.next() * (world[3] - world[1]),
        ];
        if !site.in_campus(q) && site.free(q, 1.5) {
            push_tree(&mut trees, q, &mut rng, None, 0.9);
        }
    }
    sc.stats.trees = trees.len();
    sc.trees = trees.into_iter().flatten().collect();
    sc.stats.triangles = (sc.buildings.idx.len() + sc.ground.idx.len() + sc.roads.idx.len()) / 3;
    sc.stats.network_nodes = sc.network.nodes.len();
    sc.stats.network_edges = sc.network.edges.len();
    Ok(sc)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        config_from_json(r##"{"id":"t","name":"t","origin":[0,0],"walls":["#aa8866"],"roof":"#999999","seed":1,"tree_density":0}"##).unwrap()
    }

    #[test]
    fn square_building() {
        let osm = r#"{"elements":[{"type":"way","id":1,"tags":{"building":"yes","name":"Test","building:levels":"2"},
          "geometry":[{"lat":0,"lon":0},{"lat":0,"lon":0.0002},{"lat":0.0002,"lon":0.0002},{"lat":0.0002,"lon":0},{"lat":0,"lon":0}]}]}"#;
        let s = build(osm, &cfg()).unwrap();
        assert_eq!(s.info.len(), 1);
        assert!((s.info[0].height - 8.2).abs() < 0.01);
        assert!(s.info[0].mapped);
        assert_eq!(s.tri_owner.len() * 3, s.buildings.idx.len());
        assert_eq!(s.labels[0].name, "Test");
        assert!(s
            .buildings
            .nrm
            .chunks(3)
            .all(|n| (n[0] * n[0] + n[1] * n[1] + n[2] * n[2] - 1.0).abs() < 1e-4));
    }

    #[test]
    fn roads_feed_the_network_and_pois_are_found() {
        let osm = r#"{"elements":[
          {"type":"way","id":2,"tags":{"highway":"service"},"geometry":[{"lat":0,"lon":0},{"lat":0,"lon":0.001}]},
          {"type":"way","id":3,"tags":{"highway":"footway"},"geometry":[{"lat":0,"lon":0.001},{"lat":0.001,"lon":0.001}]},
          {"type":"node","id":4,"lat":0.0005,"lon":0.0005,"tags":{"amenity":"atm"}}]}"#;
        let s = build(osm, &cfg()).unwrap();
        assert!(s.network.edges.len() >= 4);
        assert!(s.network.edges.iter().any(|e| e.class == NET_WALK));
        assert_eq!(s.pois.len(), 1);
        assert_eq!(s.pois[0].kind, "atm");
    }

    #[test]
    fn pack_starts_with_magic() {
        let s = build(r#"{"elements":[]}"#, &cfg()).unwrap();
        let b = pack(&s);
        assert_eq!(&b[0..4], b"ISB2");
    }

    #[test]
    fn keeps_the_osm_timestamp() {
        let s = build(
            r#"{"osm3s":{"timestamp_osm_base":"2026-12-01T09:19:29Z"},"elements":[]}"#,
            &cfg(),
        )
        .unwrap();
        assert_eq!(s.osm_timestamp.as_deref(), Some("2026-12-01T09:19:29Z"));
        assert!(s.meta_json(&cfg()).contains("2026-12-01T09:19:29Z"));
    }

    #[test]
    fn dash_pattern() {
        let d = dashes(&[[0.0, 0.0], [90.0, 0.0]], 3.0, 6.0);
        assert_eq!(d.len(), 10);
    }
}
