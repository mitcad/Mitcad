// SPDX-License-Identifier: MIT
//! An extrusion whose profile face no state of the file's history holds
//! (mitcad#4225): the face was picked before later edits took it away, and
//! the file goes on extruding it from its cache, which the `.smb` blob keeps
//! as a body of that one face under the face's names
//! (`_f3d.stored_copy`).

use super::*;
use mitcad_model::FaceName;
use mitcad_model_api::DocumentApi;

/// No history; the `.smb` blob's copy of the face: a sheet of one face.
struct StoredFace;

impl StoredGeometry<MockShape> for StoredFace {
    fn state_count(&mut self) -> usize {
        0
    }
    fn state(&mut self, index: usize) -> Result<Vec<StoredBody<MockShape>>, String> {
        Err(format!("there is no history state {index}"))
    }
    fn final_bodies(&mut self) -> Result<Vec<StoredBody<MockShape>>, String> {
        Ok(Vec::new())
    }
    fn stored_copy(&mut self, source: &str) -> Option<StoredBody<MockShape>> {
        let face: FaceName = "F9:import(0)".parse().expect("a face name");
        (source == "BREP.test.smb#475").then(|| StoredBody {
            shape: MockShape {
                history: "sheet".to_owned(),
                faces: vec![face.clone()],
                edges: vec![(face.clone(), face)],
                bounds: None,
                parts: Vec::new(),
                prisms: Vec::new(),
            },
            name: None,
            source: source.to_owned(),
            component: None,
            id: None,
            lineage: None,
        })
    }
}

/// The block, then a new body extruded 2 mm from a face the history does
/// not hold, kept as the stored copy `copy`, along the direction the file
/// stores.
fn run(copy: &str) -> (Document<MockKernel>, DesignReport) {
    run_after(copy, Vec::new())
}

/// [`run`] with the sketches `between` (items from 2 on) after the block.
fn run_after(copy: &str, between: Vec<Value>) -> (Document<MockKernel>, DesignReport) {
    let face = json!({"kind": "face", "objectType": "BRepFace",
        "_f3d": {"recipe": "bounded_face",
                 "entities": [[{"tag": "12", "kind": 0, "ops": [357]}],
                              [{"tag": "5", "kind": 0, "ops": [316, -355]}]],
                 "found": "the face is not in the history state",
                 "stored_copy": copy}});
    let lost = json!({
        "index": 2 + between.len(), "name": "Extrude2", "objectType": "ExtrudeFeature",
        "detail": {
            "operation": "NewBodyFeatureOperation",
            "profile": [face],
            "extentType": "OneSideFeatureExtentType",
            "extentOne": {"_type": "DistanceExtentDefinition",
                          "distance": param("d5", "2 mm", 0.2, "mm")},
            "taperAngleOne": param("d3", "0.0 deg", 0.0, "deg")
        },
        "_f3d": {"extrude": {"operation_code": 4, "extent_a": 1, "extent_b": 2,
                             "direction_vector": [0.0, 0.0, 1.0], "sides": [1, 0]}}
    });
    let mut items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    items.extend(between);
    items.push(lost);
    let mut doc = Document::new(MockKernel::default());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut StoredFace,
        &Options::default(),
    );
    (doc, report)
}

/// The extrusion comes in parametric with its inputs read: a base feature
/// brings the stored face in, the extrusion takes that face as its profile
/// along the stored direction by the decoded distance, and the face's sheet
/// leaves the design again (the block and the new body are left). Without
/// the copy no base feature is made.
#[test]
fn an_extrusion_of_a_lost_face_takes_its_stored_copy() {
    let (doc, report) = run("BREP.test.smb#475");
    let text = report.text();
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{text}");
    assert_eq!(item.input_provenance, Some(InputProvenance::Read), "{text}");
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.contains("the face as the file keeps it")),
        "{text}"
    );
    let defs: Vec<Value> = item
        .features
        .iter()
        .map(|uid| {
            let v: Value = serde_json::from_str(
                &doc.query(&json!({"query": "feature", "uid": uid}).to_string())
                    .unwrap(),
            )
            .unwrap();
            v["def"].clone()
        })
        .collect();
    let mut types: Vec<&str> = defs.iter().filter_map(|d| d["type"].as_str()).collect();
    types.sort_unstable();
    assert_eq!(types, ["base", "extrude", "remove_body"], "{text}");
    let of = |kind: &str| defs.iter().position(|d| d["type"] == kind).unwrap();
    let base = &item.features[of("base")];
    let extrude = &defs[of("extrude")];
    assert_eq!(
        extrude["profile_face"],
        json!({"body": format!("{base}.b0"), "face": format!("{base}:import(0)")}),
        "{text}"
    );
    assert_eq!(extrude["direction"], json!([0.0, 0.0, 1.0]), "{text}");
    // Not flipped: a false `flip` is left out of the saved definition.
    assert!(!extrude["flip"].as_bool().unwrap_or(false), "{text}");
    assert_eq!(extrude["operation"], "new_body", "{text}");
    assert_eq!(
        defs[of("remove_body")]["bodies"],
        json!([format!("{base}.b0")]),
        "{text}"
    );
    // The block and the extrusion's new body; the sheet is gone.
    assert_eq!(doc.bodies().len(), 2, "{text}");
    // Without the copy (the blob does not have it): no base feature.
    let (doc, report) = run("BREP.test.smb#476");
    let item = &report.items[2];
    assert!(
        item.features.iter().all(|uid| {
            uid.parse::<FeatureUid>()
                .ok()
                .and_then(|u| doc.feature(u))
                .is_none_or(|f| f.def.type_name() != "base")
        }),
        "{}",
        report.text()
    );
}

/// The same with a sketch of one line, which has no regions, between the
/// block and the extrusion (mitcad#6282: an extrusion of a ring's face, the
/// sketch before it empty, fell back with "its sketch has no profiles"). The
/// extrusion names no sketch: it still takes its face.
#[test]
fn a_sketch_without_regions_before_it_leaves_an_extrusion_its_face() {
    let mut line = rectangle_sketch(2);
    let detail = line["detail"].as_object_mut().unwrap();
    detail["points"].as_array_mut().unwrap().truncate(2);
    detail["curves"].as_array_mut().unwrap().truncate(1);
    detail["constraints"].as_array_mut().unwrap().truncate(1);
    detail.remove("dimensions");
    let (doc, report) = run_after("BREP.test.smb#475", vec![line]);
    let text = report.text();
    let item = &report.items[3];
    assert_eq!(item.outcome, Outcome::Parametric, "{text}");
    assert_eq!(item.input_provenance, Some(InputProvenance::Read), "{text}");
    assert!(
        item.note
            .as_deref()
            .is_some_and(|n| n.contains("the face as the file keeps it")),
        "{text}"
    );
    assert_eq!(doc.bodies().len(), 2, "{text}");
}
