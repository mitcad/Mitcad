// SPDX-License-Identifier: MIT
//! A Contour outside an open outline: its tangential extension and its
//! lead arcs checked against the setup's bodies at the cut's depths
//! (mitcad#3079), on the mock kernel: the box (40 x 30 x 10) with its edge
//! along x = 40 from y = 0 to 30, and a step of the part (a second box
//! 20 x 16 x 10) standing beyond the edge's end. Into the step: refused in
//! words, the place given; with room: generated as before.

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

/// A router with a 6 mm flat end mill (1).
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
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}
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

/// An Outside Contour of the edge down to the bottom of the bodies, with
/// a tangential extension and a lead of the radii given.
fn contour(extension: Option<f64>, lead: Option<f64>) -> Value {
    let mut op = json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
        "inputs": [{"kind": "edges", "body": "F1.b0", "edges": [EDGE]}],
        "depths": {"bottom": -10}});
    if let Some(e) = extension {
        op["tangential_extension"] = json!(e);
    }
    if let Some(r) = lead {
        op["lead"] = json!({"radius": r});
    }
    op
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
fn an_extension_into_a_step_of_the_part_is_refused_with_its_place() {
    // The cut 3 mm beyond the edge ends at y = 30, the tool reaching
    // y = 33, short of the step at y = 34; the 5 mm extension runs on to
    // y = 35.
    let mut doc = part(34.0);
    let e = generate(&mut doc, contour(Some(5.0), None)).unwrap_err();
    let (message, at) = refusal(&e);
    assert_eq!(
        message,
        "The tangential extension runs into the part; make it shorter."
    );
    assert!((at[0] - 43.0).abs() < 1e-6, "{at:?}");
    assert!(at[1] > 31.0 && at[1] < 34.0, "{at:?}");
    assert!(at[2] > 0.0 && at[2] < 10.0, "{at:?}");
}

#[test]
fn a_lead_into_a_step_of_the_part_is_refused_with_its_place() {
    // No extension: the 5 mm lead arc at the edge's end swings out to
    // (48, 35), the tool reaching y = 38.
    let mut doc = part(34.0);
    let e = generate(&mut doc, contour(None, Some(5.0))).unwrap_err();
    let (message, at) = refusal(&e);
    assert_eq!(
        message,
        "A lead in or out runs into the part; make its radius or length smaller."
    );
    assert!(at[0] > 43.0 - 1e-6 && at[0] < 48.0 + 1e-6, "{at:?}");
    assert!(at[1] > 31.0 && at[1] < 35.0 + 1e-6, "{at:?}");
}

#[test]
fn with_room_beside_the_step_the_contour_is_generated_as_before() {
    // The step from y = 39 on: the extension's tool reaches y = 38, the
    // lead's too.
    let mut doc = part(39.0);
    let b = generate(&mut doc, contour(Some(5.0), None)).unwrap();
    assert!(
        (b[0][1] + 5.0).abs() < 1e-6 && (b[1][1] - 35.0).abs() < 1e-6,
        "{b:?}"
    );
    assert!(
        (b[0][0] - 43.0).abs() < 1e-6 && (b[1][0] - 43.0).abs() < 1e-6,
        "{b:?}"
    );
    let b = generate(&mut doc, contour(None, Some(5.0))).unwrap();
    assert!((b[1][0] - 48.0).abs() < 1e-6, "{b:?}");
}

#[test]
fn moving_the_step_makes_the_contour_out_of_date() {
    // The check reads the setup's bodies: an edit of the step's body
    // changes the operation's inputs, though the operation picks only the
    // other body's edge and the stock round them stays the same.
    let mut doc = part(39.0);
    generate(&mut doc, contour(Some(5.0), None)).unwrap();
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let state = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["state"].clone()
    };
    assert_eq!(state(&doc), json!("up_to_date"));
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": {"type": "box", "plane": "xy",
               "corner": [40, 34], "length": 20, "width": 21, "height": 10,
               "operation": "new_body"}}),
    );
    assert_ne!(state(&doc), json!("up_to_date"));
}
