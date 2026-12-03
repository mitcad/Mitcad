// SPDX-License-Identifier: MIT
//! Milling Bottom through Generate, the toolpath preview and the post
//! (mitcad#2702), including documents saved with the old Auto behavior.

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::kernel::{Axis, Curve3, Cylinder, Plane};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, EdgeName, FaceName};
use mitcad_model_api::DocumentApi;

use super::{command, query, router};

// The values of an operation's empty fields for its panel, on this plate
// (mitcad#2813).
#[path = "operation_auto_2813_tests.rs"]
mod operation_auto_2813_tests;
// A Chosen Operation rest without areas: the chosen operation's Auto
// Bottom (mitcad#2915).
#[path = "rest_auto_bottom_2915_tests.rs"]
mod rest_auto_bottom_2915_tests;
// Auto Bottom of a contour on picked edges: the opening beside them
// (mitcad#3015).
#[path = "auto_bottom_edges_3015_tests.rs"]
mod auto_bottom_edges_3015_tests;

const TOP: &str = "F1:top";
const FLOOR: &str = "F2:bottom";
const HOLE: &str = "F3:side0";
const POLICY: &str = "auto_bottom_from_selection";

fn rectangle(face: &str, min: [f64; 2], max: [f64; 2], z: f64) -> Vec<(EdgeName, Curve3)> {
    let face: FaceName = face.parse().unwrap();
    let edge = EdgeName::new(face.clone(), face);
    let points = [
        [min[0], min[1], z],
        [max[0], min[1], z],
        [max[0], max[1], z],
        [min[0], max[1], z],
    ];
    (0..4)
        .map(|i| {
            (
                edge.clone(),
                Curve3::Line {
                    start: points[i],
                    end: points[(i + 1) % 4],
                },
            )
        })
        .collect()
}

/// The mock records the three model features. Supply the boundary
/// heights and the trimmed cylinder that a real Boolean would produce.
fn plate_kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.cuts_keep_bounds.set(true);
    kernel.measures_selections.set(true);
    kernel.box_faces.set(true);
    kernel.blind_hole_floor.set(Some([35.0, 14.0, 5.0]));
    kernel.side_planes.borrow_mut().extend([
        (
            TOP.into(),
            Plane {
                origin: [0.0, 0.0, 10.0],
                normal: [0.0, 0.0, 1.0],
            },
        ),
        (
            FLOOR.into(),
            Plane {
                origin: [0.0, 0.0, 6.0],
                normal: [0.0, 0.0, 1.0],
            },
        ),
    ]);
    kernel.face_boundaries.borrow_mut().extend([
        (TOP.into(), rectangle(TOP, [0.0, 0.0], [45.0, 28.0], 10.0)),
        (
            FLOOR.into(),
            rectangle(FLOOR, [5.0, 5.0], [25.0, 23.0], 6.0),
        ),
    ]);
    kernel.face_cylinders.borrow_mut().insert(
        HOLE.into(),
        Cylinder {
            axis: Axis {
                origin: [35.0, 14.0, 5.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 2.5,
            length: 5.0,
            internal: true,
        },
    );
    kernel
        .face_areas
        .borrow_mut()
        .insert(HOLE.into(), std::f64::consts::TAU * 2.5 * 5.0);
    kernel.surfaces.borrow_mut().insert(
        HOLE.into(),
        SurfaceGeometry::Cylinder {
            origin: [35.0, 14.0, 7.5],
            axis: [0.0, 0.0, 1.0],
            radius: 2.5,
        },
    );
    kernel
}

fn plate() -> Document<MockKernel> {
    let mut doc = Document::new(plate_kernel());
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 45, "width": 28, "height": 10, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "box",
             "plane": {"origin": [0, 0, 6], "normal": [0, 0, 1]}, "corner": [5, 5],
             "length": 20, "width": 18, "height": 5, "operation": "cut"}},
            {"cmd": "add_feature", "def": {"type": "cylinder",
             "plane": {"origin": [0, 0, 5], "normal": [0, 0, 1]}, "center": [35, 14],
             "diameter": 5, "height": 6, "operation": "cut"}},
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {}},
        ]),
    );
    doc
}

