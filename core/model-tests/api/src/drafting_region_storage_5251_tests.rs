// SPDX-License-Identifier: MIT
//! Regions in DXF files of every version through the JSON commands
//! (mitcad#5251): regions made by `drafting_boundary` (a frame with an
//! island), `drafting_region` and each of `drafting_region_boolean`'s
//! operations (a ring with a hole by subtract, a union and an
//! intersection of overlapping circles) exported with
//! `drafting_export_dxf` in r2000 to r2018, none left out, and read back
//! with the same areas: from R2013 on from the data storage section. With
//! `MITCAD_DXF_PROBE_DIR` set the files are kept for a strict reader's
//! probe under `5251/<version>/regions.dxf`, named in `5251/manifest.tsv`
//! (file, version, what it holds), as mitcad#5193's set is.

use std::f64::consts::PI;
use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::dxf::{DxfVersion, read_file};
use mitcad_model::drafting::entity::EntityKind;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn handles(value: &Value) -> Vec<String> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h.as_str().unwrap().to_owned())
        .collect()
}

/// The circles' handles centred at x, in the order they were added.
fn circles_at(doc: &Document<MockKernel>, x: f64) -> Vec<String> {
    let found: Value = serde_json::from_str(
        &doc.query(
            &json!({"query": "drafting_query", "drawing": "D1",
                    "window": [[-1000, -1000], [1000, 1000]], "crossing": true})
            .to_string(),
        )
        .unwrap(),
    )
    .unwrap();
    found["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "CIRCLE" && e["center"][0].as_f64() == Some(x))
        .map(|e| e["handle"].as_str().unwrap().to_owned())
        .collect()
}

/// Regions of each kind the commands make: Boundary's around a point in
/// a frame with an island, a ring (Region of two circles, Subtract), a
/// union and an intersection of two overlapping circles.
fn regions_design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 0]},
            {"type": "LINE", "start": [100, 0], "end": [100, 60]},
            {"type": "LINE", "start": [100, 60], "end": [0, 60]},
            {"type": "LINE", "start": [0, 60], "end": [0, 0]},
            {"type": "CIRCLE", "center": [50, 30], "radius": 10},
            {"type": "CIRCLE", "center": [300, 0], "radius": 20},
            {"type": "CIRCLE", "center": [300, 0], "radius": 5},
            {"type": "CIRCLE", "center": [500, 0], "radius": 10},
            {"type": "CIRCLE", "center": [512, 0], "radius": 10},
            {"type": "CIRCLE", "center": [700, 0], "radius": 10},
            {"type": "CIRCLE", "center": [712, 0], "radius": 10}
        ]}),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "drafting_boundary", "drawing": "D1", "points": [[10, 10]],
               "object_type": "region"}),
    );
    assert!(!handles(&made["handles"]).is_empty(), "{made}");
    let mut by_x = Vec::new();
    for x in [300.0, 500.0, 512.0, 700.0, 712.0] {
        let circles = circles_at(&doc, x);
        let made = command(
            &mut doc,
            json!({"cmd": "drafting_region", "drawing": "D1", "handles": circles}),
        );
        by_x.push(handles(&made["handles"]));
    }
    // The ring: the big circle's region less the small one's.
    let ring = &by_x[0];
    assert_eq!(ring.len(), 2);
    let result = command(
        &mut doc,
        json!({"cmd": "drafting_region_boolean", "drawing": "D1", "operation": "subtract",
               "handles": [ring[0]], "subtract": [ring[1]]}),
    );
    let area = result["area"].as_f64().unwrap();
    assert!((area - PI * (400.0 - 25.0)).abs() < 1e-6, "{result}");
    for (operation, a, b) in [("union", 1, 2), ("intersect", 3, 4)] {
        command(
            &mut doc,
            json!({"cmd": "drafting_region_boolean", "drawing": "D1", "operation": operation,
                   "handles": [by_x[a][0], by_x[b][0]]}),
        );
    }
    doc
}

/// The areas of a file's regions, smallest first, each with its loops and,
/// where the file keeps its bodies in the data storage section
/// (`storage`), its body from there; none is left unread.
fn region_areas(path: &PathBuf, storage: bool) -> Vec<f64> {
    let read = read_file(path).unwrap();
    assert!(read.defects.is_empty(), "{:?}", read.defects);
    assert!(read.unread_regions.is_empty(), "{}", path.display());
    let mut areas: Vec<f64> = read
        .drafting
        .model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Region(r) => {
                assert!(
                    !r.loops.is_empty(),
                    "{}: a region without loops",
                    path.display()
                );
                assert!(
                    !storage || !r.stored.is_empty(),
                    "{}: a region without its body from the data storage",
                    path.display()
                );
                Some(r.area())
            }
            _ => None,
        })
        .collect();
    areas.sort_by(f64::total_cmp);
    areas
}

#[test]
fn regions_are_written_in_every_version_and_read_back_for_the_probe() {
    let mut doc = regions_design();
    let probe = std::env::var_os("MITCAD_DXF_PROBE_DIR").map(|d| PathBuf::from(d).join("5251"));
    let root = probe
        .clone()
        .unwrap_or_else(|| unique_temp_dir("drafting-region-storage-5251"));
    let mut manifest = String::from("file\tversion\tholds\n");
    let mut first: Option<Vec<f64>> = None;
    for v in DxfVersion::ALL {
        let dir = root.join(v.name());
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("regions.dxf");
        let exported = command(
            &mut doc,
            json!({"cmd": "drafting_export_dxf", "drawing": "D1",
                   "path": path.to_str().unwrap(), "version": v.name()}),
        );
        assert_eq!(exported["version"], v.code(), "{exported}");
        let notes = exported["notes"].to_string();
        assert!(!notes.contains("region"), "{}: {notes}", v.name());
        let text = std::fs::read_to_string(&path).unwrap();
        // From R2013 on the bodies are in the data storage section.
        let storage = v.code() >= "AC1027";
        assert_eq!(text.contains("\nACDSDATA\n"), storage, "{}", v.name());
        let areas = region_areas(&path, storage);
        assert!(areas.len() >= 4, "{}: {areas:?}", v.name());
        // The ring's area as drawn, not only the same in every version.
        let ring = PI * (400.0 - 25.0);
        assert!(
            areas.iter().any(|a| (a - ring).abs() < 1e-6),
            "{}: {areas:?}",
            v.name()
        );
        match &first {
            None => first = Some(areas),
            Some(want) => {
                assert_eq!(areas.len(), want.len(), "{}", v.name());
                for (a, b) in areas.iter().zip(want) {
                    assert!((a - b).abs() < 1e-6, "{}: {areas:?} {want:?}", v.name());
                }
            }
        }
        manifest.push_str(&format!(
            "{0}/regions.dxf\t{0}\tregions made by Boundary (a frame with an island), Region, \
             Subtract (a ring with a hole), Union and Intersect\n",
            v.name()
        ));
    }
    if let Some(dir) = probe {
        std::fs::write(dir.join("manifest.tsv"), manifest).unwrap();
    }
}
