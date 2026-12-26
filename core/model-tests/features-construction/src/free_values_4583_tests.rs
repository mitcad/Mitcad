// SPDX-License-Identifier: MIT
//! Free Move by values (mitcad#4583, GitHub mitcad/Mitcad#1601): Move/Copy's
//! and Move Face's Free Move keep their X, Y and Z Distance and X, Y and Z
//! Angle as written (`free_values`), so that a parameter or an expression
//! in them stays and a change of the parameter moves again: a body, a
//! rotation about the pivot in the panel's order (about X, then Y, then
//! Z), a curve and a copy, an occurrence in a nested component and Move
//! Face's faces; undo and redo, saved and reopened. The construction
//! tests' kernel (`prism_kernel`) gives the bodies' boxes and the curves; the
//! mock kernel's history the motion of Move Face's faces.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::BodyUid;
use mitcad_model::test_support::block as mock_block;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::FaceName;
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

/// A Free Move by values; the distances and angles as written.
fn free(moved: [Value; 3], angles: [Value; 3], pivot: [f64; 3]) -> Value {
    let [x, y, z] = moved;
    let [x_angle, y_angle, z_angle] = angles;
    json!({"type": "free_values", "x": x, "y": y, "z": z,
           "x_angle": x_angle, "y_angle": y_angle, "z_angle": z_angle, "pivot": pivot})
}

/// The distances alone, no turn, about the origin.
fn shift(x: Value, y: Value, z: Value) -> Value {
    free([x, y, z], [json!(0), json!(0), json!(0)], [0.0; 3])
}

fn set(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": name, "expression": expression}),
    );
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

/// The block of [`block`] (x 0..60, y 0..40, z 0..20) and a 50 mm user
/// parameter `dist`.
fn block_and_parameter() -> Document<MockKernel> {
    let mut doc = block();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "dist", "expression": "50 mm"}),
    );
    doc
}

/// The reported case: X Distance the parameter `dist` (50 mm) moves the
/// body 50 mm, and `dist` set to 100 mm moves it 100 mm from where it
/// was before the move. The definition keeps the parameter's name, also
/// saved and reopened, where a change of it moves the body again. Undo
/// and redo of the change take the body back and forth.
#[test]
fn a_parameter_in_x_distance_moves_the_body_again_when_it_changes() {
    let mut doc = block_and_parameter();
    let uid = added(
        &mut doc,
        json!({"type": "move", "bodies": ["F2.b0"],
               "transform": shift(json!("dist"), json!(0), json!(0))}),
    );
    assert_bounds(&doc, "F2.b0", [50.0, 0.0, 0.0], [110.0, 40.0, 20.0]);
    let feature = query(&doc, json!({"query": "feature", "uid": uid}));
    assert_eq!(feature["def"]["transform"]["type"], "free_values");
    assert_eq!(feature["def"]["transform"]["x"], "dist");

    set(&mut doc, "dist", "100 mm");
    assert_bounds(&doc, "F2.b0", [100.0, 0.0, 0.0], [160.0, 40.0, 20.0]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_bounds(&doc, "F2.b0", [50.0, 0.0, 0.0], [110.0, 40.0, 20.0]);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_bounds(&doc, "F2.b0", [100.0, 0.0, 0.0], [160.0, 40.0, 20.0]);

    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let stored = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid.as_str())
        .expect("the move");
    assert_eq!(stored["transform"]["type"], "free_values", "{stored}");
    assert_eq!(stored["transform"]["x"], "dist", "{stored}");
    let mut loaded = Document::from_json(&saved, prism_kernel()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.to_json(), saved);
    assert_bounds(&loaded, "F2.b0", [100.0, 0.0, 0.0], [160.0, 40.0, 20.0]);
    set(&mut loaded, "dist", "30 mm");
    assert_bounds(&loaded, "F2.b0", [30.0, 0.0, 0.0], [90.0, 40.0, 20.0]);
}