fn planar_face(face: &str) -> Value {
    json!({"kind": "face", "body": "F1.b0", "face": face})
}

fn blind_hole() -> Value {
    json!({"kind": "point", "at": {"body": "F1.b0", "face": HOLE}})
}

fn contour(name: &str, side: &str, inputs: Vec<Value>) -> Value {
    json!({"name": name, "kind": {"type": "contour", "side": side}, "tool": 1, "inputs": inputs})
}

fn drill(inputs: Vec<Value>) -> Value {
    json!({"name": "Blind hole", "kind": {"type": "drill", "canned_cycle": false},
           "tool": 2, "inputs": inputs})
}

fn add(doc: &mut Document<MockKernel>, operation: Value) -> Value {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    )["operation"]
        .clone()
}

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= 1e-6, "{actual} vs {expected}");
}

fn deepest_posted_z(program: &str, operation: &str, expected: &[(&str, f64, Option<&str>)]) -> f64 {
    let header = format!("({operation})");
    program
        .lines()
        .skip_while(|line| *line != header)
        .skip(1)
        .take_while(|line| {
            let label = line
                .strip_prefix('(')
                .and_then(|line| line.strip_suffix(')'));
            !expected.iter().any(|(name, _, _)| label == Some(*name))
        })
        .filter(|line| !line.starts_with('('))
        .flat_map(str::split_whitespace)
        .filter_map(|word| word.strip_prefix('Z')?.parse::<f64>().ok())
        .reduce(f64::min)
        .unwrap_or_else(|| panic!("{operation} has no posted Z in {program}"))
}

fn assert_depths(doc: &mut Document<MockKernel>, expected: &[(&str, f64, Option<&str>)]) {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let generated = generated["setups"][0]["operations"].as_array().unwrap();
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let paths = paths["operations"].as_array().unwrap();
    let program = query(doc, json!({"query": "cam_post", "setup": 1}));
    let program = program["text"].as_str().unwrap();
    assert_eq!(generated.len(), expected.len());
    assert_eq!(paths.len(), expected.len());
    for ((generated, path), &(name, z, source)) in generated.iter().zip(paths).zip(expected) {
        assert_eq!(generated["name"], name);
        assert_eq!(generated["state"], "up_to_date", "{generated}");
        assert_eq!(path["name"], name);
        assert!(path.get("error").is_none(), "{path}");
        near(path["bounds"][0][2].as_f64().unwrap(), z);
        near(deepest_posted_z(program, name, expected), z);
        if let Some(source) = source {
            for result in [generated, path] {
                assert_eq!(result["bottom_source"], source, "{result}");
                near(result["resolved_bottom"].as_f64().unwrap(), z);
                if source == "legacy_stock_bottom" {
                    let warnings = result["warnings"].as_array().unwrap();
                    assert!(
                        warnings.iter().any(|warning| {
                            warning.as_str().is_some_and(|text| {
                                text.starts_with("This saved operation uses the stock bottom")
                            })
                        }),
                        "{result}"
                    );
                }
            }
        }
    }
}

#[test]
fn picks_keep_the_recess_floor_and_blind_hole_and_cut_out_the_top_outline() {
    let mut doc = plate();
    add(
        &mut doc,
        json!({"name": "Pocket", "kind": {"type": "pocket"}, "tool": 1,
               "inputs": [planar_face(FLOOR)]}),
    );
    add(
        &mut doc,
        contour("Floor contour", "inside", vec![planar_face(FLOOR)]),
    );
    add(&mut doc, drill(vec![blind_hole()]));
    add(
        &mut doc,
        contour("Cutout", "outside", vec![planar_face(TOP)]),
    );

    assert_depths(
        &mut doc,
        &[
            ("Pocket", -4.0, None),
            ("Floor contour", -4.0, Some("picked_floor")),
            ("Blind hole", -5.0, Some("blind_hole")),
            ("Cutout", -10.0, Some("stock_cutout")),
        ],
    );
}

