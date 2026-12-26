// SPDX-License-Identifier: MIT
//! A generated spur gear's teeth as the `.ipt` decoder gives them
//! (mitcad#6220): one timeline item, which comes in as the sketch of the
//! gap between two teeth, its cut and the cut's circular pattern, all three
//! by the gear's own parameters.

use super::*;
use mitcad_model_api::DocumentApi;

const TEETH: f64 = 32.0;

/// A blank of 34 mm, 6 mm thick, then the item with `detail`.
fn gear_dump(detail: Value) -> Dump {
    let model = |name: &str, expression: &str, value: f64, unit: &str| json!({"name": name, "expression": expression, "value": value, "unit": unit});
    dump(json!({
        "schema": "mitcad-f3d-dump", "schema_version": 2,
        "source": {"mode": "ipt", "file": "gear.ipt"},
        "parameters": {"model": [
            model("d2", "6 mm", 0.6, "mm"),
            model("d3", "0.0 deg", 0.0, "deg"),
            model("da_z", "32", TEETH, ""),
            model("da_da", "34 mm", 3.4, "mm"),
            model("da_df", "29.5 mm", 2.95, "mm"),
            model("da_b", "6 mm", 0.6, "mm")
        ]},
        "timeline": {"items": [
            {"index": 0, "name": "Sketch1", "objectType": "Sketch", "detail": {
                "referencePlane": {"kind": "construction_plane", "name": "XY", "origin": "XY"},
                "model_frame": {"sketch_to_model": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                                                    [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
                "points": [{"id": "p0", "xyz": [0.0, 0.0, 0.0]}],
                "curves": [{"id": "c0", "type": "SketchCircle", "centerSketchPoint": "p0",
                            "radius": 1.7}]}},
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            {"index": 2, "name": "Spur Gear", "objectType": "SpurGearFeature", "detail": detail}
        ]}
    }))
}

/// The detail of teeth that start on `plane` (z in cm), whose normal is -Z.
fn teeth(plane: Value, z: f64) -> Value {
    json!({
        "operation": "CutFeatureOperation",
        "numberOfTeeth": param("da_z", "32", TEETH, ""),
        "tipDiameter": param("da_da", "34 mm", 3.4, "mm"),
        "rootDiameter": param("da_df", "29.5 mm", 2.95, "mm"),
        "width": param("da_b", "6 mm", 0.6, "mm"),
        "startPlane": plane,
        "frame": {"origin": [0.0, 0.0, z], "x_axis": [-1.0, 0.0, 0.0],
                  "y_axis": [0.0, 1.0, 0.0]},
        "axis": {"kind": "construction_axis", "origin": "Z", "timeline_index": null}
    })
}

fn ask(doc: &Document<MockKernel>, query: &Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn def_of(doc: &Document<MockKernel>, uid: &str) -> Value {
    ask(doc, &json!({"query": "feature", "uid": uid}))["def"].clone()
}

/// What the item came in as.
struct Imported {
    /// Its sketch, cut and pattern.
    defs: [Value; 3],
    /// The area of the sketch's one region (mm²).
    area: f64,
    frame: SketchFrame,
    /// The design's parameters.
    parameters: Value,
}

fn imported(detail: Value) -> Imported {
    let mut doc = Document::new(MockKernel::default());
    let report = import(&mut doc, &gear_dump(detail));
    let item = &report.items[2];
    assert_eq!(item.outcome, Outcome::Parametric, "{}", report.text());
    assert_eq!(item.input_provenance, Some(InputProvenance::Read));
    let uids: [String; 3] = item
        .features
        .clone()
        .try_into()
        .expect("a sketch, a cut and a pattern");
    let output = doc.sketch_output(uids[0].parse().unwrap()).unwrap();
    assert_eq!(output.region_info.len(), 1, "one gap");
    let (area, frame) = (output.region_info[0].area, output.frame);
    let defs = [
        def_of(&doc, &uids[0]),
        def_of(&doc, &uids[1]),
        def_of(&doc, &uids[2]),
    ];
    assert_eq!(defs[1]["profiles"][0]["sketch"], json!(uids[0]));
    assert_eq!(
        defs[2]["objects"],
        json!({"type": "features", "features": [uids[1]]})
    );
    Imported {
        defs,
        area,
        frame,
        parameters: ask(&doc, &json!({"query": "parameters"})),
    }
}

#[test]
fn a_generated_gears_teeth_are_a_gaps_cut_and_its_pattern() {
    let plane = json!({"kind": "construction_plane", "origin": "XY", "timeline_index": null});
    let Imported {
        defs: [sketch, cut, pattern],
        area,
        frame,
        parameters,
    } = imported(teeth(plane, 0.0));
    // The gap of the stored gear, from its faces' own arcs (mm²).
    assert!((area - 3.416_099_787).abs() < 2e-3, "{area}");
    assert_eq!(sketch["type"], "sketch", "{sketch}");
    assert_eq!(sketch["plane"], "xy", "{sketch}");
    let normal = frame.normal();
    assert!(normal[2] < -0.999, "out of the blank: {normal:?}");
    // The outline follows the gear's parameters: each dimension's value is
    // a parameter of the sketch, whose expression uses them. All ten turn
    // by the pitch; three lie on the root circle, three on the tip circle
    // and four between them, by both diameters.
    let dimensions = sketch["dimensions"].as_array().unwrap();
    assert_eq!(dimensions.len(), 10, "{sketch}");
    let parameters = parameters.as_array().unwrap();
    let uses = |name: &str| {
        dimensions
            .iter()
            .filter(|d| {
                let own = parameters.iter().find(|p| p["name"] == d["value"]);
                let own = own.unwrap_or_else(|| panic!("no parameter of {d}"));
                let used = own["dependencies"].as_array().unwrap();
                used.iter().any(|u| u == name)
            })
            .count()
    };
    assert_eq!(
        [uses("da_z"), uses("da_df"), uses("da_da")],
        [10, 7, 7],
        "{parameters:?}"
    );
    assert_eq!(cut["type"], "extrude", "{cut}");
    assert_eq!(cut["operation"], "cut", "{cut}");
    assert_eq!(cut["flip"], true, "{cut}");
    assert_eq!(cut["extent"]["distance"], "da_b", "{cut}");
    assert_eq!(pattern["type"], "circular_pattern", "{pattern}");
    assert_eq!(pattern["quantity"], "da_z", "{pattern}");
    assert_eq!(pattern["axis"], "z", "{pattern}");
}

/// Teeth that start on a plane that is no origin plane and not on the
/// timeline: the sketch lies in it by its own frame.
#[test]
fn teeth_start_on_a_plane_off_the_origin() {
    let plane = json!({"kind": "construction_plane", "origin": null, "timeline_index": null,
        "geometry": {"type": "Plane", "origin": [0.0, 0.0, 0.2], "normal": [0.0, 0.0, -1.0],
                     "uDirection": [-1.0, 0.0, 0.0]}});
    let frame = imported(teeth(plane, 0.2)).frame;
    assert!((frame.origin[2] - 2.0).abs() < 1e-9, "{frame:?}");
    assert!((frame.y_axis[1] - 1.0).abs() < 1e-9, "{frame:?}");
    assert!(frame.normal()[2] < -0.999, "{frame:?}");
}

/// What the decoder could not read is said, and the teeth fall back.
#[test]
fn teeth_that_were_not_read_say_so() {
    let mut doc = Document::new(MockKernel::default());
    let detail = json!({"_ipt_gear_error": "only straight teeth are read"});
    let report = import(&mut doc, &gear_dump(detail));
    assert_ne!(report.items[2].outcome, Outcome::Parametric);
    assert!(
        report.text().contains("only straight teeth are read"),
        "{}",
        report.text()
    );
}
