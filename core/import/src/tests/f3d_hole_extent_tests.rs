// SPDX-License-Identifier: MIT
//! Holes up to an object (mitcad#3960): the `OneSideToExtentDefinition`
//! of `.f3d` designs and API dumps, with the object as its `toEntity`.

use super::*;
use mitcad_model_api::DocumentApi;

/// A box (40 x 20 x 10 mm, from the rectangle sketch's extrusion), a
/// construction plane 5 mm above XY, and an 8 mm hole at the middle of the
/// box's top going down up to `to_entity`; the hole's definition and the
/// report.
fn hole_up_to(to_entity: Value) -> (Value, DesignReport) {
    let kernel = TestKernel {
        face_listing: true,
        ..TestKernel::default()
    };
    kernel.mock.measures_selections.set(true);
    let xy = json!({"kind": "construction_plane", "origin": "XY", "timeline_index": null});
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        json!({"index": 2, "name": "Plane5", "objectType": "ConstructionPlane",
               "detail": {"definition": {"_type": "ConstructionPlaneOffsetDefinition",
                                         "offset": param("d4", "5 mm", 0.5, "mm"),
                                         "planarEntity": xy},
                          "geometry": {"type": "Plane", "origin": [0.0, 0.0, 0.5],
                                       "normal": [0.0, 0.0, 1.0],
                                       "uDirection": [1.0, 0.0, 0.0]}}}),
        json!({"index": 3, "name": "Hole1", "objectType": "HoleFeature", "detail": {
            "holeType": "SimpleHoleType",
            "holeDiameter": param("d7", "8 mm", 0.8, "mm"),
            "tipAngle": param("d8", "118.0 deg", 118f64.to_radians(), "deg"),
            "isDefaultDirection": true,
            "extentDefinition": {"_type": "OneSideToExtentDefinition", "toEntity": to_entity},
            "position": [2.0, 1.0, 1.0]
        }}),
    ];
    let mut doc = Document::new(kernel);
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    let uid = report.items[3]
        .features
        .last()
        .cloned()
        .unwrap_or_else(|| panic!("the hole has no feature: {}", report.text()));
    let query = json!({"query": "feature", "uid": uid}).to_string();
    let def = serde_json::from_str::<Value>(&doc.query(&query).unwrap()).unwrap()["def"].clone();
    (def, report)
}

/// A hole up to a construction plane (mitcad#3960: before, the import did
/// not read the extent and fell back to the stored bodies) comes in up to
/// that plane's feature, parametric; up to the XY plane, up to it.
#[test]
fn a_hole_up_to_a_construction_plane_ends_at_it() {
    let plane = json!({"kind": "construction_plane", "name": "Plane5", "origin": null,
                       "timeline_index": 2,
                       "geometry": {"type": "Plane", "origin": [0.0, 0.0, 0.5],
                                    "normal": [0.0, 0.0, 1.0]}});
    let (hole, report) = hole_up_to(plane);
    assert_eq!(
        report.items[3].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let extent = &hole["extent"];
    assert_eq!(extent["type"], "to_object", "{hole}");
    assert_eq!(extent["object"]["type"], "plane", "{hole}");
    assert_eq!(
        Some(&extent["object"]["plane"]),
        report.items[2].features.first().map(|f| json!(f)).as_ref(),
        "the construction plane's feature: {hole}\n{}",
        report.text()
    );
    assert!(extent.get("follow").is_none(), "{hole}");
    let xy = json!({"kind": "construction_plane", "origin": "XY", "timeline_index": null});
    let (hole, report) = hole_up_to(xy);
    assert_eq!(
        report.items[3].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    assert_eq!(
        hole["extent"],
        json!({"type": "to_object", "object": {"type": "plane", "plane": "xy"}}),
        "{hole}"
    );
}

/// A hole up to a face ends at the replay's face in the decoded face's
/// plane (the box's bottom).
#[test]
fn a_hole_up_to_a_face_ends_at_it() {
    let bottom = json!({"kind": "face", "objectType": "BRepFace",
                        "geometry": {"type": "Plane", "origin": [1.0, 1.0, 0.0],
                                     "normal": [0.0, 0.0, -1.0]}});
    let (hole, report) = hole_up_to(bottom);
    assert_eq!(
        report.items[3].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    assert_eq!(hole["extent"]["type"], "to_object", "{hole}");
    assert_eq!(hole["extent"]["object"]["type"], "face", "{hole}");
    assert!(
        hole["extent"]["object"]["face"]
            .as_str()
            .is_some_and(|f| f.starts_with("F2:start")),
        "{hole}"
    );
}
