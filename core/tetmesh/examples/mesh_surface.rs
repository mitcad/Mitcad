// SPDX-License-Identifier: MIT
//! Meshes a body's surface written by the model's mesher diagnosis
//! (`simulation_mesh_body` with `"diagnose": {"surface": true}`,
//! mitcad#5558) again, without the kernel, and prints the mesh's checks
//! beside a stored reference mesh's (`tools/mesher-reference/`), so that a
//! change of the volume mesher can be measured on the reference bodies in
//! a build of this crate alone:
//!
//!     cargo run -p mitcad-tetmesh --release --example mesh_surface -- \
//!         <name>.diagnosis.json [<reference>.json] [--diagnose]
//!
//! `--diagnose` also prints the run's worst quality stage by stage and its
//! worst elements ([`mitcad_tetmesh::diagnosis::run_report`]).

use std::time::Instant;

use mitcad_tetmesh::diagnosis::run_report;
use mitcad_tetmesh::{FaceSurface, MeshControl, MeshSizes, SurfaceMesh, Triangulation, mesh_body};
use serde_json::Value;

fn vec3(v: &Value) -> [f64; 3] {
    let a = v.as_array().expect("a point");
    [0, 1, 2].map(|k| a[k].as_f64().expect("a number"))
}

fn number(v: &Value, key: &str) -> f64 {
    v[key].as_f64().unwrap_or_else(|| panic!("{key}: a number"))
}

fn triangulation(v: &Value) -> Triangulation {
    let points = v["points"]
        .as_array()
        .expect("points")
        .iter()
        .map(vec3)
        .collect();
    let triangles = v["triangles"]
        .as_array()
        .expect("triangles")
        .iter()
        .map(|t| {
            let a = t.as_array().expect("a triangle");
            [0, 1, 2].map(|k| a[k].as_u64().expect("an index") as u32)
        })
        .collect();
    let faces = v["faces"]
        .as_array()
        .expect("faces")
        .iter()
        .map(|f| f.as_u64().expect("a face") as u32)
        .collect();
    Triangulation {
        points,
        triangles,
        faces,
    }
}

