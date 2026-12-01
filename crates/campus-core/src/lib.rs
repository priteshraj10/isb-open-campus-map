//! campus-core: OpenStreetMap → 3D campus scene.
//!
//! Frame (same convention as the Stanford Open Campus Map): metres, +X east, +Y up,
//! +Z south, origin at the campus `origin` given in the config, at ground level.

pub mod geom;
pub mod osm;

use geom::{assemble_rings, bbox, seg_dist, Mesh, Poly, P2};
use osm::{parse_len, Element, LatLon};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Config {
    pub id: String,
    pub name: String,
    /// [lat, lon] of the scene origin.
    pub origin: [f64; 2],
    /// OSM relation/way id of the campus boundary, e.g. "r4853123".
    #[serde(default)]
    pub boundary: Option<String>,
    /// When the campus has no mapped outline: OSM ids whose convex hull (plus
    /// `boundary_buffer` metres) approximates it. The viewer marks it as approximate.
    #[serde(default)]
    pub boundary_hull: Vec<String>,
    #[serde(default = "default_buffer")]
    pub boundary_buffer: f64,
    /// Facade colours (sRGB hex), picked per building.
    pub walls: Vec<String>,
    pub roof: String,
    #[serde(default = "default_seed")]
    pub seed: u64,
    #[serde(default = "default_tree_density")]
    pub tree_density: f64,
    /// Ground colour inside the campus where OSM maps no land use.
    #[serde(default = "default_campus_ground")]
    pub campus_ground: String,
}
fn default_campus_ground() -> String {
    "#c9c49a".into()
}
fn default_buffer() -> f64 {
    25.0
}
fn default_seed() -> u64 {
    7
}
fn default_tree_density() -> f64 {
    1.0
}

