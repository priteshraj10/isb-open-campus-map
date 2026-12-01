//! campus-bake: build the scene natively and print stats (and, with --out, write the
//! open dataset: glTF per layer + metadata, mirroring the Stanford Open Campus Map layout).

mod gltf;

use campus_core::{build, Config};
use std::{env, fs, path::PathBuf, time::Instant};

fn main() {
    let args: Vec<String> = env::args().collect();
    let campuses = args
        .get(1)
        .map(String::as_str)
        .unwrap_or("config/campuses.json");
    let out = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    let list: Vec<serde_json::Value> =
        serde_json::from_str(&fs::read_to_string(campuses).expect("read campuses.json"))
            .expect("parse campuses.json");
    let base = PathBuf::from(campuses)
        .parent()
        .unwrap()
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .to_path_buf();
    for c in list {
        let cfg: Config = serde_json::from_value(c.clone()).expect("config");
        let data = base.join(c["data"].as_str().unwrap());
        let osm = fs::read_to_string(&data).unwrap_or_else(|e| panic!("{}: {e}", data.display()));
        let t = Instant::now();
        let scene = build(&osm, &cfg).expect("build");
        println!(
            "{:<14} {:>6.1} ms  {:?}",
            cfg.name,
            t.elapsed().as_secs_f64() * 1e3,
            scene.stats
        );
        if let Some(web) = args
            .iter()
            .position(|a| a == "--web")
            .and_then(|i| args.get(i + 1))
        {
            // Viewer bundle: packed geometry + metadata (with the viewer's extra config fields).
            let d = PathBuf::from(web).join(&cfg.id);
            fs::create_dir_all(&d).unwrap();
            let bin = campus_core::pack(&scene);
            fs::write(d.join("scene.bin"), &bin).unwrap();
            let mut meta: serde_json::Value = serde_json::from_str(&scene.meta_json(&cfg)).unwrap();
            meta["config"] = c.clone();
            for b in meta["buildings"].as_array_mut().unwrap() {
                let o = b.as_object_mut().unwrap();
                for k in ["vstart", "vcount", "istart", "icount"] {
                    o.remove(k);
                }
                let tags = o.get("tags").cloned().unwrap_or_default();
                let keep: serde_json::Map<String, serde_json::Value> = tags
                    .as_object()
                    .map(|t| {
                        t.iter()
                            .filter(|(k, _)| {
                                [
                                    "building",
                                    "building:levels",
                                    "height",
                                    "name",
                                    "operator",
                                    "addr:street",
                                    "amenity",
                                    "website",
                                ]
                                .contains(&k.as_str())
                            })
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                o.insert("tags".into(), serde_json::Value::Object(keep));
            }
            fs::write(d.join("meta.json"), serde_json::to_string(&meta).unwrap()).unwrap();
            println!(
                "               web bundle {} ({} KB)",
                d.display(),
                bin.len() / 1024
            );
        }
        if let Some(dir) = &out {
            let d = dir.join(&cfg.id);
            gltf::write_dataset(&scene, &cfg, &d).expect("write dataset");
            println!("               wrote {}", d.display());
        }
    }
}