/// Typed expressions stay too: X Distance `dist / 2 + 5 mm` and Z
/// Distance `-dist / 10` follow `dist`; undo of the move takes the body
/// back to where it was, redo moves it again.
#[test]
fn typed_expressions_follow_their_parameters() {
    let mut doc = block_and_parameter();
    added(
        &mut doc,
        json!({"type": "move", "bodies": ["F2.b0"],
               "transform": shift(json!("dist / 2 + 5 mm"), json!("2 mm"), json!("-dist / 10"))}),
    );
    assert_bounds(&doc, "F2.b0", [30.0, 2.0, -5.0], [90.0, 42.0, 15.0]);
    set(&mut doc, "dist", "100 mm");
    assert_bounds(&doc, "F2.b0", [55.0, 2.0, -10.0], [115.0, 42.0, 10.0]);
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_bounds(&doc, "F2.b0", [0.0, 0.0, 0.0], [60.0, 40.0, 20.0]);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_bounds(&doc, "F2.b0", [30.0, 2.0, -5.0], [90.0, 42.0, 15.0]);
}

/// The angles turn about the pivot, about X first, then Y, then Z, as the
/// panel's handles do, and an angle parameter turns it again: 90 degrees
/// about X then 90 about Z about the origin takes the block to x 0..20,
/// y 0..60, z 0..40 (about Z first it would be x -40..0, y -20..0,
/// z 0..60). About the block's middle a quarter turn about Z keeps the
/// middle where it is, moved by the distances.
#[test]
fn angles_turn_about_the_pivot_in_the_panels_order() {
    let mut doc = block_and_parameter();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "turn", "expression": "90 deg"}),
    );
    added(
        &mut doc,
        json!({"type": "move", "bodies": ["F2.b0"],
               "transform": free([json!(0), json!(0), json!(0)],
                                 [json!("turn"), json!(0), json!("90 deg")], [0.0; 3])}),
    );
    assert_bounds(&doc, "F2.b0", [0.0, 0.0, 0.0], [20.0, 60.0, 40.0]);
    // No turn about X: the quarter about Z alone.
    set(&mut doc, "turn", "0 deg");
    assert_bounds(&doc, "F2.b0", [-40.0, 0.0, 0.0], [0.0, 60.0, 20.0]);

    let mut doc = block_and_parameter();
    added(
        &mut doc,
        json!({"type": "move", "bodies": ["F2.b0"],
               "transform": free([json!("dist"), json!(0), json!(0)],
                                 [json!(0), json!(0), json!("90 deg")], [30.0, 20.0, 10.0])}),
    );
    assert_bounds(&doc, "F2.b0", [60.0, -10.0, 0.0], [100.0, 50.0, 20.0]);
    set(&mut doc, "dist", "100 mm");
    assert_bounds(&doc, "F2.b0", [110.0, -10.0, 0.0], [150.0, 50.0, 20.0]);
}

/// The `feature_curves` query's curve of a feature.
fn drawn_curve(doc: &Document<MockKernel>, uid: &str) -> Option<Vec<[f64; 3]>> {
    let curves = query(doc, json!({"query": "feature_curves"}));
    let curve = curves
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["uid"] == uid)?;
    Some(
        curve["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| std::array::from_fn(|i| p[i].as_f64().unwrap()))
            .collect(),
    )
}

#[track_caller]
fn assert_curve_moved(curve: &[[f64; 3]], moved: &[[f64; 3]], by: [f64; 3]) {
    assert_eq!(curve.len(), moved.len());
    for (p, q) in curve.iter().zip(moved) {
        assert_near(&json!(q), [p[0] + by[0], p[1] + by[1], p[2] + by[2]]);
    }
}