#[test]
fn ambiguous_picks_require_a_bottom_and_an_explicit_depth_wins() {
    let mut doc = plate();
    let mixed = add(
        &mut doc,
        contour(
            "Mixed contours",
            "inside",
            vec![planar_face(TOP), planar_face(FLOOR)],
        ),
    );
    let drill_id = add(
        &mut doc,
        drill(vec![
            blind_hole(),
            json!({"kind": "point", "at": {"point": [40, 20, 10]}}),
        ]),
    );

    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    for (generated, path) in generated["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .zip(paths["operations"].as_array().unwrap())
    {
        assert_eq!(generated["state"], "failed", "{generated}");
        let error = generated["error"].as_str().unwrap();
        assert!(error.to_ascii_lowercase().contains("bottom"), "{error}");
        assert_eq!(path["error"], error, "{path}");
    }
    let error = doc.query(&json!({"query": "cam_post", "setup": 1}).to_string());
    assert!(error.is_err(), "{error:?}");

    for operation in [mixed, drill_id] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": operation,
                   "changes": {"depths": {"bottom": -10}}}),
        );
    }
    assert_depths(
        &mut doc,
        &[
            ("Mixed contours", -10.0, Some("explicit")),
            ("Blind hole", -10.0, Some("explicit")),
        ],
    );
}

#[test]
fn the_wall_of_a_hole_alone_does_not_establish_a_bottom() {
    let mut doc = plate();
    doc.kernel().blind_hole_floor.set(None);
    add(&mut doc, drill(vec![blind_hole()]));

    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let path = &paths["operations"][0];
    let error = path["error"].as_str().unwrap_or_else(|| panic!("{path}"));
    assert!(error.to_ascii_lowercase().contains("bottom"), "{error}");
    assert!(path.get("toolpath").is_none(), "{path}");
}

#[test]
fn saved_auto_regenerates_at_its_old_depth_until_the_operation_opts_in() {
    let mut doc = plate();
    let floor = add(
        &mut doc,
        contour("Floor contour", "inside", vec![planar_face(FLOOR)]),
    );
    let hole = add(&mut doc, drill(vec![blind_hole()]));
    let mut older: Value = serde_json::from_str(&doc.to_json()).unwrap();
    for operation in older["cam"]["setups"][0]["operations"]
        .as_array_mut()
        .unwrap()
    {
        assert_eq!(
            operation.as_object_mut().unwrap().remove(POLICY),
            Some(json!(true))
        );
    }
    let mut doc = Document::from_json(&older.to_string(), plate_kernel()).unwrap();
    doc.recompute();
    let legacy = [
        ("Floor contour", -10.0, Some("legacy_stock_bottom")),
        ("Blind hole", -10.0, Some("legacy_stock_bottom")),
    ];
    assert_depths(&mut doc, &legacy);

    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": floor,
               "changes": {"depths": {"step_down": 2}}}),
    );
    let saved = doc.to_json();
    let mut doc = Document::from_json(&saved, plate_kernel()).unwrap();
    doc.recompute();
    for operation in query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
    {
        assert!(operation.get(POLICY).is_none(), "{operation}");
    }
    assert_depths(&mut doc, &legacy);

    for operation in [floor, hole] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": operation,
                   "changes": {"auto_bottom_from_selection": true}}),
        );
    }
    assert_depths(
        &mut doc,
        &[
            ("Floor contour", -4.0, Some("picked_floor")),
            ("Blind hole", -5.0, Some("blind_hole")),
        ],
    );
}

/// `cam_auto_bottom` of an operation's fields, a new one or (`edited`) a
/// saved one's changes (mitcad#2792).
fn auto_bottom(doc: &Document<MockKernel>, operation: Value, edited: Option<Value>) -> Value {
    let mut request = json!({"query": "cam_auto_bottom", "setup": 1, "operation": operation});
    if let Some(edited) = edited {
        request["edited"] = edited;
    }
    query(doc, request)
}

