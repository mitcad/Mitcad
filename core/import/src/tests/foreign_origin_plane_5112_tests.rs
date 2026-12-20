// SPDX-License-Identifier: MIT
//! A plane at an angle about the root's Y axis, made in a component placed
//! turned (mitcad#5112): picked in the assembly, its line is the root's
//! origin axis and the plane it turns from one of the root's origin planes,
//! seen from the component through its occurrence. The decoder gives the
//! axis its component (`_f3d_origin_component`); the import names the
//! root's origin datums through the plane's `origin_links`, parametric,
//! where the component's own origin planes cannot give the file's plane.

use super::*;
use mitcad_model_api::DocumentApi;

/// Root "Assembly" (object 3) and "Plate" (object 10), placed turned 45
/// degrees about Y; "Level" in Plate turns 45 degrees about the root's Y
/// axis and lies in Plate's XY plane, as the file stores it.
fn turned_plate_dump(axis_component: Option<u64>) -> Dump {
    let mut y = json!({"kind": "construction_axis", "origin": "Y", "timeline_index": null});
    if let Some(c) = axis_component {
        y["_f3d_origin_component"] = json!(c);
    }
    let level = json!({"index": 0, "name": "Level", "objectType": "ConstructionPlane",
        "_f3d": {"component": 10},
        "detail": {"definition": {"_type": "ConstructionPlaneAtAngleDefinition",
                                  "angle": {"kind": "parameter", "name": "d1",
                                            "value": std::f64::consts::FRAC_PI_4,
                                            "unit": "deg"},
                                  "linearEntity": y},
                   "geometry": {"type": "Plane", "origin": [0.0, 0.0, 0.0],
                                "normal": [0.0, 0.0, 1.0], "uDirection": [1.0, 0.0, 0.0]}}});
    let mut value: Value = serde_json::to_value(timeline_dump(vec![level])).unwrap();
    let s = std::f64::consts::FRAC_1_SQRT_2;
    value["document"] = json!({"root_component": "Assembly"});
    value["components"] = json!([
        {"name": "Assembly", "is_root": true, "_f3d": {"object_id": 3}},
        {"name": "Plate", "_f3d": {"object_id": 10}}]);
    value["occurrences"] = json!([
        {"component": "Plate", "_f3d": {"component_object": 10},
         "transform": [[s, 0.0, s, 0.0], [0.0, 1.0, 0.0, 0.0], [-s, 0.0, s, 0.0],
                       [0.0, 0.0, 0.0, 1.0]]}]);
    Dump::from_json(&value.to_string()).unwrap()
}

fn definition(doc: &Document<MockKernel>, name: &str) -> Value {
    let uid = doc.features().find(|f| f.name == name).unwrap().uid;
    let v: Value = serde_json::from_str(
        &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
            .unwrap(),
    )
    .unwrap();
    v["def"].clone()
}

#[test]
fn a_plane_about_the_roots_axis_names_the_roots_origin_through_the_occurrence() {
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &turned_plate_dump(Some(3)));
    let text = report.text();
    assert_eq!(report.items[0].outcome, Outcome::Parametric, "{text}");
    let def = definition(&doc, "Level");
    assert_eq!(def["definition"]["type"], "angle", "{def}");
    assert_eq!(def["definition"]["line"], "y", "{def}");
    assert_eq!(def["definition"]["plane"], "xy", "{def}");
    let links = def["origin_links"].as_object().expect("origin links");
    assert_eq!(
        links.keys().map(String::as_str).collect::<Vec<_>>(),
        vec!["xy", "y"],
        "{def}"
    );
    // From the root (no occurrence) to Plate's occurrence.
    let occurrence = doc.assembly().occurrences[0].uid.to_string();
    assert_eq!(links["xy"]["target"], json!(occurrence), "{def}");
    assert!(links["xy"].get("source").is_none(), "{def}");
}

/// Without the axis's component the replay tries the component's own
/// origin planes, which turned 45 degrees lie 45 degrees off the file's
/// plane: the plane stays fixed where the file has it.
#[test]
fn without_the_axis_component_the_plane_stays_fixed() {
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &turned_plate_dump(None));
    let text = report.text();
    assert_eq!(report.items[0].outcome, Outcome::Partial, "{text}");
    assert_eq!(definition(&doc, "Level")["definition"]["type"], "fixed");
}
