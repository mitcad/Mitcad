// SPDX-License-Identifier: MIT
//! A mid plane between a plane and a sketch the file no longer has
//! (mitcad#4227): the sketch was deleted after the mid plane was made
//! between a face and the plane of one of its profiles, so the file names
//! the profile without a sketch. The missing plane is the other one
//! mirrored about the file's plane.

use super::*;
use mitcad_model_api::DocumentApi;

/// The plane "Raised" 20 mm over the XY plane; "Middle" the mid plane of
/// Raised and a deleted sketch's plane, stored 10 mm over the XY plane:
/// the sketch lay in the XY plane, and Middle comes in as the mid plane of
/// Raised and the XY plane, parametric, its second input inferred.
/// "Astray" is the mid plane of Raised and a deleted sketch's plane
/// stored 6 mm over the XY plane: no plane lies 8 mm under it, where the
/// sketch's was, so it stays fixed where the file has it.
#[test]
fn a_mid_plane_of_a_deleted_sketch_finds_the_plane_the_sketch_lay_in() {
    let xy = json!({"kind": "construction_plane", "origin": "XY", "timeline_index": null});
    let raised = json!({"kind": "construction_plane", "origin": null, "timeline_index": 0});
    let deleted = json!({"kind": "profile", "sketch": null, "sketch_timeline_index": null});
    let plane = |z: f64| {
        json!({"type": "Plane", "origin": [0.0, 0.0, z], "normal": [0.0, 0.0, 1.0],
               "uDirection": [1.0, 0.0, 0.0]})
    };
    let mid = |index: i64, name: &str, z: f64| {
        json!({"index": index, "name": name, "objectType": "ConstructionPlane",
               "detail": {"definition": {"_type": "ConstructionPlaneMidplaneDefinition",
                                         "planarEntityOne": raised,
                                         "planarEntityTwo": deleted},
                          "geometry": plane(z)}})
    };
    let items = vec![
        json!({"index": 0, "name": "Raised", "objectType": "ConstructionPlane",
               "detail": {"definition": {"_type": "ConstructionPlaneOffsetDefinition",
                                         "offset": {"kind": "parameter", "name": "d1",
                                                    "value": 2.0, "unit": "mm"},
                                         "planarEntity": xy},
                          "geometry": plane(2.0)}}),
        mid(1, "Middle", 1.0),
        mid(2, "Astray", 0.6),
    ];
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &timeline_dump(items));
    let text = report.text();
    assert_eq!(report.items[0].outcome, Outcome::Parametric, "{text}");
    assert_eq!(report.items[1].outcome, Outcome::Parametric, "{text}");
    assert_eq!(
        report.items[1].input_provenance,
        Some(InputProvenance::Inferred),
        "{text}"
    );
    assert_eq!(report.items[2].outcome, Outcome::Partial, "{text}");

    let feature = |name: &str| doc.features().find(|f| f.name == name).unwrap().uid;
    let def = |name: &str| {
        let v: Value = serde_json::from_str(
            &doc.query(&format!(
                r#"{{"query": "feature", "uid": "{}"}}"#,
                feature(name)
            ))
            .unwrap(),
        )
        .unwrap();
        v["def"]["definition"].clone()
    };
    let middle = def("Middle");
    assert_eq!(middle["type"], "midplane", "{middle}");
    assert_eq!(
        middle["plane1"],
        json!(feature("Raised").to_string()),
        "{middle}"
    );
    assert_eq!(middle["plane2"], "xy", "{middle}");
    assert_eq!(def("Astray")["type"], "fixed");
    match doc.datum(feature("Middle")) {
        Some(mitcad_model::datum::Datum::Plane(p)) => {
            assert!((p.origin[2] - 10.0).abs() < 1e-9, "{p:?}");
        }
        other => panic!("{other:?}"),
    }
}
