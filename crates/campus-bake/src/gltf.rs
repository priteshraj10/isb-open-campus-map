//! Minimal GLB writer (POSITION, NORMAL, COLOR_0, indices) plus dataset metadata.

use campus_core::{geom::Mesh, Config, Scene};
use serde_json::json;
use std::{fs, io, path::Path};

struct Glb {
    bin: Vec<u8>,
    views: Vec<serde_json::Value>,
    accessors: Vec<serde_json::Value>,
    meshes: Vec<serde_json::Value>,
    nodes: Vec<serde_json::Value>,
}

impl Glb {
    fn new() -> Self {
        Glb {
            bin: vec![],
            views: vec![],
            accessors: vec![],
            meshes: vec![],
            nodes: vec![],
        }
    }
    fn view(&mut self, bytes: &[u8], target: u32) -> usize {
        while self.bin.len() % 4 != 0 {
            self.bin.push(0);
        }
        let off = self.bin.len();
        self.bin.extend_from_slice(bytes);
        self.views
            .push(json!({"buffer":0,"byteOffset":off,"byteLength":bytes.len(),"target":target}));
        self.views.len() - 1
    }
    fn vec3(&mut self, v: &[f32], with_bounds: bool) -> usize {
        let bytes: Vec<u8> = v.iter().flat_map(|f| f.to_le_bytes()).collect();
        let bv = self.view(&bytes, 34962);
        let mut a = json!({"bufferView":bv,"componentType":5126,"count":v.len()/3,"type":"VEC3"});
        if with_bounds {
            let mut mn = [f32::MAX; 3];
            let mut mx = [f32::MIN; 3];
            for p in v.chunks(3) {
                for k in 0..3 {
                    mn[k] = mn[k].min(p[k]);
                    mx[k] = mx[k].max(p[k]);
                }
            }
            a["min"] = json!(mn);
            a["max"] = json!(mx);
        }
        self.accessors.push(a);
        self.accessors.len() - 1
    }
    fn indices(&mut self, idx: &[u32]) -> usize {
        let bytes: Vec<u8> = idx.iter().flat_map(|i| i.to_le_bytes()).collect();
        let bv = self.view(&bytes, 34963);
        self.accessors
            .push(json!({"bufferView":bv,"componentType":5125,"count":idx.len(),"type":"SCALAR"}));
        self.accessors.len() - 1
    }
    /// Add a mesh from a vertex range and index range of `m` (indices rebased).
    fn mesh(&mut self, name: &str, m: &Mesh, v0: usize, vn: usize, i0: usize, inn: usize) {
        if vn == 0 || inn == 0 {
            return;
        }
        let p = self.vec3(&m.pos[v0 * 3..(v0 + vn) * 3], true);
        let n = self.vec3(&m.nrm[v0 * 3..(v0 + vn) * 3], false);
        let c = self.vec3(&m.col[v0 * 3..(v0 + vn) * 3], false);
        let idx: Vec<u32> = m.idx[i0..i0 + inn].iter().map(|i| i - v0 as u32).collect();
        let i = self.indices(&idx);
        self.meshes.push(json!({"name":name,"primitives":[{"attributes":{"POSITION":p,"NORMAL":n,"COLOR_0":c},"indices":i,"material":0}]}));
        self.nodes
            .push(json!({"name":name,"mesh":self.meshes.len()-1}));
    }
    fn write(self, path: &Path, extras: serde_json::Value) -> io::Result<()> {
        let mut bin = self.bin;
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let doc = json!({
            "asset":{"version":"2.0","generator":"isb-open-campus-map campus-bake"},
            "scene":0,
            "scenes":[{"nodes":(0..self.nodes.len()).collect::<Vec<_>>(),"extras":extras}],
            "nodes":self.nodes,"meshes":self.meshes,"accessors":self.accessors,"bufferViews":self.views,
            "buffers":[{"byteLength":bin.len()}],
            "materials":[{"name":"vertex-colour","pbrMetallicRoughness":{"baseColorFactor":[1,1,1,1],"metallicFactor":0,"roughnessFactor":0.9}}]
        });
        let mut js = serde_json::to_vec(&doc).unwrap();
        while js.len() % 4 != 0 {
            js.push(b' ');
        }
        let total = 12 + 8 + js.len() + 8 + bin.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(js.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(&js);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin);
        fs::write(path, out)
    }
}

fn slug(s: &str) -> String {
    let mut o = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            o.push(c);
        } else if !o.ends_with('-') {
            o.push('-');
        }
    }
    o.trim_matches('-').chars().take(40).collect()
}

pub fn write_dataset(s: &Scene, cfg: &Config, dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir.join("metadata"))?;
    let credit = "Contains data © OpenStreetMap contributors, ODbL 1.0.";
    // buildings.glb: one node per building, named like the Stanford dataset (w123-name)
    let mut g = Glb::new();
    for b in &s.info {
        let name = match &b.name {
            Some(n) => format!("{}-{}", b.id, slug(n)),
            None => b.id.clone(),
        };
        g.mesh(
            &name,
            &s.buildings,
            b.vstart as usize,
            b.vcount as usize,
            b.istart as usize,
            b.icount as usize,
        );
    }
    g.write(&dir.join("buildings.glb"), json!({"credit":credit}))?;
    let mut g = Glb::new();
    g.mesh(
        "ground",
        &s.ground,
        0,
        s.ground.vcount() as usize,
        0,
        s.ground.idx.len(),
    );
    g.mesh(
        "roads",
        &s.roads,
        0,
        s.roads.vcount() as usize,
        0,
        s.roads.idx.len(),
    );
    g.write(&dir.join("ground.glb"), json!({"credit":credit}))?;
    let mut csv = String::from("kind,x,y,z,scale,tint\n");
    for t in s.trees.chunks(6) {
        let k = ["round", "columnar", "palm"][t[4] as usize];
        csv.push_str(&format!(
            "{k},{:.2},{:.2},{:.2},{:.3},{:.3}\n",
            t[0], t[1], t[2], t[3], t[5]
        ));
    }
    fs::write(dir.join("trees-instances.csv"), csv)?;
    let buildings: Vec<_> = s
        .info
        .iter()
        .map(|b| json!({"id":b.id,"name":b.name,"kind":b.kind,"height":b.height,"min_height":b.min_height,"levels":b.levels,"center":b.center,"bounds":b.bounds,"area_m2":b.area,"triangles":b.icount/3}))
        .collect();
    fs::write(
        dir.join("metadata/buildings.json"),
        serde_json::to_string_pretty(&buildings)?,
    )?;
    fs::write(
        dir.join("metadata/frame.json"),
        serde_json::to_string_pretty(&json!({
            "units":"metres","axes":{"x":"east","y":"up","z":"south"},
            "origin":{"lat":cfg.origin[0],"lon":cfg.origin[1],"height":"ground level"},
            "projection":"local equirectangular tangent plane at origin (WGS84 radius 6378137 m)",
            "boundary_approximate": s.boundary_approximate
        }))?,
    )?;
    fs::write(
        dir.join("metadata/release.json"),
        serde_json::to_string_pretty(
            &json!({"campus":cfg.name,"version":env!("CARGO_PKG_VERSION"),"stats":s.stats,"licence":"ODbL 1.0","credit":credit}),
        )?,
    )?;
    Ok(())
}
