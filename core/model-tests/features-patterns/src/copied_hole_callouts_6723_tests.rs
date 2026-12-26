// SPDX-License-Identifier: MIT
//! Hole callouts on a pattern's copies (mitcad#6723) with the mock kernel:
//! a copy's callout has the sizes the pattern built it with. A Size per
//! Step's copy its diameters scaled and its depths its own, a tapped one the
//! size its thread takes; a copy of stepped parameters their values there;
//! one that a `scale` or a pattern of bodies scales whole its depths too;
//! copies of copies both patterns' sizes. A copy of the hole's size writes
//! what the hole writes. Scaled across the pattern only, the threads query
//! lists a copy's thread by the factor within the plane.
//!
//! The real kernel's copies: `tools/cli/drawing-scaled-copy-callout-test.py`.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::block;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

/// The block's top face (z = 20).
const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";
const WALL: &str = "F3:hole0.wall";

fn command(doc: &mut Document<MockKernel>, command: &Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Document<MockKernel>, query: &Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// Adds a feature, which must be built: a pattern that fails has no copies.
#[track_caller]
fn add(doc: &mut Document<MockKernel>, def: &Value) {
    command(doc, &json!({"cmd": "add_feature", "def": def}));
    let uid = doc.features().last().expect("the feature").uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{def}");
}

/// The 60 × 40 × 20 block with Hole1 (F3) into its top at (8, 20): 6 mm
/// across, `depth` (10 mm) deep, with `extra`'s fields.
fn holed(extra: &Value) -> Document<MockKernel> {
    let mut doc = block().doc;
    doc.kernel().measures_selections.set(true);
    command(
        &mut doc,
        &json!({"cmd": "add_parameter", "name": "depth", "value": "10 mm"}),
    );
    let mut hole = json!({"type": "hole",
        "placement": {"type": "face", "body": "F2.b0", "face": TOP, "points": [[8, 20, 20]]},
        "diameter": 6, "extent": {"type": "distance", "depth": "depth"}});
    for (key, value) in extra.as_object().unwrap() {
        hole[key] = value.clone();
    }
    add(&mut doc, &hole);
    doc
}

/// A pattern of `feature`: 3 along `axis`, 12 apart, the direction with
/// `extra`'s fields.
fn along(axis: &str, feature: &str, extra: &Value) -> Value {
    let mut direction = json!({"axis": axis, "quantity": 3, "distance": 12});
    for (key, value) in extra.as_object().unwrap() {
        direction[key] = value.clone();
    }
    json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": [feature]},
           "direction1": direction, "distance_type": "spacing", "compute": "adjust"})
}

