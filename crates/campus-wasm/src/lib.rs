//! WebAssembly entry point. The viewer calls `build_scene(osmJson, configJson)` once per
//! campus and uploads the returned typed arrays straight to the GPU.

use campus_core::{build, config_from_json, Config, Scene};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct CampusScene {
    scene: Scene,
    cfg: Config,
}

fn layer<'a>(s: &'a Scene, l: u8) -> &'a campus_core::geom::Mesh {
    match l {
        0 => &s.buildings,
        1 => &s.ground,
        _ => &s.roads,
    }
}

#[wasm_bindgen]
impl CampusScene {
    /// Layer 0 = buildings, 1 = ground, 2 = roads.
    pub fn positions(&self, l: u8) -> Vec<f32> {
        layer(&self.scene, l).pos.clone()
    }
    pub fn normals(&self, l: u8) -> Vec<f32> {
        layer(&self.scene, l).nrm.clone()
    }
    pub fn colors(&self, l: u8) -> Vec<f32> {
        layer(&self.scene, l).col.clone()
    }
    pub fn uvs(&self, l: u8) -> Vec<f32> {
        layer(&self.scene, l).uv.clone()
    }
    pub fn indices(&self, l: u8) -> Vec<u32> {
        layer(&self.scene, l).idx.clone()
    }
    /// Building index for every building triangle (for picking).
    pub fn tri_owner(&self) -> Vec<u32> {
        self.scene.tri_owner.clone()
    }
    /// 6 floats per tree: x, y, z, scale, kind, tint.
    pub fn trees(&self) -> Vec<f32> {
        self.scene.trees.clone()
    }
    /// The whole scene in the viewer's binary format (see `campus_core::pack`).
    pub fn packed(&self) -> Vec<u8> {
        campus_core::pack(&self.scene)
    }
    /// Buildings, labels, bounds, boundary and stats as JSON.
    pub fn meta(&self) -> String {
        self.scene.meta_json(&self.cfg)
    }
}

#[wasm_bindgen]
pub fn build_scene(osm_json: &str, config_json: &str) -> Result<CampusScene, JsError> {
    let cfg = config_from_json(config_json).map_err(|e| JsError::new(&e))?;
    let scene = build(osm_json, &cfg).map_err(|e| JsError::new(&e))?;
    Ok(CampusScene { scene, cfg })
}

#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
