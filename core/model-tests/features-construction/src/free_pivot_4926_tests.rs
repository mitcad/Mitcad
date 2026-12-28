// SPDX-License-Identifier: MIT
//! Free Move's Pivot (mitcad#4926, GitHub mitcad/Mitcad#1673): a free move
//! by values keeps what its pivot is (`pivot_kind`): the middle of what
//! moves and a component's origin as the numbers of `pivot`, a picked
//! point (`pivot_point`) resolved where the feature finds it, so that the
//! move turns about that point and follows it when it moves. A preview
//! reports the resolved point for the panel's handles; what cannot be a
//! pivot is refused in words. The construction tests' kernel
//! (`prism_kernel`) gives the bodies' boxes.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::BodyUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

use crate::construction_tests::{REGION, assert_near, block, command, prism_kernel, query};

/// Adds a feature that evaluates; returns its uid.
fn added(doc: &mut Document<MockKernel>, def: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": def.clone()}));
    let uid = added["uid"].as_str().unwrap().to_owned();
    let feature = query(doc, json!({"query": "feature", "uid": uid}));
    assert_eq!(feature["status"], "ok", "{def}: {}", feature["error"]);
    uid
}

/// A construction point at (x, y, z) in the active component.
fn point_def(at: [f64; 3]) -> Value {
    json!({"type": "construction_point",
           "definition": {"type": "coordinates", "frame": "origin", "x": at[0], "y": at[1], "z": at[2]}})
}

/// A quarter turn about Z and `x` along X, about the pivot `extra` gives.
fn quarter_turn(x: f64, pivot: [f64; 3], extra: Value) -> Value {
    let mut transform = json!({"type": "free_values", "x": x, "y": 0, "z": 0,
                               "x_angle": 0, "y_angle": 0, "z_angle": "90 deg", "pivot": pivot});
    for (key, value) in extra.as_object().expect("an object") {
        transform[key] = value.clone();
    }
    transform
}

#[track_caller]
fn assert_bounds(doc: &Document<MockKernel>, body: &str, min: [f64; 3], max: [f64; 3]) {
    let uid: BodyUid = body.parse().unwrap();
    let bounds = doc
        .body_shape(uid)
        .unwrap_or_else(|| panic!("no body {body}"))
        .bounds
        .expect("bounds");
    assert_near(&json!(bounds.min), min);
    assert_near(&json!(bounds.max), max);
}

/// The reported case's Point: Free Move of the block (x 0..60, y 0..40,
/// z 0..20) with Z Angle 90 deg about a picked point at its corner
/// (60, 40, 0) turns it about that corner, whatever numbers `pivot` has;
/// the preview reports the point; the point moved to the origin turns the
/// block about the origin instead; saved and reopened, the kind and the
/// point stay.
#[test]
fn a_picked_pivot_point_turns_about_the_point_and_follows_it() {
    let mut doc = block();
    let point = added(&mut doc, point_def([60.0, 40.0, 0.0]));
    let transform = quarter_turn(
        0.0,
        [999.0, 999.0, 999.0],
        json!({"pivot_kind": "point", "pivot_point": point}),
    );
    // The preview reports the resolved point, in the feature's
    // component's coordinates.
    let preview = json!({"cmd": "add_feature",
                         "def": {"type": "move", "bodies": ["F2.b0"], "transform": transform}});
    let report: Value = serde_json::from_str(&doc.preview(&preview.to_string()).unwrap()).unwrap();
    assert_eq!(report["status"], "ok", "{report}");
    assert_eq!(report["motion"]["type"], "free_pivot", "{report}");
    assert_near(&report["motion"]["pivot"], [60.0, 40.0, 0.0]);
    let moved = added(
        &mut doc,
        json!({"type": "move", "bodies": ["F2.b0"], "transform": transform}),
    );
    // (x, y) -> (60 - (y - 40), 40 + (x - 60)).
    assert_bounds(&doc, "F2.b0", [60.0, -20.0, 0.0], [100.0, 40.0, 20.0]);
    let feature = query(&doc, json!({"query": "feature", "uid": moved}));
    assert_eq!(
        feature["def"]["transform"]["pivot_kind"], "point",
        "{feature}"
    );
    assert_eq!(
        feature["def"]["transform"]["pivot_point"], point,
        "{feature}"
    );

    // The point moved to the origin: the move follows it.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": point, "def": point_def([0.0, 0.0, 0.0])}),
    );
    assert_bounds(&doc, "F2.b0", [-40.0, 0.0, 0.0], [0.0, 60.0, 20.0]);

    let mut loaded = Document::from_json(&doc.to_json(), prism_kernel()).unwrap();
    loaded.recompute();
    assert_bounds(&loaded, "F2.b0", [-40.0, 0.0, 0.0], [0.0, 60.0, 20.0]);
    let feature = query(&loaded, json!({"query": "feature", "uid": moved}));
    assert_eq!(
        feature["def"]["transform"]["pivot_kind"], "point",
        "{feature}"
    );
    assert_eq!(
        feature["def"]["transform"]["pivot_point"], point,
        "{feature}"
    );
}