fn surface(v: &Value) -> FaceSurface {
    if let Some(p) = v.get("plane") {
        return FaceSurface::Plane {
            point: vec3(&p["point"]),
            normal: vec3(&p["normal"]),
        };
    }
    if let Some(c) = v.get("cylinder") {
        return FaceSurface::Cylinder {
            origin: vec3(&c["origin"]),
            axis: vec3(&c["axis"]),
            radius: number(c, "radius"),
        };
    }
    if let Some(c) = v.get("cone") {
        return FaceSurface::Cone {
            origin: vec3(&c["origin"]),
            axis: vec3(&c["axis"]),
            radius: number(c, "radius"),
            half_angle: number(c, "half_angle"),
        };
    }
    if let Some(s) = v.get("sphere") {
        return FaceSurface::Sphere {
            center: vec3(&s["center"]),
            radius: number(s, "radius"),
        };
    }
    if let Some(t) = v.get("torus") {
        return FaceSurface::Torus {
            center: vec3(&t["center"]),
            axis: vec3(&t["axis"]),
            major: number(t, "major"),
            minor: number(t, "minor"),
        };
    }
    FaceSurface::Other
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let diagnose = args.iter().any(|a| a == "--diagnose");
    let files: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let Some(path) = files.first() else {
        eprintln!("mesh_surface <name>.diagnosis.json [<reference>.json] [--diagnose]");
        std::process::exit(2);
    };
    let text = std::fs::read_to_string(path).expect("the diagnosis file");
    let answer: Value = serde_json::from_str(&text).expect("JSON");
    let s = &answer["surface"];
    assert!(
        s.is_object(),
        "the diagnosis has no surface: ask it with \"surface\": true"
    );
    let mesh_surface = SurfaceMesh {
        triangulation: triangulation(&s["triangulation"]),
        surfaces: s["surfaces"]
            .as_array()
            .expect("surfaces")
            .iter()
            .map(surface)
            .collect(),
        reference: s
            .get("reference")
            .filter(|r| r.is_object())
            .map(triangulation),
        volume: s["volume"].as_f64(),
    };
    let z = &s["sizes"];
    let sizes = MeshSizes {
        max_size: z["max_size"].as_f64(),
        min_size: z["min_size"].as_f64(),
        curvature: number(z, "curvature"),
        growth: number(z, "growth"),
        ..MeshSizes::default()
    };
    let started = Instant::now();
    let meshed = mesh_body(&mesh_surface, &sizes, &MeshControl::new());
    let seconds = started.elapsed().as_secs_f64();
    let name = std::path::Path::new(path.as_str())
        .file_name()
        .and_then(|n| n.to_str())
        .map_or("body", |n| n.trim_end_matches(".diagnosis.json"));
    match &meshed {
        Ok(m) => {
            let i = &m.info;
            let q = &i.quality;
            let poor: usize = q.radius_ratios[..3].iter().sum();
            let volume = i.body_volume.map(|b| (i.volume - b).abs() / b);
            println!(
                "{name}\tours\t{}\trr {:.4} mean {:.4}\tdihedral {:.2}..{:.2}\tshare<0.3 {:.2}%\tvolume {:.4}%\t{seconds:.1}s",
                i.elements,
                q.min_radius_ratio,
                q.mean_radius_ratio,
                q.min_dihedral,
                q.max_dihedral,
                100.0 * poor as f64 / i.elements.max(1) as f64,
                100.0 * volume.unwrap_or(f64::NAN),
            );
        }
        Err(e) => println!("{name}\tours\tnot meshed: {e}\t{seconds:.1}s"),
    }
    if diagnose && let Ok(m) = &meshed {
        // The finished mesh's worst elements: each corner's faces.
        let mesh = &m.mesh;
        let mut faces_of: std::collections::HashMap<usize, Vec<u32>> =
            std::collections::HashMap::new();
        for f in &mesh.faces {
            let nodes =
                mitcad_fea::mesh::TET10_FACES[f.local].map(|l| mesh.elements[f.element].nodes[l]);
            for n in &nodes[..3] {
                let list = faces_of.entry(*n).or_default();
                if !list.contains(&f.face) {
                    list.push(f.face);
                }
            }
        }
        let mut rr: Vec<(f64, usize)> = mesh
            .elements
            .iter()
            .enumerate()
            .map(|(e, el)| {
                (
                    mitcad_tetmesh::optimize::radius_ratio(
                        &[0, 1, 2, 3].map(|k| mesh.nodes[el.nodes[k]]),
                    ),
                    e,
                )
            })
            .collect();
        rr.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (r, e) in rr.iter().take(5) {
            let corners: Vec<String> = mesh.elements[*e].nodes[..4]
                .iter()
                .map(|n| {
                    let kinds: Vec<String> = faces_of
                        .get(n)
                        .into_iter()
                        .flatten()
                        .map(|f| match mesh_surface.surfaces.get(*f as usize) {
                            Some(FaceSurface::Plane { .. }) => format!("{f}p"),
                            Some(FaceSurface::Other) | None => format!("{f}o"),
                            Some(_) => format!("{f}c"),
                        })
                        .collect();
                    if kinds.is_empty() {
                        "in".to_owned()
                    } else {
                        kinds.join("+")
                    }
                })
                .collect();
            println!("final worst rr {r:.4}: {}", corners.join(" | "));
        }
    }
    if let Some(reference) = files.get(1) {
        let r: Value =
            serde_json::from_str(&std::fs::read_to_string(reference).expect("the reference"))
                .expect("JSON");
        let q = &r["quality"];
        let bins: Vec<f64> = q["radius_ratios"]
            .as_array()
            .map(|b| b.iter().filter_map(Value::as_f64).collect())
            .unwrap_or_default();
        let total: f64 = bins.iter().sum();
        let poor: f64 = bins.iter().take(3).sum();
        let volume = match (r["volume"].as_f64(), r["body_volume"].as_f64()) {
            (Some(v), Some(b)) => (v - b).abs() / b,
            _ => f64::NAN,
        };
        println!(
            "{name}\treference\t{}\trr {:.4} mean {:.4}\tdihedral {:.2}..{:.2}\tshare<0.3 {:.2}%\tvolume {:.4}%\t{:.1}s",
            r["elements"],
            q["min_radius_ratio"].as_f64().unwrap_or(f64::NAN),
            q["mean_radius_ratio"].as_f64().unwrap_or(f64::NAN),
            q["min_dihedral"].as_f64().unwrap_or(f64::NAN),
            q["max_dihedral"].as_f64().unwrap_or(f64::NAN),
            100.0 * poor / total.max(1.0),
            100.0 * volume,
            r["seconds"].as_f64().unwrap_or(f64::NAN),
        );
    }
    if diagnose {
        let run = run_report(&mesh_surface, &sizes, None);
        if let Some(z) = &run.sizing {
            println!("sizing: {z:?}");
        }
        if let Some(st) = &run.steiner {
            println!(
                "steiner: total {} inside {} between {}",
                st.total, st.inside, st.between
            );
        }
        if let Some(q) = &run.quality {
            println!(
                "quality: cdt {:.4} (rr {:.4}) improvement {:?} meshed {:?} (rr {:?})",
                q.constrained,
                q.constrained_radius_ratio,
                q.improvement,
                q.meshed,
                q.meshed_radius_ratio
            );
        }
        if let Some(c) = &run.counts {
            println!(
                "counts: collapsed {} odt {} improvement passes {} inserted {} elements {} notes {:?}",
                c.collapsed,
                c.odt_moves,
                c.improvement_passes,
                c.improvement_inserted,
                c.elements,
                c.notes
            );
            for w in &c.worst {
                println!("worst: {w:?}");
            }
        }
        for p in &run.phases {
            println!("phase: {} {:.2}s", p.stage, p.seconds);
        }
    }
}