#[derive(Serialize, Clone, Debug)]
pub struct BuildingInfo {
    pub id: String,
    pub name: Option<String>,
    pub kind: String,
    pub height: f32,
    pub min_height: f32,
    pub levels: Option<f32>,
    pub center: [f32; 2],
    pub area: f32,
    pub bounds: [f32; 4],
    /// Vertex and index ranges inside `Scene::buildings`.
    pub vstart: u32,
    pub vcount: u32,
    pub istart: u32,
    pub icount: u32,
    pub tags: std::collections::BTreeMap<String, String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Label {
    pub name: String,
    pub kind: String,
    pub pos: [f32; 3],
    pub rank: f32,
    pub building: Option<u32>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Stats {
    pub buildings: usize,
    pub roads: usize,
    pub areas: usize,
    pub trees: usize,
    pub osm_trees: usize,
    pub triangles: usize,
}

#[derive(Default)]
pub struct Scene {
    pub buildings: Mesh,
    /// For each building triangle, the index into `info`.
    pub tri_owner: Vec<u32>,
    pub ground: Mesh,
    pub roads: Mesh,
    /// Per tree: x, y, z, scale, kind (0 round, 1 columnar, 2 palm), tint (-1..1).
    pub trees: Vec<f32>,
    pub info: Vec<BuildingInfo>,
    pub labels: Vec<Label>,
    /// minx, minz, maxx, maxz of the area worth looking at.
    pub bounds: [f32; 4],
    pub boundary: Vec<Vec<[f32; 2]>>,
    pub boundary_approximate: bool,
    pub stats: Stats,
}

#[derive(Serialize)]
pub struct Meta<'a> {
    pub config: &'a Config,
    pub buildings: &'a [BuildingInfo],
    pub labels: &'a [Label],
    pub bounds: [f32; 4],
    pub boundary: &'a [Vec<[f32; 2]>],
    pub boundary_approximate: bool,
    pub stats: &'a Stats,
}

impl Scene {
    pub fn meta_json(&self, cfg: &Config) -> String {
        serde_json::to_string(&Meta {
            config: cfg,
            buildings: &self.info,
            labels: &self.labels,
            bounds: self.bounds,
            boundary: &self.boundary,
            boundary_approximate: self.boundary_approximate,
            stats: &self.stats,
        })
        .unwrap_or_default()
    }
}

// ---------------------------------------------------------------- helpers

pub fn hex(s: &str) -> [f32; 3] {
    let s = s.trim_start_matches('#');
    let v = u32::from_str_radix(s, 16).unwrap_or(0x888888);
    [
        ((v >> 16) & 255) as f32 / 255.0,
        ((v >> 8) & 255) as f32 / 255.0,
        (v & 255) as f32 / 255.0,
    ]
}
fn shade(c: [f32; 3], k: f32) -> [f32; 3] {
    [
        (c[0] * k).min(1.0),
        (c[1] * k).min(1.0),
        (c[2] * k).min(1.0),
    ]
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}
fn hash01(id: i64, salt: u64) -> f32 {
    let mut r = Rng((id as u64).wrapping_mul(31).wrapping_add(salt));
    r.next() as f32
}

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

/// Uniform grid for "is anything blocking this spot?" queries.
struct Grid {
    b: [f64; 4],
    cell: f64,
    nx: usize,
    nz: usize,
    polys: Vec<Vec<u32>>,
    segs: Vec<Vec<u32>>,
}
impl Grid {
    fn new(b: [f64; 4], cell: f64) -> Self {
        let nx = (((b[2] - b[0]) / cell).ceil() as usize).max(1);
        let nz = (((b[3] - b[1]) / cell).ceil() as usize).max(1);
        Grid {
            b,
            cell,
            nx,
            nz,
            polys: vec![Vec::new(); nx * nz],
            segs: vec![Vec::new(); nx * nz],
        }
    }
    fn cells(&self, bb: [f64; 4]) -> Vec<usize> {
        let c =
            |v: f64, o: f64, n: usize| (((v - o) / self.cell).floor().max(0.0) as usize).min(n - 1);
        let (x0, x1) = (c(bb[0], self.b[0], self.nx), c(bb[2], self.b[0], self.nx));
        let (z0, z1) = (c(bb[1], self.b[1], self.nz), c(bb[3], self.b[1], self.nz));
        let mut out = Vec::new();
        for z in z0..=z1 {
            for x in x0..=x1 {
                out.push(z * self.nx + x);
            }
        }
        out
    }
    fn cell(&self, p: P2) -> Option<usize> {
        if p[0] < self.b[0] || p[1] < self.b[1] || p[0] >= self.b[2] || p[1] >= self.b[3] {
            return None;
        }
        let x = ((p[0] - self.b[0]) / self.cell) as usize;
        let z = ((p[1] - self.b[1]) / self.cell) as usize;
        Some(z.min(self.nz - 1) * self.nx + x.min(self.nx - 1))
    }
}

struct Road {
    line: Vec<P2>,
    w: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Area {
    Campus,
    Dirt,
    Grass,
    Wood,
    Pitch,
    Track,
    Paved,
    Rock,
    Water,
    Pool,
}
impl Area {
    fn of(e: &Element) -> Option<Area> {
        let t = |k| e.tag(k).unwrap_or("");
        if e.is("leisure", "swimming_pool") {
            return Some(Area::Pool);
        }
        if t("natural") == "water"
            || !t("water").is_empty()
            || matches!(t("landuse"), "reservoir" | "basin")
        {
            return Some(Area::Water);
        }
        if matches!(t("leisure"), "pitch" | "stadium" | "sports_centre")
            && !e.tags.contains_key("building")
        {
            return Some(if t("sport") == "athletics" {
                Area::Track
            } else {
                Area::Pitch
            });
        }
        if t("leisure") == "track" {
            return Some(Area::Track);
        }
        if matches!(t("natural"), "wood" | "scrub" | "heath")
            || matches!(t("landuse"), "forest" | "orchard" | "plant_nursery")
        {
            return Some(Area::Wood);
        }
        if matches!(
            t("landuse"),
            "grass" | "meadow" | "recreation_ground" | "village_green" | "greenfield" | "farmland"
        ) || matches!(
            t("leisure"),
            "park" | "garden" | "golf_course" | "playground" | "common"
        ) || matches!(t("natural"), "grassland")
        {
            return Some(Area::Grass);
        }
        if matches!(t("natural"), "bare_rock" | "rock" | "scree") {
            return Some(Area::Rock);
        }
        if t("amenity") == "parking"
            || matches!(t("area:highway"), "")
                && t("highway") == "pedestrian"
                && e.is("area", "yes")
            || t("landuse") == "garages"
        {
            return Some(Area::Paved);
        }
        if matches!(t("landuse"), "construction" | "brownfield" | "quarry") {
            return Some(Area::Dirt);
        }
        if matches!(
            t("amenity"),
            "university" | "college" | "school" | "research_institute"
        ) || t("landuse") == "education"
        {
            return Some(Area::Campus);
        }
        None
    }
    fn style(self) -> (f32, [f32; 3]) {
        match self {
            Area::Campus => (0.02, hex("#cfc3a2")),
            Area::Dirt => (0.03, hex("#c9a77c")),
            Area::Grass => (0.05, hex("#86ad5c")),
            Area::Wood => (0.06, hex("#5f8c3f")),
            Area::Rock => (0.07, hex("#a59a8a")),
            Area::Pitch => (0.08, hex("#6aa84f")),
            Area::Track => (0.09, hex("#c0654a")),
            Area::Paved => (0.10, hex("#a8a49c")),
            Area::Water => (0.12, hex("#4d8fbd")),
            Area::Pool => (0.13, hex("#3fb0d8")),
        }
    }
    /// Trees per 1000 m² when scattering.
    fn tree_density(self) -> f64 {
        match self {
            Area::Wood => 9.0,
            Area::Grass => 1.6,
            Area::Campus => 2.6,
            Area::Dirt => 0.3,
            _ => 0.0,
        }
    }
}

fn road_style(e: &Element) -> Option<(f64, [f32; 3], f32)> {
    let hw = e.tag("highway")?;
    if e.is("area", "yes")
        || e.is("tunnel", "yes")
        || e.tag("layer").map_or(false, |l| l.starts_with('-'))
    {
        return None;
    }
    let asphalt = hex("#55575c");
    let path = hex("#d9cdb4");
    let (w, c, y) = match hw {
        "motorway" | "trunk" => (16.0, asphalt, 0.20),
        "primary" => (13.0, asphalt, 0.20),
        "secondary" => (11.0, asphalt, 0.19),
        "tertiary" => (9.0, asphalt, 0.18),
        "residential" | "unclassified" | "living_street" => (7.0, asphalt, 0.17),
        "service" => {
            if e.is("service", "parking_aisle") {
                (5.0, hex("#6a6c70"), 0.16)
            } else {
                (5.5, asphalt, 0.16)
            }
        }
        "pedestrian" => (5.0, hex("#cbbd9f"), 0.15),
        "cycleway" => (2.5, hex("#9a6e5c"), 0.14),
        "footway" | "path" | "bridleway" | "corridor" => (2.2, path, 0.14),
        "steps" => (2.0, hex("#bfb3a0"), 0.14),
        "track" => (3.0, hex("#b79a72"), 0.13),
        _ => return None,
    };
    let w = e
        .tag("width")
        .and_then(parse_len)
        .map(|v| v as f64)
        .filter(|v| *v > 0.5 && *v < 40.0)
        .unwrap_or(w);
    Some((w, c, y))
}

fn building_dims(e: &Element, area: f64) -> (f32, f32, Option<f32>, String) {
    let kind = e.tag("building").unwrap_or("yes").to_string();
    let lv = e.tag("building:levels").and_then(parse_len);
    let min_lv = e.tag("building:min_level").and_then(parse_len);
    let default_levels = match kind.as_str() {
        "dormitory" | "residential" | "apartments" | "hotel" => 4.0,
        "university" | "college" | "school" | "office" | "commercial" | "public" | "academic"
        | "library" => 3.0,
        "house" | "detached" | "semidetached_house" | "terrace" | "bungalow" => 2.0,
        "garage" | "garages" | "shed" | "hut" | "kiosk" | "toilets" | "service"
        | "transformer_tower" | "cabin" | "guardhouse" | "security_booth" => 1.0,
        _ => {
            if area < 80.0 {
                1.0
            } else if area < 450.0 {
                2.0
            } else {
                3.0
            }
        }
    };
    let mut h = e.tag("height").and_then(parse_len);
    if h.is_none() {
        h = Some(lv.unwrap_or(default_levels) * 3.5 + 1.2);
    }
    let mut minh = e
        .tag("min_height")
        .and_then(parse_len)
        .or(min_lv.map(|l| l * 3.5))
        .unwrap_or(0.0);
    if matches!(kind.as_str(), "roof" | "carport" | "canopy") {
        h = Some(h.unwrap().min(6.0).max(3.5));
        minh = minh.max(h.unwrap() - 0.6);
    }
    let h = h.unwrap().clamp(2.5, 150.0);
    (h, minh.min(h - 0.3).max(0.0), lv, kind)
}

fn polys_of(e: &Element, f: &Frame) -> Vec<Poly> {
    match e.kind.as_str() {
        "way" => {
            let pts = e.points();
            if pts.len() < 4 {
                return vec![];
            }
            let r = f.line(&pts);
            if (r[0][0] - r[r.len() - 1][0]).abs() > 0.05
                || (r[0][1] - r[r.len() - 1][1]).abs() > 0.05
            {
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
            let outers = assemble_rings(seg("outer"));
            let inners = assemble_rings(seg("inner"));
            let mut out: Vec<Poly> = outers
                .into_iter()
                .filter_map(|o| Poly::new(o, vec![]))
                .collect();
            for h in inners {
                if let Some(hp) = Poly::new(h.clone(), vec![]) {
                    let c = hp.outer[0];
                    if let Some(o) = out.iter_mut().find(|o| o.contains(c)) {
                        o.holes.push(geom::normalize_ring(h, false));
                    }
                }
            }
            out
        }
        _ => vec![],
    }
}

// ---------------------------------------------------------------- build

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
    let mut sc = Scene::default();

    // Boundary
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
        if hull.len() >= 3 {
            let c = Poly::new(hull.clone(), vec![])
                .map(|p| p.centroid())
                .unwrap_or([0.0, 0.0]);
            let grown: Vec<P2> = hull
                .iter()
                .map(|p| {
                    let (dx, dz) = (p[0] - c[0], p[1] - c[1]);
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

    // Areas
    let mut areas: Vec<(Area, Poly)> = Vec::new();
    for e in &doc.elements {
        if e.tags.contains_key("building") {
            continue;
        }
        if let Some(a) = Area::of(e) {
            for p in polys_of(e, &f) {
                areas.push((a, p));
            }
        }
    }
    for p in &boundary {
        if !areas
            .iter()
            .any(|(a, q)| *a == Area::Campus && (q.area() - p.area()).abs() < 1.0)
        {
            areas.push((Area::Campus, p.clone()));
        }
    }
    // Larger areas first so small ones sit on top at equal rank.
    areas.sort_by(|a, b| {
        a.0.style()
            .0
            .partial_cmp(&b.0.style().0)
            .unwrap()
            .then(b.1.area().partial_cmp(&a.1.area()).unwrap())
    });

    // Bounds: campus boundary (+margin) or everything.
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut grow = |bb: [f64; 4]| {
        b[0] = b[0].min(bb[0]);
        b[1] = b[1].min(bb[1]);
        b[2] = b[2].max(bb[2]);
        b[3] = b[3].max(bb[3]);
    };
    if !boundary.is_empty() {
        for p in &boundary {
            grow(p.bbox());
        }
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

    // Ground base plane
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
    sc.ground.flat(&base, 0.0, hex("#d6c9a8"), -1.0);
    for (a, p) in &areas {
        let (y, mut c) = a.style();
        if *a == Area::Campus {
            c = hex(&cfg.campus_ground);
        }
        if sc.ground.flat(p, y, c, -1.0) {
            sc.stats.areas += 1;
        }
    }
    // Campus boundary wall (only for a mapped outline)
    for p in boundary.iter().filter(|_| !sc.boundary_approximate) {
        let mut r = p.outer.clone();
        r.reverse(); // so wall faces outward from inside too: render both sides via two passes
        sc.ground.walls(&p.outer, 0.0, 1.8, hex("#b38b6d"));
        sc.ground.walls(&r, 0.0, 1.8, hex("#b38b6d"));
    }

    // Roads
    let mut roads: Vec<Road> = Vec::new();
    for e in &doc.elements {
        if e.kind != "way" {
            continue;
        }
        if let Some((w, c, y)) = road_style(e) {
            let line = f.line(&e.points());
            if line.len() < 2 {
                continue;
            }
            sc.roads.ribbon(&line, w as f32, y, c);
            if w >= 5.0 && !matches!(e.tag("highway"), Some("pedestrian")) {
                // kerb-side lane markings: thin centre dashes
                let mut dash = Vec::new();
                let mut acc = 0.0;
                for s in line.windows(2) {
                    let (a, bq) = (s[0], s[1]);
                    let l = ((bq[0] - a[0]).powi(2) + (bq[1] - a[1]).powi(2)).sqrt();
                    let mut t = 0.0;
                    while t < l {
                        let on = ((acc + t) / 3.0) as i64 % 3 == 0;
                        if on {
                            let k0 = t / l;
                            let k1 = ((t + 3.0) / l).min(1.0);
                            dash.push([
                                [a[0] + (bq[0] - a[0]) * k0, a[1] + (bq[1] - a[1]) * k0],
                                [a[0] + (bq[0] - a[0]) * k1, a[1] + (bq[1] - a[1]) * k1],
                            ]);
                        }
                        t += 3.0;
                    }
                    acc += l;
                }
                for d in dash {
                    sc.roads.ribbon(&d, 0.18, y + 0.01, hex("#e8e2d0"));
                }
            }
            roads.push(Road { line, w });
            sc.stats.roads += 1;
        }
    }

    // Buildings
    let mut bpolys: Vec<Poly> = Vec::new();
    for e in &doc.elements {
        if !e.tags.contains_key("building") || e.is("building", "no") || e.kind == "node" {
            continue;
        }
        for p in polys_of(e, &f) {
            let area = p.area();
            let (h, minh, levels, kind) = building_dims(e, area);
            let k = (hash01(e.id, 3) * walls.len() as f32) as usize % walls.len();
            let tone = 0.92 + hash01(e.id, 9) * 0.14;
            let mut wall = shade(walls[k], tone);
            if e.tag("building:colour").is_some() {
                if let Some(c) = e.tag("building:colour").filter(|c| c.starts_with('#')) {
                    wall = hex(c);
                }
            }
            if matches!(kind.as_str(), "roof" | "carport" | "canopy") {
                wall = hex("#d8d4cc");
            }
            let rf = e
                .tag("roof:colour")
                .filter(|c| c.starts_with('#'))
                .map(hex)
                .unwrap_or(shade(roof, 0.95 + hash01(e.id, 5) * 0.1));
            let vstart = sc.buildings.vcount();
            let istart = sc.buildings.idx.len() as u32;
            sc.buildings.walls(&p.outer, minh, h, wall);
            for hole in &p.holes {
                sc.buildings.walls(hole, minh, h, wall);
            }
            sc.buildings.flat(&p, h, rf, -2.0);
            if minh > 0.0 {
                sc.buildings
                    .flat_dir(&p, minh, shade(wall, 0.7), -2.0, -1.0);
            }
            let c = p.centroid();
            let bb = p.bbox();
            let idx = sc.info.len() as u32;
            let icount = sc.buildings.idx.len() as u32 - istart;
            sc.tri_owner
                .extend(std::iter::repeat(idx).take(icount as usize / 3));
            let name = e.tag("name").or(e.tag("name:en")).map(|s| s.to_string());
            if let Some(n) = &name {
                sc.labels.push(Label {
                    name: n.clone(),
                    kind: kind.clone(),
                    pos: [c[0] as f32, h + 4.0, c[1] as f32],
                    rank: area as f32,
                    building: Some(idx),
                });
            }
            sc.info.push(BuildingInfo {
                id: e.short_id(),
                name,
                kind,
                height: h,
                min_height: minh,
                levels,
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
    sc.stats.buildings = sc.info.len();

    // Named non-building places (amenity nodes, parks, pitches, water)
    for e in &doc.elements {
        if e.tags.contains_key("building") || e.tags.contains_key("highway") {
            continue;
        }
        let Some(name) = e.tag("name") else { continue };
        if Some(e.short_id()) == cfg.boundary {
            continue;
        }
        let kind = e
            .tag("amenity")
            .or(e.tag("leisure"))
            .or(e.tag("natural"))
            .or(e.tag("landuse"))
            .or(e.tag("shop"))
            .unwrap_or("place");
        if matches!(kind, "university" | "college") {
            continue;
        }
        let (pos, rank) = if let (Some(lat), Some(lon)) = (e.lat, e.lon) {
            let p = f.p(LatLon { lat, lon });
            ([p[0] as f32, 6.0, p[1] as f32], 50.0)
        } else if let Some(p) = polys_of(e, &f).into_iter().next() {
            let c = p.centroid();
            ([c[0] as f32, 4.0, c[1] as f32], p.area() as f32 * 0.5)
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
        sc.labels.push(Label {
            name: name.to_string(),
            kind: kind.to_string(),
            pos,
            rank,
            building: None,
        });
    }
    sc.labels
        .sort_by(|a, b| b.rank.partial_cmp(&a.rank).unwrap());

    // Trees ---------------------------------------------------------------
    let mut grid = Grid::new(world, 16.0);
    for (i, p) in bpolys.iter().enumerate() {
        let bb = p.bbox();
        for c in grid.cells([bb[0] - 2.0, bb[1] - 2.0, bb[2] + 2.0, bb[3] + 2.0]) {
            grid.polys[c].push(i as u32);
        }
    }
    let mut seg_list: Vec<(P2, P2, f64)> = Vec::new();
    for r in &roads {
        for s in r.line.windows(2) {
            let i = seg_list.len() as u32;
            seg_list.push((s[0], s[1], r.w));
            let bb = bbox(s);
            let pad = r.w / 2.0 + 3.0;
            for c in grid.cells([bb[0] - pad, bb[1] - pad, bb[2] + pad, bb[3] + pad]) {
                grid.segs[c].push(i);
            }
        }
    }
    let blockers: Vec<&Poly> = areas
        .iter()
        .filter(|(a, _)| {
            matches!(
                a,
                Area::Water | Area::Pool | Area::Pitch | Area::Track | Area::Paved | Area::Rock
            )
        })
        .map(|(_, p)| p)
        .collect();
    let free = |p: P2, clearance: f64| -> bool {
        let Some(c) = grid.cell(p) else { return false };
        if grid.polys[c].iter().any(|&i| {
            let q = &bpolys[i as usize];
            let bb = q.bbox();
            p[0] > bb[0] - 2.0
                && p[0] < bb[2] + 2.0
                && p[1] > bb[1] - 2.0
                && p[1] < bb[3] + 2.0
                && (q.contains(p) || q.outer.windows(2).any(|s| seg_dist(p, s[0], s[1]) < 2.0))
        }) {
            return false;
        }
        if grid.segs[c].iter().any(|&i| {
            let (a, bq, w) = seg_list[i as usize];
            seg_dist(p, a, bq) < w / 2.0 + clearance
        }) {
            return false;
        }
        !blockers.iter().any(|q| {
            let bb = q.bbox();
            p[0] > bb[0] && p[0] < bb[2] && p[1] > bb[1] && p[1] < bb[3] && q.contains(p)
        })
    };
    let in_campus = |p: P2| boundary.is_empty() || boundary.iter().any(|q| q.contains(p));
    let mut rng = Rng(cfg.seed);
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
    // OSM-mapped trees and tree rows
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
    // Avenue trees along campus roads
    for r in &roads {
        if r.w < 4.5 {
            continue;
        }
        for s in r.line.windows(2) {
            let (a, bq) = (s[0], s[1]);
            let (dx, dz) = (bq[0] - a[0], bq[1] - a[1]);
            let l = (dx * dx + dz * dz).sqrt();
            if l < 1.0 {
                continue;
            }
            let (nx, nz) = (-dz / l, dx / l);
            let off = r.w / 2.0 + 3.0;
            let mut t = 5.0 + rng.next() * 4.0;
            while t < l - 3.0 {
                for side in [-1.0, 1.0] {
                    let p = [
                        a[0] + dx * t / l + nx * off * side,
                        a[1] + dz * t / l + nz * off * side,
                    ];
                    if in_campus(p) && free(p, 2.0) && rng.next() < 0.85 * cfg.tree_density.min(1.0)
                    {
                        let k = if rng.next() < 0.3 { 1.0 } else { 0.0 };
                        push_tree(&mut trees, p, &mut rng, Some(k), 1.05);
                    }
                }
                t += 10.0 + rng.next() * 4.0;
            }
        }
    }
    // Scatter in green areas and the campus grounds
    for (a, p) in &areas {
        let d = a.tree_density() * cfg.tree_density;
        if d <= 0.0 {
            continue;
        }
        let n = ((p.area() / 1000.0) * d) as usize;
        let bb = p.bbox();
        let mut placed = 0;
        let mut tries = 0;
        while placed < n && tries < n * 6 && trees.len() < 80_000 {
            tries += 1;
            let q = [
                bb[0] + rng.next() * (bb[2] - bb[0]),
                bb[1] + rng.next() * (bb[3] - bb[1]),
            ];
            if !p.contains(q) || !free(q, 1.5) {
                continue;
            }
            if *a != Area::Campus && !boundary.is_empty() && !in_campus(q) && rng.next() < 0.6 {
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
    // Light scatter outside the campus so the horizon is not bare
    let outside_n = (((world[2] - world[0]) * (world[3] - world[1])) / 1000.0
        * 0.5
        * cfg.tree_density) as usize;
    for _ in 0..outside_n.min(16_000) {
        let q = [
            world[0] + rng.next() * (world[2] - world[0]),
            world[1] + rng.next() * (world[3] - world[1]),
        ];
        if !in_campus(q) && free(q, 1.5) {
            push_tree(&mut trees, q, &mut rng, None, 0.9);
        }
    }
    sc.stats.trees = trees.len();
    sc.trees = trees.into_iter().flatten().collect();
    sc.stats.triangles = (sc.buildings.idx.len() + sc.ground.idx.len() + sc.roads.idx.len()) / 3;
    Ok(sc)
}

pub fn config_from_json(s: &str) -> Result<Config, String> {
    serde_json::from_str(s).map_err(|e| format!("config: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn square_building() {
        let osm = r#"{"elements":[{"type":"way","id":1,"tags":{"building":"yes","name":"Test","building:levels":"2"},
          "geometry":[{"lat":0,"lon":0},{"lat":0,"lon":0.0002},{"lat":0.0002,"lon":0.0002},{"lat":0.0002,"lon":0},{"lat":0,"lon":0}]}]}"#;
        let cfg = Config {
            id: "t".into(),
            name: "t".into(),
            origin: [0.0, 0.0],
            boundary: None,
            boundary_hull: vec![],
            boundary_buffer: 25.0,
            walls: vec!["#aa8866".into()],
            roof: "#999999".into(),
            seed: 1,
            tree_density: 0.0,
            campus_ground: "#c9c49a".into(),
        };
        let s = build(osm, &cfg).unwrap();
        assert_eq!(s.info.len(), 1);
        assert!((s.info[0].height - 8.2).abs() < 0.01);
        assert_eq!(s.tri_owner.len() * 3, s.buildings.idx.len());
        assert_eq!(s.labels[0].name, "Test");
        // all wall normals horizontal & roof up
        assert!(s
            .buildings
            .nrm
            .chunks(3)
            .all(|n| (n[0] * n[0] + n[1] * n[1] + n[2] * n[2] - 1.0).abs() < 1e-4));
    }
    #[test]
    fn lengths() {
        assert_eq!(parse_len("12 m"), Some(12.0));
        assert_eq!(parse_len("7.5"), Some(7.5));
        assert!(parse_len("abc").is_none());
    }
}

// ---------------------------------------------------------------- packing

/// Pack a scene into the compact binary the viewer uploads straight to the GPU.
///
/// Layout (little endian, every block padded to 4 bytes):
/// `"ISB1"`, u32 version, u32 layer count, then per layer (buildings, ground, roads):
/// u32 vertices, u32 indices, u32 flags (bit 0 = has uv);
/// i16 position ×3 (decimetres), i8 normal ×3 (×127), u8 colour ×3, [i16 uv ×2 (decimetres)], u32 index.
/// Then u32 n + u16 building owner per building triangle, then u32 n + f32 ×6 per tree.
pub fn pack(s: &Scene) -> Vec<u8> {
    let mut o: Vec<u8> = Vec::new();
    let pad = |o: &mut Vec<u8>| {
        while o.len() % 4 != 0 {
            o.push(0)
        }
    };
    o.extend_from_slice(b"ISB1");
    o.extend_from_slice(&1u32.to_le_bytes());
    o.extend_from_slice(&3u32.to_le_bytes());
    for (i, m) in [&s.buildings, &s.ground, &s.roads].into_iter().enumerate() {
        let has_uv = i == 0;
        o.extend_from_slice(&m.vcount().to_le_bytes());
        o.extend_from_slice(&(m.idx.len() as u32).to_le_bytes());
        o.extend_from_slice(&(has_uv as u32).to_le_bytes());
        let q = |v: f32| ((v * 10.0).round().clamp(-32767.0, 32767.0) as i16).to_le_bytes();
        for v in &m.pos {
            o.extend_from_slice(&q(*v));
        }
        pad(&mut o);
        for v in &m.nrm {
            o.push(((v * 127.0).round().clamp(-127.0, 127.0) as i8) as u8);
        }
        pad(&mut o);
        for v in &m.col {
            o.push((v * 255.0).round().clamp(0.0, 255.0) as u8);
        }
        pad(&mut o);
        if has_uv {
            for v in &m.uv {
                o.extend_from_slice(&q(*v));
            }
            pad(&mut o);
        }
        for v in &m.idx {
            o.extend_from_slice(&v.to_le_bytes());
        }
    }
    o.extend_from_slice(&(s.tri_owner.len() as u32).to_le_bytes());
    for v in &s.tri_owner {
        o.extend_from_slice(&(*v as u16).to_le_bytes());
    }
    pad(&mut o);
    o.extend_from_slice(&((s.trees.len() / 6) as u32).to_le_bytes());
    for v in &s.trees {
        o.extend_from_slice(&v.to_le_bytes());
    }
    o
}