/// The reported case's Component Origin in an assembly: a component
/// placed 100 mm along X, its block 10 mm off its own origin, turned a
/// quarter about Z about that origin (the panel's pivot, the occurrence's
/// origin in the parent) and moved 5 mm along the parent's X, in one move:
/// the occurrence's origin goes to (105, 0, 0) and its axes turn. The kind
/// is kept, also saved and reopened; a move about the middle leaves it
/// out.
#[test]
fn a_component_origin_pivot_turns_the_occurrence_about_its_origin() {
    let mut doc = Document::new(prism_kernel());
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Part",
               "transform": {"translation": [100, 0, 0]}}),
    );
    command(
        &mut doc,
        json!([{"cmd": "sketch.create"},
               {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [10, 0], "width": 10, "height": 10},
               {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F1", "region": REGION}],
                "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
               {"cmd": "activate_component", "component": "Root"}]),
    );
    let path = doc.assembly().find_path("Part:1").expect("Part:1");
    let occurrence = *path.last().unwrap();
    let moved = added(
        &mut doc,
        json!({"type": "move_occurrence", "occurrences": [occurrence.to_string()],
               "transform": quarter_turn(5.0, [100.0, 0.0, 0.0],
                                         json!({"pivot_kind": "component_origin"}))}),
    );
    let placed = |doc: &Document<MockKernel>| doc.placement(occurrence).expect("placed");
    assert_near(&json!(placed(&doc).translation), [105.0, 0.0, 0.0]);
    // The occurrence's X along the parent's Y: a quarter turn about Z.
    assert_near(
        &json!(placed(&doc).apply_vector([1.0, 0.0, 0.0])),
        [0.0, 1.0, 0.0],
    );
    let feature = query(&doc, json!({"query": "feature", "uid": moved}));
    assert_eq!(
        feature["def"]["transform"]["pivot_kind"], "component_origin",
        "{feature}"
    );

    let loaded = Document::from_json(&doc.to_json(), prism_kernel()).unwrap();
    let feature = query(&loaded, json!({"query": "feature", "uid": moved}));
    assert_eq!(
        feature["def"]["transform"]["pivot_kind"], "component_origin",
        "{feature}"
    );

    // A move about the middle, as before: no `pivot_kind` written.
    let middle = added(
        &mut doc,
        json!({"type": "move_occurrence", "occurrences": [occurrence.to_string()],
               "transform": quarter_turn(0.0, [0.0; 3], json!({}))}),
    );
    let feature = query(&doc, json!({"query": "feature", "uid": middle}));
    assert!(
        feature["def"]["transform"].get("pivot_kind").is_none(),
        "{feature}"
    );

    // The same for an empty child (mitcad#7371, GitHub mitcad/Mitcad#2039)
    // of a parent turned a quarter about Z at (0, 200, 0), in a design
    // without a body: the panel's Middle is its origin, (10, 0, 0) in the
    // parent. Turned about it and moved 5 mm along the parent's X, the
    // design's Y; undone, redone and reopened; a block made in it
    // afterwards goes to the moved place.
    let mut doc = Document::new(prism_kernel());
    command(
        &mut doc,
        json!([{"cmd": "create_component", "name": "Parent",
                "transform": {"translation": [0, 200, 0],
                              "rotation": {"axis": [0, 0, 1], "angle": std::f64::consts::FRAC_PI_2}}},
               {"cmd": "create_component", "name": "Child",
                "transform": {"translation": [10, 0, 0]}},
               {"cmd": "activate_component", "component": "Parent"}]),
    );
    let path = doc
        .assembly()
        .find_path("Parent:1/Child:1")
        .expect("Child:1");
    let child = *path.last().unwrap();
    added(
        &mut doc,
        json!({"type": "move_occurrence", "occurrences": [child.to_string()],
               "transform": quarter_turn(5.0, [10.0, 0.0, 0.0], json!({}))}),
    );
    let origin = |doc: &Document<MockKernel>| json!(doc.path_transform(&path).translation);
    assert_near(&origin(&doc), [0.0, 215.0, 0.0]);
    doc.undo();
    assert_near(&origin(&doc), [0.0, 210.0, 0.0]);
    doc.redo();
    assert_near(&origin(&doc), [0.0, 215.0, 0.0]);

    let mut doc = Document::from_json(&doc.to_json(), prism_kernel()).unwrap();
    doc.recompute();
    assert_near(&origin(&doc), [0.0, 215.0, 0.0]);
    command(
        &mut doc,
        json!([{"cmd": "activate_component", "component": "Child"},
               {"cmd": "sketch.create"},
               {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 10, "height": 20},
               {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F2", "region": REGION}],
                "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}]),
    );
    assert_bounds(&doc, "F3.b0", [0.0, 0.0, 0.0], [10.0, 20.0, 10.0]);
    assert_near(&origin(&doc), [0.0, 215.0, 0.0]);
}

/// The error a move's definition is refused with, at once or by its
/// feature.
fn refusal(doc: &mut Document<MockKernel>, transform: Value) -> String {
    let command = json!({"cmd": "add_feature",
                         "def": {"type": "move", "bodies": ["F2.b0"], "transform": transform}});
    match doc.command(&command.to_string()) {
        Ok(answer) => {
            let answer: Value = serde_json::from_str(&answer).unwrap();
            let uid = answer["uid"].as_str().unwrap().to_owned();
            query(doc, json!({"query": "feature", "uid": uid}))["error"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        }
        Err(e) => e.to_string(),
    }
}

/// Pivot Point without its point, and a point with another Pivot, are
/// refused in words.
#[test]
fn a_pivot_point_goes_with_pivot_point_only() {
    let mut doc = block();
    let point = added(&mut doc, point_def([60.0, 40.0, 0.0]));
    let refused = refusal(
        &mut doc,
        quarter_turn(0.0, [0.0; 3], json!({"pivot_kind": "point"})),
    );
    assert!(
        refused.contains("a free move about a point needs its pivot point"),
        "{refused}"
    );
    let refused = refusal(
        &mut doc,
        quarter_turn(0.0, [0.0; 3], json!({"pivot_point": point})),
    );
    assert!(
        refused.contains("a free move has a pivot point only when it turns about a point"),
        "{refused}"
    );
}
