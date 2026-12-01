// SPDX-License-Identifier: MIT
//! Ribs and boundary patches the `.ipt` decoder reads (mitcad#2790): their
//! details as the replay makes them MitCad's rib and patch.

use super::*;
use mitcad_model_api::DocumentApi;

/// A sketch on XY of an open chain of two lines (cm in the IR): from
/// (3, 0.5) up to (1.5, 1.5) and on to (0.5, 1.5).
fn chain_sketch(index: i64) -> Value {
    let p = |id: &str, x: f64, y: f64| json!({"id": id, "xyz": [x, y, 0.0]});
    let line = |id: &str, a: &str, b: &str| json!({"id": id, "type": "SketchLine", "startSketchPoint": a, "endSketchPoint": b});
    json!({
        "index": index, "name": format!("Sketch{}", index + 1), "objectType": "Sketch",
        "detail": {
            "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
            "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "points": [p("p0", 3.0, 0.5), p("p1", 1.5, 1.5), p("p2", 0.5, 1.5)],
            "curves": [line("c0", "p0", "p1"), line("c1", "p1", "p2")]
        }
    })
}

fn def_of(doc: &Document<MockKernel>, uid: u64) -> Value {
    let query = json!({"query": "feature", "uid": format!("F{uid}")}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&query).unwrap()).unwrap();
    answer["def"].clone()
}

fn rib_dump(rib: Value) -> Dump {
    dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "ipt", "file": "rib.ipt"},
        "parameters": {"model": [
            {"name": "d2", "expression": "10 mm", "value": 1.0, "unit": "mm"},
            {"name": "d3", "expression": "0.0 deg", "value": 0.0, "unit": "deg"},
            {"name": "d11", "expression": "25.4 mm", "value": 2.54, "unit": "mm"}
        ]},
        "timeline": {"items": [
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            chain_sketch(2),
            {"index": 3, "name": "Rib1", "objectType": "RibFeature", "detail": rib}
        ]}
    }))
}

/// A decoded rib comes in as MitCad's rib from the sketch's curves in their
/// order, its thickness the file's parameter, symmetric (the default), up
/// to the next faces, flipped as the decoder says: its inputs read.
#[test]
fn a_decoded_rib_is_mitcads_rib() {
    let curve = |id: &str| {
        json!({"entity": {"kind": "sketch_entity", "objectType": "SketchCurve",
                          "sketch_timeline_index": 2, "id": id}})
    };
    let rib = json!({
        "operation": "JoinFeatureOperation",
        "thickness": param("d11", "25.4 mm", 2.54, "mm"),
        "thicknessLocation": "symmetric",
        "extent": {"type": "to_next"},
        "ribCurves": [curve("c0"), curve("c1")],
        "_ipt_flip": true,
    });
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &rib_dump(rib.clone()));
    let item = report.items.iter().find(|i| i.name == "Rib1").unwrap();
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.input_provenance, Some(InputProvenance::Read));
    let def = def_of(&doc, 4);
    assert_eq!(def["type"], "rib", "{def}");
    assert_eq!(def["curves"]["sketch"], "F3", "{def}");
    assert_eq!(
        def["curves"]["curves"].as_array().map(Vec::len),
        Some(2),
        "{def}"
    );
    assert_eq!(def["thickness"], "d11", "{def}");
    assert_eq!(def["extent"], json!({"type": "to_next"}), "{def}");
    assert_eq!(def["flip"], true, "{def}");
    assert!(def.get("thickness_location").is_none(), "{def}");

    // Not flipped: no flip written.
    let mut unflipped = rib.clone();
    unflipped["_ipt_flip"] = json!(false);
    let mut doc = Document::new(MockKernel::default());
    import(&mut doc, &rib_dump(unflipped));
    assert_ne!(def_of(&doc, 4)["flip"], true);

    // What the decoder could not settle is said, and the rib falls back.
    let unsettled = json!({
        "operation": "JoinFeatureOperation",
        "thickness": param("d11", "25.4 mm", 2.54, "mm"),
        "thicknessLocation": "symmetric",
        "extent": {"type": "to_next"},
        "_ipt_rib_error": "none of its sketch's curves lies along it",
    });
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &rib_dump(unsettled));
    let item = report.items.iter().find(|i| i.name == "Rib1").unwrap();
    assert_ne!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert!(
        report
            .text()
            .contains("none of its sketch's curves lies along it"),
        "{}",
        report.text()
    );
}

/// A decoded boundary patch comes in as MitCad's patch of the sketch region
/// its measured profile picks.
#[test]
fn a_decoded_boundary_patch_is_mitcads_patch_of_its_region() {
    let profile = json!({"kind": "profile", "sketch": "Sketch1", "sketch_timeline_index": 0,
                         "area": 8.0, "centroid": [2.0, 1.0, 0.0]});
    let dump = dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "ipt", "file": "patch.ipt"},
        "timeline": {"items": [
            rectangle_sketch(0),
            {"index": 1, "name": "Boundary Patch1", "objectType": "BoundaryPatchFeature",
             "detail": {"profile": [profile], "isSolid": false}}
        ]}
    }));
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &dump);
    let item = report
        .items
        .iter()
        .find(|i| i.name == "Boundary Patch1")
        .unwrap();
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    let def = def_of(&doc, 2);
    assert_eq!(def["type"], "patch", "{def}");
    let profiles = def["profiles"].as_array().expect("profiles");
    assert_eq!(profiles.len(), 1, "{def}");
    assert_eq!(profiles[0]["sketch"], "F1", "{def}");
}
