// SPDX-License-Identifier: MIT
//! 2D Chamfer on the mock kernel: the box (40 x 30 x 10) with its edge
//! along x = 40 from y = 0 to 30, and a step of the part (a second box
//! 20 x 16 x 10) beyond the edge's end. The chamfer mill's tip runs at the
//! width and the tip offset below the edge, beside it; a step in the
//! cone's way is refused in words with its place; the values it was given
//! and its defaults; the checks.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::kernel::Curve3;
use mitcad_model::notice::{FeatureError, NoticePlace, user_text_leaks};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const EDGE: &str = "E{F1:side1|F1:top}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A router with a 6 mm flat end mill (1) and a 12 mm 90-degree chamfer
/// mill with a sharp tip (2).
fn router() -> Value {
    json!({
        "id": "router",
        "machine": {
            "name": "Bench router",
            "controller": "grbl",
            "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
            "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                        "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000,
            "rapid_feed": 6000,
            "tool_changer": {"kind": "manual"}
        },
        "tools": {"tools": [
            {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
             "flute_length": 25, "length": 30,
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
            {"number": 2, "name": "12 mm chamfer mill", "shape": {"kind": "chamfer", "angle": 90, "tip_diameter": 0},
             "diameter": 12, "flute_length": 6, "length": 30,
             "cutting": {"spindle_rpm": 12000, "feed": 800, "plunge_feed": 200}}
        ]}
    })
}

/// The box with its edge at x = 40 from y = 0 to 30 and the step from
/// y = `step_at` to 16 mm beyond it, x 40 to 60, both 10 high; one setup
/// (its stock the bodies' box: work X and Y the design's, Z 0 at their
/// top).
fn part(step_at: f64) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.named_curves.borrow_mut().insert(
        EDGE.into(),
        Curve3::Line {
            start: [40.0, 0.0, 10.0],
            end: [40.0, 30.0, 10.0],
        },
    );
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [40, step_at],
             "length": 20, "width": 16, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {}},
        ]),
    );
    doc
}

/// A 2D Chamfer of the edge with the chamfer mill and the `values` given.
fn chamfer(values: Value) -> Value {
    let mut kind = json!({"type": "chamfer_2d", "side": "outside"});
    for (k, v) in values.as_object().unwrap() {
        kind[k] = v.clone();
    }
    json!({"kind": kind, "tool": 2,
           "inputs": [{"kind": "edges", "body": "F1.b0", "edges": [EDGE]}]})
}

/// The operation's toolpath bounds, or its error as it is given.
fn generate(doc: &mut Document<MockKernel>, operation: Value) -> Result<[[f64; 3]; 2], String> {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let path = paths["operations"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    if let Some(e) = path.get("error").and_then(Value::as_str) {
        return Err(e.to_owned());
    }
    let b = &path["bounds"];
    Ok(std::array::from_fn(|i| {
        std::array::from_fn(|k| b[i][k].as_f64().unwrap())
    }))
}

/// The refusal's message (checked for names and coordinates) and its one
/// place, a point in the design.
fn refusal(text: &str) -> (String, [f64; 3]) {
    let error = FeatureError::from_text(text);
    assert_eq!(user_text_leaks(&error.message), None, "{text}");
    match error.places.as_slice() {
        [NoticePlace::Point { at }] => (error.message, *at),
        other => panic!("one point expected: {other:?} in {text}"),
    }
}

#[test]
fn the_tip_runs_below_the_edge_beside_it() {
    // 1 mm wide with the 0.5 mm tip offset a sharp tip gets by default:
    // the tip 1.5 below the top (work Z 0), on x = 40.5... the tip offset's
    // 0.5 tan 45 out from the edge.
    let mut doc = part(39.0);
    let b = generate(&mut doc, chamfer(json!({"width": 1}))).unwrap();
    assert!((b[0][2] + 1.5).abs() < 1e-6, "{b:?}");
    assert!(
        (b[0][0] - 40.5).abs() < 1e-6 && (b[1][0] - 40.5).abs() < 1e-6,
        "{b:?}"
    );
    // Given: 2 mm wide, no tip offset: 2 below, on the edge's line (a
    // tenth of a micron out).
    let b = generate(&mut doc, chamfer(json!({"width": 2, "tip_offset": 0}))).unwrap();
    assert!((b[0][2] + 2.0).abs() < 1e-6, "{b:?}");
    assert!((b[0][0] - 40.0).abs() < 1e-3, "{b:?}");
}

#[test]
fn a_step_in_the_cones_way_is_refused_with_its_place() {
    // The step 1 mm past the edge's end: the cone, 1.5 across at the top
    // round the end's center (40.5, 30), reaches it.
    let mut doc = part(31.0);
    let e = generate(&mut doc, chamfer(json!({"width": 1}))).unwrap_err();
    let (message, at) = refusal(&e);
    assert!(message.contains("beside the chamfer"), "{message}");
    assert!(at[1] > 31.0 - 1e-6 && at[1] < 32.0, "{at:?}");
    // With room it is cut; with a Chamfer Clearance of 10 mm not.
    let mut doc = part(34.0);
    generate(&mut doc, chamfer(json!({"width": 1}))).unwrap();
    assert!(generate(&mut doc, chamfer(json!({"width": 1, "clearance": 10}))).is_err());
}

#[test]
fn its_values_and_their_defaults() {
    let doc = part(39.0);
    let auto = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1, "changes": chamfer(json!({}))}),
    );
    let v = &auto["values"];
    assert_eq!(
        v["chamfer_width"],
        json!({"value": 0.5, "source": "default"}),
        "{auto}"
    );
    assert_eq!(
        v["chamfer_tip_offset"],
        json!({"value": 0.5, "source": "sharp_tip"}),
        "{auto}"
    );
    assert_eq!(
        v["chamfer_clearance"],
        json!({"value": 0.0, "source": "default"}),
        "{auto}"
    );
    assert!(v.get("step_down").is_none(), "{auto}");
    let auto = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1,
               "changes": chamfer(json!({"width": 0.8, "tip_offset": 0.2}))}),
    );
    assert_eq!(
        auto["values"]["chamfer_width"],
        json!({"value": 0.8, "source": "set"})
    );
    assert_eq!(
        auto["values"]["chamfer_tip_offset"],
        json!({"value": 0.2, "source": "set"})
    );
}