/// The lines of a hole callout on `face` of `body`.
fn lines(doc: &mut Document<MockKernel>, body: &str, face: &str) -> Value {
    let added = command(
        doc,
        &json!({"cmd": "add_annotation", "kind": "hole_callout",
                "a": {"body": body, "face": face}}),
    );
    query(doc, &json!({"query": "annotations"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == added["name"])
        .unwrap_or_else(|| panic!("no annotation {added}"))["label"]["lines"]
        .clone()
}

fn copy(k: u32) -> String {
    format!("F4:inst{k}({WALL})")
}

/// How the copy that `copies` name (outermost first) was built: its depth
/// parameter's value where it has values of its own, its factor, and what
/// it was scaled by afterwards across and along its axis.
fn built(doc: &Document<MockKernel>, copies: &[(u64, &str)]) -> (Option<f64>, f64, (f64, f64)) {
    let copies: Vec<(FeatureUid, String)> = copies
        .iter()
        .map(|(uid, role)| (FeatureUid(*uid), (*role).to_owned()))
        .collect();
    let copy = doc.copied_hole(FeatureUid(3), &copies);
    let depth = doc.parameters().find("depth").unwrap();
    (
        copy.values().map(|v| v.value(depth).unwrap()),
        copy.factor(),
        copy.stretch(|| Some([0.0, 0.0, 1.0])).unwrap(),
    )
}

fn assert_built(
    got: (Option<f64>, f64, (f64, f64)),
    depth: Option<f64>,
    factor: f64,
    stretch: f64,
) {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert!(
        got.0.is_some() == depth.is_some()
            && near(got.0.unwrap_or(0.0), depth.unwrap_or(0.0))
            && near(got.1, factor)
            && near(got.2.0, stretch)
            && near(got.2.1, stretch),
        "{got:?}, expected {depth:?}, {factor}, {stretch}"
    );
}

#[test]
fn a_size_per_steps_copies_write_their_own_diameters() {
    let ninety = json!({"size_step": 90});
    let mut doc = holed(&json!({}));
    add(&mut doc, &along("x", "F3", &ninety));
    assert_eq!(lines(&mut doc, "F2.b0", WALL), json!(["Ø6 ↧ 10"]));
    assert_eq!(lines(&mut doc, "F2.b0", &copy(1)), json!(["Ø5.4 ↧ 10"]));
    assert_eq!(lines(&mut doc, "F2.b0", &copy(2)), json!(["Ø4.86 ↧ 10"]));

    // A counterbore's diameter with it, its depth its own; a countersink's
    // angle too.
    let mut doc = holed(&json!({"extent": {"type": "through_all"},
        "kind": {"type": "counterbore", "diameter": 11, "depth": 4}}));
    add(&mut doc, &along("x", "F3", &ninety));
    assert_eq!(
        lines(&mut doc, "F2.b0", &copy(1)),
        json!(["Ø5.4 THRU", "⌴ Ø9.9 ↧ 4"])
    );
    let mut doc = holed(&json!({"kind": {"type": "countersink", "diameter": 12,
        "angle": std::f64::consts::FRAC_PI_2}}));
    add(&mut doc, &along("x", "F3", &ninety));
    assert_eq!(
        lines(&mut doc, "F2.b0", &copy(1)),
        json!(["Ø5.4 ↧ 10", "⌵ Ø10.8 × 90°"])
    );

    // A tapped hole's copies: M10 at 9 and 8.1 mm.
    let mut doc = holed(&json!({"extent": {"type": "through_all"},
        "thread": {"designation": "M10", "class": "6H"}}));
    add(&mut doc, &along("x", "F3", &ninety));
    assert_eq!(lines(&mut doc, "F2.b0", WALL), json!(["M10x1.5 - 6H THRU"]));
    assert_eq!(
        lines(&mut doc, "F2.b0", &copy(1)),
        json!(["M9x1.25 - 6H THRU"])
    );
    assert_eq!(
        lines(&mut doc, "F2.b0", &copy(2)),
        json!(["M8x1.25 - 6H THRU"])
    );
}

#[test]
fn a_stepped_parameters_copies_write_its_values() {
    let steps = json!({"param_steps": [{"parameter": "depth", "step": 2}]});
    let mut doc = holed(&json!({}));
    add(&mut doc, &along("x", "F3", &steps));
    assert_eq!(lines(&mut doc, "F2.b0", WALL), json!(["Ø6 ↧ 10"]));
    assert_eq!(lines(&mut doc, "F2.b0", &copy(1)), json!(["Ø6 ↧ 12"]));
    assert_eq!(lines(&mut doc, "F2.b0", &copy(2)), json!(["Ø6 ↧ 14"]));

    // With a Size per Step besides, the pattern cannot build the copy again
    // with its values: it scales the finished hole, its depth too.
    let mut doc = holed(&json!({}));
    let mut both = steps.clone();
    both["size_step"] = json!(90);
    add(&mut doc, &along("x", "F3", &both));
    assert_built(built(&doc, &[(4, "inst1")]), None, 1.0, 0.9);
    assert_eq!(lines(&mut doc, "F2.b0", &copy(1)), json!(["Ø5.4 ↧ 9"]));
}

#[test]
fn copies_scaled_whole_write_their_scaled_depths() {
    // `scale` not about where the hole meets its face moves the finished
    // hole, scaled: here about a point, since the mock kernel's hole tool
    // has no bounds and so no centre of mass, the `scale`'s own.
    let mut doc = holed(&json!({}));
    let mut scaled = along("x", "F3", &json!({"quantity": 2}));
    scaled["scale"] = json!(0.5);
    scaled["scale_center"] = json!({"type": "origin"});
    add(&mut doc, &scaled);
    assert_eq!(lines(&mut doc, "F2.b0", &copy(1)), json!(["Ø3 ↧ 5"]));

    // A pattern of the body, about its centre of mass: the hole with it.
    let mut doc = holed(&json!({}));
    doc.kernel().measures.set(true);
    let mut bodies = along(
        "x",
        "F3",
        &json!({"quantity": 2, "distance": 100, "size_step": 50}),
    );
    bodies["objects"] = json!({"type": "bodies", "bodies": ["F2.b0"]});
    add(&mut doc, &bodies);
    assert_eq!(lines(&mut doc, "F4.b0", &copy(1)), json!(["Ø3 ↧ 5"]));
}

#[test]
fn copies_of_copies_have_both_patterns_sizes() {
    // Steps add up, the outer pattern's and the inner one's.
    let mut doc = holed(&json!({}));
    let steps = |by: i32| json!({"param_steps": [{"parameter": "depth", "step": by}]});
    add(&mut doc, &along("x", "F3", &steps(2)));
    let mut outer = along("y", "F4", &steps(3));
    outer["direction1"]["quantity"] = json!(2);
    add(&mut doc, &outer);
    assert_built(built(&doc, &[(4, "inst2")]), Some(14.0), 1.0, 1.0);
    assert_built(built(&doc, &[(5, "inst1")]), Some(13.0), 1.0, 1.0);
    let both = [(5, "inst1"), (4, "inst2")];
    assert_built(built(&doc, &both), Some(17.0), 1.0, 1.0);

    // Sizes multiply; a mirror of a scaled copy scales the finished hole.
    let mut doc = holed(&json!({}));
    let ninety = json!({"size_step": 90});
    add(&mut doc, &along("x", "F3", &ninety));
    let mut outer = along("y", "F4", &ninety);
    outer["direction1"]["quantity"] = json!(2);
    add(&mut doc, &outer);
    assert_built(built(&doc, &both), None, 0.9_f64.powi(3), 1.0);
    add(
        &mut doc,
        &json!({"type": "mirror", "objects": {"type": "features", "features": ["F4"]},
                "plane": {"type": "fixed", "origin": [30, 0, 0], "normal": [1, 0, 0]}}),
    );
    assert_built(built(&doc, &[(6, "inst1"), (4, "inst1")]), None, 1.0, 0.9);
    // Of the hole itself, its own sizes.
    assert_built(built(&doc, &[(6, "inst1")]), None, 1.0, 1.0);
}

#[test]
fn copies_of_the_holes_size_write_what_the_hole_writes() {
    for extra in [json!({}), json!({"size_step": 100})] {
        let mut doc = holed(&json!({"kind": {"type": "counterbore", "diameter": 11, "depth": 4}}));
        add(&mut doc, &along("x", "F3", &extra));
        let own = lines(&mut doc, "F2.b0", WALL);
        assert_eq!(own, json!(["Ø6 ↧ 10", "⌴ Ø11 ↧ 4"]));
        assert_eq!(lines(&mut doc, "F2.b0", &copy(2)), own);
    }
}

#[test]
fn a_copy_scaled_across_the_pattern_only_has_the_planes_factor() {
    // 64 % across: 6.4 mm, so M6 (the cube root of the element's
    // determinant would give 7.4 mm, M7).
    let mut doc = holed(&json!({"extent": {"type": "through_all"},
        "thread": {"designation": "M10", "class": "6H"}}));
    let mut across = along("x", "F3", &json!({"quantity": 2, "size_step": 64}));
    across["direction2"] = json!({"axis": "y", "quantity": 2, "distance": 10});
    across["size_step_mode"] = json!("in_plane");
    add(&mut doc, &across);
    assert_built(built(&doc, &[(4, "inst1")]), None, 0.64, 1.0);
    assert_eq!(
        lines(&mut doc, "F2.b0", &copy(1)),
        json!(["M6x1 - 6H THRU"])
    );
    let threads = query(&doc, &json!({"query": "threads", "cosmetic": true}));
    let listed = threads
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["face"] == copy(1))
        .unwrap_or_else(|| panic!("no thread on the copy: {threads}"));
    assert_eq!(listed["designation"], "M6x1", "{listed}");
}
