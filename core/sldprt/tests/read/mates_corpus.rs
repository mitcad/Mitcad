// SPDX-License-Identifier: MIT
//! The mates reader (mitcad#2930) on the corpus `MITCAD_SLDPRT_CORPUS`
//! names (folders, with their subfolders); skipped without it. Every
//! assembly's mates are read; the counts are printed (no file names):
//! mates by kind, those with both sides' geometry, and whether coincident
//! planes and concentric axes agree where the file places their
//! components. Coincident planes whose sides keep their placements must
//! agree (all 853 did when the reader was written: a wrong layout reading
//! would not); the records some files keep without a placement are
//! counted apart (their parts may have moved since, 38 of 137 apart).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mitcad_sldprt::{AssemblyFile, MateKind, Shape};

fn assemblies(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            assemblies(&p, out);
        } else if mitcad_sldprt::is_assembly_path(&p) {
            out.push(p);
        }
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

#[test]
#[ignore = "the whole corpus: ctest sldprt.corpus_reads.1, in the full check"]
fn the_corpus_mates_read() {
    // Whole in the first shard only: its share of planes apart holds over
    // all assemblies, not over every n-th of them.
    if super::corpus::shard().is_some_and(|(i, _)| i != 1) {
        eprintln!("the mates are read in shard 1");
        return;
    }
    let Some(roots) = std::env::var_os("MITCAD_SLDPRT_CORPUS") else {
        eprintln!("MITCAD_SLDPRT_CORPUS not set: skipped");
        return;
    };
    let mut all = Vec::new();
    for root in std::env::split_paths(&roots) {
        assemblies(&root, &mut all);
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut count = |k: &str| *counts.entry(k.to_owned()).or_default() += 1;
    for path in &all {
        let Ok(file) = AssemblyFile::open(path) else {
            count("assemblies not opened");
            continue;
        };
        let configuration = file
            .tree
            .root
            .and_then(|r| file.tree.models[r].configuration_id)
            .unwrap_or(0);
        let mates = file.mates(configuration);
        if mates.is_empty() {
            count("assemblies without mates");
            continue;
        }
        count("assemblies with mates");
        for mate in &mates {
            count(&format!("mates {}", mate.kind.as_str()));
            let shapes: Vec<Shape> = mate.entities.iter().filter_map(|e| e.shape).collect();
            if mate.entities.iter().any(|e| e.as_xt) {
                count("sides kept as XT pieces");
            }
            let [a, b] = shapes.as_slice() else {
                count("mates without two sides read");
                continue;
            };
            count("mates with two sides read");
            if mate.entities.iter().all(|e| e.transform.is_some()) {
                count("mates with both placements");
            }
            // Sides with their placements, or records without them.
            let placed = mate.entities.iter().all(|e| e.transform.is_some());
            let which = if placed { "" } else { " (records)" };
            match (mate.kind, a, b) {
                (
                    MateKind::Coincident,
                    Shape::Plane {
                        point: pa,
                        normal: na,
                    },
                    Shape::Plane {
                        point: pb,
                        normal: nb,
                    },
                ) => {
                    let gap = sub(*pb, *pa);
                    let off = gap[0] * na[0] + gap[1] * na[1] + gap[2] * na[2];
                    if norm(cross(*na, *nb)) < 1e-6 && off.abs() < 1e-5 {
                        count(&format!("coincident planes agree{which}"));
                    } else {
                        count(&format!("coincident planes apart{which}"));
                    }
                }
                (
                    MateKind::Concentric,
                    Shape::Axis {
                        point: pa,
                        direction: da,
                        ..
                    },
                    Shape::Axis {
                        point: pb,
                        direction: db,
                        ..
                    },
                ) => {
                    if norm(cross(*da, *db)) < 1e-6 && norm(cross(sub(*pb, *pa), *da)) < 1e-5 {
                        count(&format!("concentric axes agree{which}"));
                    } else {
                        count(&format!("concentric axes apart{which}"));
                    }
                }
                _ => {}
            }
        }
    }
    for (k, v) in &counts {
        println!("{v:6} {k}");
    }
    let agree = counts.get("coincident planes agree").copied().unwrap_or(0);
    let apart = counts.get("coincident planes apart").copied().unwrap_or(0);
    if counts.contains_key("assemblies with mates") {
        assert!(agree > 0, "no coincident planes read");
        assert!(
            apart * 100 <= agree,
            "{apart} coincident mates' planes apart, {agree} agree"
        );
    }
}
