// SPDX-License-Identifier: MIT
//! The angle dimensions of a part saved before 2006 (mitcad#5458): the
//! corpus's one part of `_MO_VERSION_1950` (under `MITCAD_SLDPRT_CORPUS`,
//! private, never committed; found by its content id, the first 8 hex
//! digits of its SHA-256, among the files of its size; skipped without
//! it). It keeps no feature stream: its tree is in its model stream, laid
//! out shorter than the reported part of 2006 keeps it (mitcad#5441): a
//! dimension's value 18 bytes after its name, its handles of 4 bytes, its
//! lines numbered from 0, its sketch records' points and lines one byte
//! earlier. Before, none of its sketches' points or lines were read, nor
//! any of its dimensions. One of its sketches is a trapezoid: its bottom
//! and top horizontal 100 mm apart, its top 60 mm, its left side at 45
//! degrees and its right side at 110 degrees to its bottom. Now its four
//! lines are read and its two angles come in as driving angle dimensions
//! between its sides and its bottom, with its 100 mm and 60 mm.

use std::path::{Path, PathBuf};

use mitcad_model_base::internal::sha256::Sha256;
use mitcad_sldprt::PartFile;
use serde_json::Value;

/// The part's content id and size in bytes.
const PART: (&str, u64) = ("66c4dcfd", 236_032);

/// The part file under `root` (with its subfolders) of the content id and
/// size.
fn find(root: &Path, id: &str, size: u64) -> Option<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            if let Some(found) = find(&p, id, size) {
                return Some(found);
            }
        } else if mitcad_sldprt::is_part_path(&p)
            && std::fs::metadata(&p).is_ok_and(|m| m.len() == size)
            && std::fs::read(&p).is_ok_and(|d| Sha256::of(&d).to_string().starts_with(id))
        {
            return Some(p);
        }
    }
    None
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9
}

#[test]
fn a_part_of_1950_s_angle_dimensions_are_read() {
    let Some(roots) = std::env::var_os("MITCAD_SLDPRT_CORPUS") else {
        eprintln!("MITCAD_SLDPRT_CORPUS not set: skipped");
        return;
    };
    let (id, size) = PART;
    let Some(path) = std::env::split_paths(&roots).find_map(|r| find(&r, id, size)) else {
        eprintln!("no part {id} under MITCAD_SLDPRT_CORPUS: skipped");
        return;
    };
    let bytes = std::fs::read(&path).expect("the part reads");
    let part = PartFile::parse(bytes).expect("the part opens");
    assert_eq!(part.container.version(), Some(1950));
    let active = part.active().expect("the part has a configuration");
    let design = mitcad_sldprt::history::design_of(&part, active.id, "part")
        .expect("the part's tree is read");
    let items = design.dump["timeline"]["items"]
        .as_array()
        .expect("items")
        .clone();
    // The sketches with angle dimensions: the trapezoid alone.
    let angled: Vec<&Value> = items
        .iter()
        .filter(|i| {
            i["detail"]["dimensions"]
                .as_array()
                .is_some_and(|d| d.iter().any(|d| d["type"] == "SketchAngularDimension"))
        })
        .collect();
    assert_eq!(angled.len(), 1, "{items:#?}");
    let sketch = &angled[0]["detail"];
    let curves = sketch["curves"].as_array().expect("curves");
    assert_eq!(curves.len(), 4, "{sketch:#}");
    assert!(
        curves.iter().all(|c| c["type"] == "SketchLine"),
        "{sketch:#}"
    );
    let dims = sketch["dimensions"].as_array().expect("dimensions");
    eprintln!("{dims:#?}");
    // Its two angles (radians): 45 degrees between its left side and its
    // bottom, 110 degrees between its bottom and its right side.
    let mut angles: Vec<(f64, String, String)> = dims
        .iter()
        .filter(|d| d["type"] == "SketchAngularDimension")
        .map(|d| {
            assert_eq!(d["isDriving"], true, "{d:#}");
            assert_eq!(d["parameter"]["unit"], "rad", "{d:#}");
            let line = |key: &str| d["refs"][key].as_str().expect("a line").to_owned();
            (
                d["value"].as_f64().expect("a value"),
                line("lineOne"),
                line("lineTwo"),
            )
        })
        .collect();
    angles.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(angles.len(), 2, "{dims:#?}");
    assert!(near(angles[0].0, std::f64::consts::FRAC_PI_4), "{angles:?}");
    assert!(near(angles[1].0, 110f64.to_radians()), "{angles:?}");
    // Both measured from the bottom: the line they share.
    assert_eq!(angles[0].2, angles[1].1, "{angles:?}");
    // Its 100 mm between the top and the bottom and its 60 mm top (cm in
    // the dump).
    let length = |kind: &str, cm: f64| {
        dims.iter()
            .any(|d| d["type"] == kind && d["value"].as_f64().is_some_and(|v| near(v, cm)))
    };
    assert!(length("SketchOffsetDimension", 10.0), "{dims:#?}");
    assert!(length("SketchLinearDimension", 6.0), "{dims:#?}");
}