/// A Helix Curve moved by `dist` along X: the move's own curve, the helix
/// no longer drawn where it was; with Create Copy (a body copied too) the
/// helix and the block stay and the copies follow `dist`.
#[test]
fn curves_and_copies_follow_the_parameter() {
    let mut doc = block_and_parameter();
    let helix = added(
        &mut doc,
        json!({"type": "helix_curve", "axis": "z", "radius": 5, "pitch": 2, "revolutions": 3}),
    );
    let around = drawn_curve(&doc, &helix).expect("the helix is drawn");
    let moved = added(
        &mut doc,
        json!({"type": "move", "bodies": [], "curves": [helix],
               "transform": shift(json!("dist"), json!(0), json!(0))}),
    );
    assert_eq!(drawn_curve(&doc, &helix), None, "the helix moved");
    let curve = drawn_curve(&doc, &moved).expect("the move's curve");
    assert_curve_moved(&around, &curve, [50.0, 0.0, 0.0]);
    set(&mut doc, "dist", "100 mm");
    let curve = drawn_curve(&doc, &moved).expect("the move's curve");
    assert_curve_moved(&around, &curve, [100.0, 0.0, 0.0]);

    let mut doc = block_and_parameter();
    let helix = added(
        &mut doc,
        json!({"type": "helix_curve", "axis": "z", "radius": 5, "pitch": 2, "revolutions": 3}),
    );
    let copied = added(
        &mut doc,
        json!({"type": "move", "bodies": ["F2.b0"], "curves": [helix], "copy": true,
               "transform": shift(json!(0), json!("dist"), json!(0))}),
    );
    assert_eq!(drawn_curve(&doc, &helix).as_deref(), Some(&around[..]));
    let copy = drawn_curve(&doc, &copied).expect("the copy's curve");
    assert_curve_moved(&around, &copy, [0.0, 50.0, 0.0]);
    let copy_body = format!("{copied}.b0");
    assert_bounds(&doc, "F2.b0", [0.0, 0.0, 0.0], [60.0, 40.0, 20.0]);
    assert_bounds(&doc, &copy_body, [0.0, 50.0, 0.0], [60.0, 90.0, 20.0]);
    set(&mut doc, "dist", "100 mm");
    let copy = drawn_curve(&doc, &copied).expect("the copy's curve");
    assert_curve_moved(&around, &copy, [0.0, 100.0, 0.0]);
    assert_bounds(&doc, "F2.b0", [0.0, 0.0, 0.0], [60.0, 40.0, 20.0]);
    assert_bounds(&doc, &copy_body, [0.0, 100.0, 0.0], [60.0, 140.0, 20.0]);
}

/// An occurrence of Inner placed in Outer (100 mm along Y there), Outer
/// in the root: a move of Inner:1 in Outer turns it a quarter about
/// Outer's Z about Outer's origin and moves it `dist` along Outer's X, its
/// placement in Outer following `dist`; saved and reopened, the same.
#[test]
fn an_occurrence_in_a_nested_component_follows_the_parameter() {
    let mut doc = Document::new(prism_kernel());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "dist", "expression": "50 mm"}),
    );
    let outer = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Outer",
               "transform": {"translation": [200, 0, 0]}}),
    );
    let outer = outer["component"].as_str().expect("a component").to_owned();
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Inner",
               "transform": {"translation": [0, 100, 0]}}),
    );
    command(
        &mut doc,
        json!([{"cmd": "sketch.create"},
               {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 10, "height": 10},
               {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F1", "region": REGION}],
                "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
               {"cmd": "activate_component", "component": outer}]),
    );
    let path = doc
        .assembly()
        .find_path("Outer:1/Inner:1")
        .expect("Inner:1 in Outer:1");
    let inner = *path.last().unwrap();
    added(
        &mut doc,
        json!({"type": "move_occurrence", "occurrences": [inner.to_string()],
               "transform": free([json!("dist"), json!(0), json!(0)],
                                 [json!(0), json!(0), json!("90 deg")], [0.0; 3])}),
    );
    // (0, 100, 0) turned a quarter about Z is (-100, 0, 0), then `dist`
    // along X.
    let placed = |doc: &Document<MockKernel>| doc.placement(inner).expect("placed").translation;
    assert_near(&json!(placed(&doc)), [-50.0, 0.0, 0.0]);
    set(&mut doc, "dist", "100 mm");
    assert_near(&json!(placed(&doc)), [0.0, 0.0, 0.0]);
    let mut loaded = Document::from_json(&doc.to_json(), prism_kernel()).unwrap();
    loaded.recompute();
    assert_near(&json!(placed(&loaded)), [0.0, 0.0, 0.0]);
    set(&mut loaded, "dist", "20 mm");
    assert_near(&json!(placed(&loaded)), [-80.0, 0.0, 0.0]);
}