fn assert_resolved(answer: &Value, z: f64, source: &str) {
    assert_eq!(answer["bottom_source"], source, "{answer}");
    near(answer["resolved_bottom"].as_f64().unwrap(), z);
    assert!(answer.get("error").is_none(), "{answer}");
}

#[test]
fn the_panel_query_resolves_bottom_before_an_operation_is_kept() {
    let doc = plate();
    let floor = contour("Floor contour", "inside", vec![planar_face(FLOOR)]);
    assert_resolved(&auto_bottom(&doc, floor, None), -4.0, "picked_floor");
    assert_resolved(
        &auto_bottom(&doc, drill(vec![blind_hole()]), None),
        -5.0,
        "blind_hole",
    );
    let cutout = contour("Cutout", "outside", vec![planar_face(TOP)]);
    assert_resolved(&auto_bottom(&doc, cutout, None), -10.0, "stock_cutout");

    // Ambiguous picks: Generate's words; an explicit Bottom wins.
    let mixed = contour(
        "Mixed contours",
        "inside",
        vec![planar_face(TOP), planar_face(FLOOR)],
    );
    let answer = auto_bottom(&doc, mixed.clone(), None);
    let error = answer["error"]
        .as_str()
        .unwrap_or_else(|| panic!("{answer}"));
    assert!(
        error.starts_with("Auto Bottom needs level floor faces"),
        "{error}"
    );
    assert!(answer.get("resolved_bottom").is_none(), "{answer}");
    let mut explicit = mixed;
    explicit["depths"] = json!({"bottom": -10});
    assert_resolved(&auto_bottom(&doc, explicit, None), -10.0, "explicit");

    // No Auto Bottom of its own: a pocket.
    let pocket = json!({"kind": {"type": "pocket"}, "tool": 1, "inputs": [planar_face(FLOOR)]});
    assert_eq!(auto_bottom(&doc, pocket, None), json!({}));
    // Nothing was added.
    let operations = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    assert_eq!(operations["operations"], json!([]), "{operations}");
    // A new operation needs its kind.
    let request = json!({"query": "cam_auto_bottom", "setup": 1, "operation": {"tool": 1}});
    assert!(doc.query(&request.to_string()).is_err());
}

#[test]
fn the_panel_query_shows_a_saved_operations_stock_bottom_until_it_opts_in() {
    let mut doc = plate();
    let floor = add(
        &mut doc,
        contour("Floor contour", "inside", vec![planar_face(FLOOR)]),
    );
    let mut older: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let saved = &mut older["cam"]["setups"][0]["operations"][0];
    assert_eq!(
        saved.as_object_mut().unwrap().remove(POLICY),
        Some(json!(true))
    );
    let mut doc = Document::from_json(&older.to_string(), plate_kernel()).unwrap();
    doc.recompute();

    let answer = auto_bottom(&doc, json!({}), Some(floor.clone()));
    assert_resolved(&answer, -10.0, "legacy_stock_bottom");
    assert!(
        answer["warnings"][0]
            .as_str()
            .is_some_and(|text| text.starts_with("This saved operation uses the stock bottom")),
        "{answer}"
    );
    let opted = auto_bottom(
        &doc,
        json!({"auto_bottom_from_selection": true}),
        Some(floor),
    );
    assert_resolved(&opted, -4.0, "picked_floor");
    // The query changed nothing: the saved operation still uses the stock
    // bottom.
    let operations = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    assert!(
        operations["operations"][0].get(POLICY).is_none(),
        "{operations}"
    );
    assert_depths(
        &mut doc,
        &[("Floor contour", -10.0, Some("legacy_stock_bottom"))],
    );
    let refused = json!({"query": "cam_auto_bottom", "setup": 1, "operation": {}, "edited": 999});
    assert!(doc.query(&refused.to_string()).is_err());
}