#[test]
fn checks_in_words() {
    let mut doc = part(39.0);
    let add = |doc: &mut Document<MockKernel>, op: Value| {
        doc.command(&json!({"cmd": "cam_operation_add", "setup": 1, "operation": op}).to_string())
    };
    let e = add(&mut doc, chamfer(json!({"width": 0})))
        .unwrap_err()
        .to_string();
    assert!(e.contains("Chamfer Width"), "{e}");
    let e = add(&mut doc, chamfer(json!({"tip_offset": -1})))
        .unwrap_err()
        .to_string();
    assert!(e.contains("Chamfer Tip Offset"), "{e}");
    let mut deep = chamfer(json!({}));
    deep["depths"] = json!({"bottom": -3});
    let e = add(&mut doc, deep).unwrap_err().to_string();
    assert!(e.contains("no Bottom"), "{e}");
    let mut tabs = chamfer(json!({}));
    tabs["entry"] = json!({"kind": "ramp", "angle": 2});
    assert!(add(&mut doc, tabs).is_err());
    // A flat end mill is refused when it is generated.
    let mut flat = chamfer(json!({}));
    flat["tool"] = json!(1);
    let e = generate(&mut doc, flat).unwrap_err();
    assert!(e.contains("chamfer mill"), "{e}");
    // Saved and read back as it was.
    let op = chamfer(json!({"width": "1 mm", "tip_offset": 0.25, "clearance": 0.5}));
    generate(&mut doc, op).unwrap();
    let ops = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    let kind = ops["operations"].as_array().unwrap().last().unwrap()["kind"].clone();
    assert_eq!(kind["type"], json!("chamfer_2d"), "{ops}");
    assert_eq!(kind["tip_offset"], json!(0.25), "{ops}");
}

// A sloped edge chain (mitcad#4157): the box's edge at x = 40 given as
// `curves`, the step far away (y 45 to 61).

/// A second edge of the box's top at x = 40.
const SLOPE: &str = "E{F1:side2|F1:top}";

/// The box and the far step, with `EDGE` and `SLOPE` the curves given.
fn sloped_part(edge: [[f64; 3]; 2], slope: [[f64; 3]; 2]) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    for (name, [start, end]) in [(EDGE, edge), (SLOPE, slope)] {
        kernel
            .named_curves
            .borrow_mut()
            .insert(name.into(), Curve3::Line { start, end });
    }
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [40, 45],
             "length": 20, "width": 16, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {}},
        ]),
    );
    doc
}