/// Move Face's Free Move keeps its values as Move/Copy's: the block's top
/// face lifted by `lift` follows it, with undo and redo; saved and
/// reopened, the parameter's name stays.
#[test]
fn move_face_follows_the_parameter() {
    let mut b = mock_block();
    b.doc
        .command(&json!({"cmd": "add_parameter", "name": "lift", "expression": "5 mm"}).to_string())
        .unwrap();
    let top = FaceName::end(b.extrude, b.region.clone()).to_string();
    let def = json!({"type": "move_face", "body": b.body.to_string(), "faces": [top],
                     "transform": {"type": "free_values", "x": 0, "y": 0, "z": "lift",
                                   "x_angle": 0, "y_angle": 0, "z_angle": 0,
                                   "pivot": [30, 20, 20]}});
    let added: Value = serde_json::from_str(
        &b.doc
            .command(&json!({"cmd": "add_feature", "def": def}).to_string())
            .unwrap(),
    )
    .unwrap();
    let uid = added["uid"].as_str().unwrap().to_owned();
    assert!(
        b.history(b.body).ends_with("1 faces,0,0,5)"),
        "{}",
        b.history(b.body)
    );
    let set_lift = |b: &mut mitcad_model::test_support::Block, value: &str| {
        b.doc
            .command(
                &json!({"cmd": "set_parameter", "name": "lift", "expression": value}).to_string(),
            )
            .unwrap();
    };
    set_lift(&mut b, "8 mm");
    assert!(
        b.history(b.body).ends_with("1 faces,0,0,8)"),
        "{}",
        b.history(b.body)
    );
    b.doc.command(&json!({"cmd": "undo"}).to_string()).unwrap();
    assert!(b.history(b.body).ends_with("1 faces,0,0,5)"));
    b.doc.command(&json!({"cmd": "redo"}).to_string()).unwrap();
    assert!(b.history(b.body).ends_with("1 faces,0,0,8)"));
    let feature: Value = serde_json::from_str(
        &b.doc
            .query(&json!({"query": "feature", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(feature["def"]["transform"]["z"], "lift", "{feature}");
}

/// What cannot be a free move by values is refused in words: axes that
/// are not a rotation, a pivot that is not a point.
#[test]
fn axes_that_are_no_rotation_are_refused() {
    let mut doc = block_and_parameter();
    let mut transform = shift(json!(1), json!(0), json!(0));
    transform["axes"] = json!([[2, 0, 0], [0, 1, 0], [0, 0, 1]]);
    let command = json!({"cmd": "add_feature",
                         "def": {"type": "move", "bodies": ["F2.b0"], "transform": transform}});
    let refused = match doc.command(&command.to_string()) {
        Ok(answer) => {
            let answer: Value = serde_json::from_str(&answer).unwrap();
            let uid = answer["uid"].as_str().unwrap().to_owned();
            query(&doc, json!({"query": "feature", "uid": uid}))["error"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        }
        Err(e) => e.to_string(),
    };
    assert!(
        refused.contains("a free move's axes must be a rotation"),
        "{refused}"
    );
}
