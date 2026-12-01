//! Output of a build: meshes, instances, network and metadata.

use crate::decor::Item;
use crate::geom::Mesh;
use crate::network::Network;
use crate::Config;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize, Clone, Debug)]
pub struct BuildingInfo {
    pub id: String,
    pub name: Option<String>,
    pub kind: String,
    pub height: f32,
    pub min_height: f32,
    pub levels: Option<f32>,
    /// Height from OSM tags (true) or estimated by rule (false).
    pub mapped: bool,
    /// Shape modelled by this project rather than mapped in OSM.
    pub modelled: bool,
    pub center: [f32; 2],
    pub area: f32,
    pub bounds: [f32; 4],
    #[serde(skip)]
    pub vstart: u32,
    #[serde(skip)]
    pub vcount: u32,
    #[serde(skip)]
    pub istart: u32,
    #[serde(skip)]
    pub icount: u32,
    pub tags: BTreeMap<String, String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Label {
    pub name: String,
    pub kind: String,
    pub pos: [f32; 3],
    pub rank: f32,
    pub building: Option<u32>,
}

/// A point of interest shown as a pin (ATM, parking, pool…).
#[derive(Serialize, Clone, Debug)]
pub struct Poi {
    pub kind: String,
    pub name: Option<String>,
    pub pos: [f32; 3],
    pub osm: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Stats {
    pub buildings: usize,
    pub roads: usize,
    pub areas: usize,
    pub trees: usize,
    pub osm_trees: usize,
    pub triangles: usize,
    pub decor: usize,
    pub network_nodes: usize,
    pub network_edges: usize,
    pub pois: usize,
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
    pub decor: Vec<Item>,
    pub network: Network,
    pub info: Vec<BuildingInfo>,
    pub labels: Vec<Label>,
    pub pois: Vec<Poi>,
    /// minx, minz, maxx, maxz of the area worth looking at.
    pub bounds: [f32; 4],
    pub boundary: Vec<Vec<[f32; 2]>>,
    pub boundary_approximate: bool,
    pub stats: Stats,
    /// When the OpenStreetMap data was captured (from Overpass), if known.
    pub osm_timestamp: Option<String>,
}

#[derive(Serialize)]
struct Meta<'a> {
    config: &'a Config,
    buildings: &'a [BuildingInfo],
    labels: &'a [Label],
    pois: &'a [Poi],
    bounds: [f32; 4],
    boundary: &'a [Vec<[f32; 2]>],
    boundary_approximate: bool,
    stats: &'a Stats,
    osm_timestamp: Option<&'a str>,
}

impl Scene {
    pub fn meta_json(&self, cfg: &Config) -> String {
        serde_json::to_string(&Meta {
            config: cfg,
            buildings: &self.info,
            labels: &self.labels,
            pois: &self.pois,
            bounds: self.bounds,
            boundary: &self.boundary,
            boundary_approximate: self.boundary_approximate,
            stats: &self.stats,
            osm_timestamp: self.osm_timestamp.as_deref(),
        })
        .unwrap_or_default()
    }
}