/// A 2D Chamfer (or, with `kind`, another operation) of both edges, its
/// retract height 5 mm above the top.
fn of_both(kind: Value) -> Value {
    json!({"kind": kind, "tool": 2,
           "heights": {"clearance": 15, "retract": 5},
           "inputs": [{"kind": "edges", "body": "F1.b0", "edges": [EDGE, SLOPE]}]})
}

/// The operation's cutting moves' ends (work coordinates), or its error.
fn cuts(doc: &mut Document<MockKernel>, operation: Value) -> Result<Vec<[f64; 3]>, String> {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let path = paths["operations"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    if let Some(e) = path.get("error").and_then(Value::as_str) {
        return Err(e.to_owned());
    }
    Ok(path["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["kind"] != json!("rapid"))
        .map(|m| std::array::from_fn(|k| m["to"][k].as_f64().unwrap()))
        .collect())
}

#[test]
fn a_sloped_edge_chain_is_chamfered_along_its_slope() {
    // Level along the box's top from y = 0 to 20, then rising 2 mm over
    // the last 10 above it.
    let mut doc = sloped_part(
        [[40.0, 0.0, 10.0], [40.0, 20.0, 10.0]],
        [[40.0, 20.0, 10.0], [40.0, 30.0, 12.0]],
    );
    let chamfer_2d = json!({"type": "chamfer_2d", "side": "outside", "width": 1});
    let pts = cuts(&mut doc, of_both(chamfer_2d)).unwrap();
    let beside: Vec<[f64; 3]> = pts
        .into_iter()
        .filter(|p| (p[0] - 40.5).abs() < 1e-6 && p[2] < 4.0)
        .collect();
    // The tip 1.5 below the level part's start (work Z 0 at the top), and
    // at the chain's high end below it by the depth the slope of 1 in 5
    // asks for.
    let low = beside.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    assert!((low + 1.5).abs() < 1e-6, "{beside:?}");
    let end = beside
        .iter()
        .find(|p| (p[1] - 30.0).abs() < 1e-6)
        .unwrap_or_else(|| panic!("{beside:?}"));
    let expected = 2.0 - 1.5 * (1.0f64 - 0.2 * 0.2).sqrt();
    assert!((end[2] - expected).abs() < 1e-6, "{end:?}: {expected}");
    // Another operation keeps refusing edges that are not level.
    let contour = json!({"type": "contour", "side": "outside"});
    let mut flat = of_both(contour);
    flat["tool"] = json!(1);
    flat["depths"] = json!({"bottom": -3});
    let e = cuts(&mut doc, flat).unwrap_err();
    assert!(e.contains("not level with the work plane"), "{e}");
}

#[test]
fn the_part_standing_above_a_sloped_edge_is_refused_with_its_place() {
    // The edge sinking from the box's top (work Z 0) to 2 mm below it at
    // y = 0: the box's top there stands over the chamfer mill's cone.
    let mut doc = sloped_part(
        [[40.0, 30.0, 10.0], [40.0, 20.0, 9.0]],
        [[40.0, 20.0, 9.0], [40.0, 0.0, 8.0]],
    );
    let chamfer_2d = json!({"type": "chamfer_2d", "side": "outside", "width": 1});
    let e = cuts(&mut doc, of_both(chamfer_2d)).unwrap_err();
    let (message, at) = refusal(&e);
    assert!(message.contains("beside the chamfer"), "{message}");
    // On the box, below its top.
    assert!(at[0] <= 40.0 + 1e-6 && at[2] <= 10.0 + 1e-6, "{at:?}");
}

/// The operations whose cuts into the part Simulate finds.
pub(crate) fn gouging(doc: &Document<MockKernel>) -> Vec<u64> {
    query(doc, json!({"query": "cam_playback", "setup": 1}))["problems"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["kind"] == json!("gouge"))
        .map(|p| p["operation"].as_u64().unwrap())
        .collect()
}

/// A wide chamfer of an edge the model has sharp is no problem for the
/// check before Post Process; a facing pass into the same part is.
#[test]
fn a_wide_chamfer_is_no_cut_into_the_part() {
    let mut doc = part(39.0);
    generate(&mut doc, chamfer(json!({"width": 3, "tip_offset": 0.5}))).unwrap();
    assert_eq!(gouging(&doc), Vec::<u64>::new());
    let face = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -0.8}}}),
    )["operation"]
        .as_u64()
        .unwrap();
    let found = gouging(&doc);
    assert!(
        !found.is_empty() && found.iter().all(|o| *o == face),
        "{found:?}"
    );
}
