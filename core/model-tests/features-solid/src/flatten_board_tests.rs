// SPDX-License-Identifier: MIT
//! Flatten Board in documents with the mock kernel:
//!
//! - a board nothing changed since its bends comes back as it was before
//!   the first of them, without a comparison: one bend, several, moved
//!   since, and a copy on its own, also in a copy of the design;
//! - one that was changed is compared with the bent one, and only where it
//!   was changed;
//! - the refusals: a board that is not bent or flat already, one changed as
//!   a whole, the other half of a split, wood joined across a bend;
//! - what later features see: Kerf Cuts measures the flat board, Bend
//!   Board asks to bend it again first;
//! - `switch_board`, which adds the switch or takes the last one back, and
//!   the `board_states` query.
//!
//! The geometry is checked with OCCT in `cli.flatten_board`
//! (`tools/cli/tests/flatten_board.json`). The way back, Bend Again, is in
//! `bend_again_tests`, which uses the boards made here.

use serde_json::{Value, json};

use mitcad_model::features::board_state::BoardShape;
use mitcad_model::features::{FeatureDef, SketchPlane, ValueInput};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{BoundingBox, Curve3};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, EdgeName, FaceName, FeatureStatus, ModelError, Switched};
use mitcad_model_api::DocumentApi;
use mitcad_model_cam::prelude::CamCommands;
use mitcad_model_commands::prelude::*;

pub(crate) fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

/// Adds a feature that must succeed.
pub(crate) fn add_ok(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    let uid = add(doc, value);
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    uid
}

pub(crate) fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match doc.status(uid).cloned().expect("recomputed") {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

/// How often the mock kernel was asked for any boolean or union.
pub(crate) fn booleans(doc: &Document<MockKernel>) -> usize {
    let calls = doc.kernel().calls.borrow();
    ["cut", "intersect", "join", "unite"]
        .iter()
        .filter_map(|op| calls.get(op))
        .sum()
}

pub(crate) fn shape(doc: &Document<MockKernel>, body: &str) -> MockShape {
    let uid: BodyUid = body.parse().unwrap();
    doc.body_shape(uid).expect("the body").clone()
}

/// A board 1000 x 100 x 20 (Box1, F1.b0): its top F1:top (z = 20) is cut,
/// its end F1:side3 (x = 0) is From.
pub(crate) fn board() -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    add_board(&mut doc);
    doc
}

/// A kernel that knows the box of [`board`]: its faces and edges, and the
/// outline of its top.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.split_keys.set(true);
    let corners = [
        [0.0, 0.0, 20.0],
        [1000.0, 0.0, 20.0],
        [1000.0, 100.0, 20.0],
        [0.0, 100.0, 20.0],
    ];
    *kernel.curves.borrow_mut() = (0..4)
        .map(|i| Curve3::Line {
            start: corners[i],
            end: corners[(i + 1) % 4],
        })
        .collect();
    kernel
}

/// The box of [`board`], in the active component of an empty document.
fn add_board(doc: &mut Document<MockKernel>) {
    add_ok(
        doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
               "length": 1000, "width": 100, "height": 20, "operation": "new_body"}),
    );
}

/// Kerfs from `distance` along the board, turning it by `angle` degrees.
pub(crate) fn kerf_cuts(distance: u32, angle: u32) -> Value {
    json!({"type": "kerf_cuts", "body": "F1.b0", "face": "F1:top", "from_face": "F1:side3",
           "distance": distance, "radius": 300, "angle": format!("{angle} deg"),
           "kerf_width": 2, "min_thickness": 3})
}

pub(crate) fn bend_board(kerf_cuts: FeatureUid) -> Value {
    json!({"type": "bend_board", "bends": [{"kerf_cuts": kerf_cuts, "amount": 100}]})
}

pub(crate) fn flatten_board(body: &str) -> Value {
    json!({"type": "flatten_board", "body": body})
}

/// The board with BendBoard1's 90° bend, and its shape before it.
pub(crate) fn bent() -> (Document<MockKernel>, FeatureUid, MockShape) {
    let mut doc = board();
    let kerfs = add_ok(&mut doc, kerf_cuts(100, 90));
    let flat = shape(&doc, "F1.b0");
    let bend = add_ok(&mut doc, bend_board(kerfs));
    (doc, bend, flat)
}

/// A block cut out of the board or joined to it.
pub(crate) fn block(operation: &str) -> Value {
    json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [10, 10],
           "length": 20, "width": 20, "height": 20, "operation": operation,
           "participants": ["F1.b0"]})
}

pub(crate) fn translate(body: &str, x: u32, copy: bool) -> Value {
    json!({"type": "move", "bodies": [body], "copy": copy,
           "transform": {"type": "translate_xyz", "x": x, "y": 0, "z": 0}})
}

pub(crate) fn scale(factor: u32) -> Value {
    json!({"type": "scale", "bodies": ["F1.b0"], "point": {"type": "origin"},
           "scale": {"type": "uniform", "factor": factor}})
}

pub(crate) fn mirror(combine: bool) -> Value {
    json!({"type": "mirror", "objects": {"type": "bodies", "bodies": ["F1.b0"]},
           "plane": {"type": "origin", "plane": "yz"}, "combine": combine})
}

#[test]
fn the_definition_round_trips() {
    let text = r#"{"type":"flatten_board","body":"F1.b0"}"#;
    let parsed: FeatureDef<ValueInput> = serde_json::from_str(text).unwrap();
    assert_eq!(serde_json::to_string(&parsed).unwrap(), text);
    assert!(FeatureDef::TYPE_NAMES.contains(&"flatten_board"));
    let mut slots = 0;
    parsed
        .map_params(&mut |_, _| {
            slots += 1;
            Ok::<_, ()>(())
        })
        .unwrap();
    assert_eq!(slots, 0);
    let unknown = r#"{"type":"flatten_board","body":"F1.b0","amount":1}"#;
    let error = serde_json::from_str::<FeatureDef<ValueInput>>(unknown).unwrap_err();
    assert!(error.to_string().contains("unknown field"), "{error}");
}

#[test]
fn flattens_to_the_board_before_the_bend() {
    let (mut doc, bend, flat) = bent();
    let was_bent = shape(&doc, "F1.b0");
    let before = booleans(&doc);
    let uid = add_ok(&mut doc, flatten_board("F1.b0"));
    assert_eq!(doc.feature(uid).unwrap().name, "FlattenBoard1");
    assert_eq!(booleans(&doc), before);
    assert_eq!(shape(&doc, "F1.b0"), flat);
    // The pair stays with the result, for a later switch back.
    let pairs = doc.bend_board_pairs(uid);
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].bend_board, bend);
    assert_eq!(pairs[0].flat, flat);
    assert_eq!(pairs[0].bent, was_bent);
}

#[test]
fn flattens_where_the_board_was_moved_to() {
    let (mut doc, _, flat) = bent();
    add_ok(&mut doc, translate("F1.b0", 40, false));
    add_ok(&mut doc, translate("F1.b0", 5, false));
    let before = booleans(&doc);
    add_ok(&mut doc, flatten_board("F1.b0"));
    assert_eq!(booleans(&doc), before);
    let history = shape(&doc, "F1.b0").history;
    assert_eq!(history, format!("moved({},45,0,0)", flat.history));
}

#[test]
fn compares_only_when_the_board_changed() {
    let (mut doc, _, flat) = bent();
    let hole = add_ok(&mut doc, block("cut"));
    let changed = shape(&doc, "F1.b0");
    // The mock's cut always leaves something; told to leave nothing, the
    // board and the bent one are the same wood.
    doc.kernel().split.set(Some(0));
    let cuts = || doc.kernel().calls.borrow()["cut"];
    let before = cuts();
    let uid = doc
        .add_feature(&def(flatten_board("F1.b0")), None)
        .unwrap()
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    // Each less the other.
    assert_eq!(doc.kernel().calls.borrow()["cut"], before + 2);
    assert_eq!(shape(&doc, "F1.b0"), flat);
    // What is kept as the bent board is the board as it was flattened.
    assert_eq!(doc.bend_board_pairs(uid)[0].bent, changed);
    // Without the cut there is nothing to compare.
    let before = doc.kernel().calls.borrow()["cut"];
    doc.set_suppressed(hole, true).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(doc.kernel().calls.borrow()["cut"], before);
}

#[test]
fn flattens_every_bend_of_a_chain() {
    let mut doc = board();
    let kerfs = [kerf_cuts(100, 90), kerf_cuts(700, 30)].map(|def| add_ok(&mut doc, def));
    let flat = shape(&doc, "F1.b0");
    let bends = kerfs.map(|uid| add_ok(&mut doc, bend_board(uid)));
    let before = booleans(&doc);
    let uid = add_ok(&mut doc, flatten_board("F1.b0"));
    assert_eq!(booleans(&doc), before);
    assert_eq!(shape(&doc, "F1.b0"), flat);
    let pairs = doc.bend_board_pairs(uid);
    assert_eq!([pairs[0].bend_board, pairs[1].bend_board], bends);
    assert_eq!(pairs[0].flat, flat);
    assert_eq!(pairs[1].flat, pairs[0].bent);
    // Only the bends in effect: without the second one, the first's.
    doc.set_suppressed(bends[1], true).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(shape(&doc, "F1.b0"), flat);
    assert_eq!(doc.bend_board_pairs(uid).len(), 1);
}

#[test]
fn refuses_a_board_that_is_not_bent() {
    let mut doc = board();
    add_ok(&mut doc, kerf_cuts(100, 90));
    let uid = add(&mut doc, flatten_board("F1.b0"));
    assert_eq!(error(&doc, uid), "Body1 is not bent by a Bend Board");
}

#[test]
fn refuses_a_board_that_is_flat_already() {
    let (mut doc, ..) = bent();
    add_ok(&mut doc, flatten_board("F1.b0"));
    let uid = add(&mut doc, flatten_board("F1.b0"));
    assert_eq!(error(&doc, uid), "Body1 is already flat");
}

#[test]
fn refuses_a_board_changed_as_a_whole() {
    let gone = "Body1 is no longer the board BendBoard1 bent";
    let (mut doc, _, flat) = bent();
    let scaled = add_ok(&mut doc, scale(2));
    let uid = add(&mut doc, flatten_board("F1.b0"));
    assert_eq!(error(&doc, uid), gone);
    // By a factor of 1 it is the same board.
    doc.edit_feature(scaled, &def(scale(1))).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(
        shape(&doc, "F1.b0").history,
        format!("moved({},0,0,0)", flat.history)
    );

    // Joined to its mirror image.
    let (mut doc, ..) = bent();
    add_ok(&mut doc, mirror(true));
    let uid = add(&mut doc, flatten_board("F1.b0"));
    assert_eq!(error(&doc, uid), gone);

    // Between two bends: the second one's pair is no help.
    let mut doc = board();
    let kerfs = [kerf_cuts(100, 90), kerf_cuts(700, 30)].map(|def| add_ok(&mut doc, def));
    add_ok(&mut doc, bend_board(kerfs[0]));
    add_ok(&mut doc, scale(2));
    add_ok(&mut doc, bend_board(kerfs[1]));
    let uid = add(&mut doc, flatten_board("F1.b0"));
    assert_eq!(error(&doc, uid), gone);
}

#[test]
fn refuses_a_mirrored_copy() {
    let (mut doc, ..) = bent();
    let image = add_ok(&mut doc, mirror(false));
    let uid = add(&mut doc, flatten_board(&format!("{image}.b0")));
    assert_eq!(
        error(&doc, uid),
        "Body2 is no longer the board BendBoard1 bent"
    );
}

#[test]
fn flattens_one_half_of_a_split_board() {
    let (mut doc, _, flat) = bent();
    let split = add_ok(
        &mut doc,
        json!({"type": "split_body", "bodies": ["F1.b0"], "tool": "xz", "offset": 50}),
    );
    // The other half, and a copy of it.
    let half = format!("{split}.b0");
    let refused = |body: &str| {
        format!(
            "{body} was split off a bent board and cannot be switched: copy the board with \
                 Move/Copy and cut each copy instead"
        )
    };
    let uid = add(&mut doc, flatten_board(&half));
    assert_eq!(error(&doc, uid), refused("Body2"));
    let copy = add_ok(&mut doc, translate(&half, 5, true));
    let uid = add(&mut doc, flatten_board(&format!("{copy}.b0")));
    assert_eq!(error(&doc, uid), refused("Body3"));
    // The half that is still the board.
    doc.kernel().split.set(Some(0));
    add_ok(&mut doc, flatten_board("F1.b0"));
    assert_eq!(shape(&doc, "F1.b0"), flat);

    // Split while it was flat, it is a board of its own.
    let (mut doc, ..) = bent();
    add_ok(&mut doc, flatten_board("F1.b0"));
    let split = add_ok(
        &mut doc,
        json!({"type": "split_body", "bodies": ["F1.b0"], "tool": "xz", "offset": 50}),
    );
    let uid = add(&mut doc, flatten_board(&format!("{split}.b0")));
    assert_eq!(error(&doc, uid), "Body2 is not bent by a Bend Board");
}

#[test]
fn fails_with_its_bend_board() {
    let (mut doc, bend, flat) = bent();
    let uid = add_ok(&mut doc, flatten_board("F1.b0"));
    doc.set_suppressed(bend, true).unwrap();
    assert_eq!(error(&doc, uid), "Body1 is not bent by a Bend Board");
    doc.set_suppressed(bend, false).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(shape(&doc, "F1.b0"), flat);
}

#[test]
fn a_moved_copy_flattens_on_its_own() {
    let (mut doc, _, flat) = bent();
    let was_bent = shape(&doc, "F1.b0");
    let copy = add_ok(&mut doc, translate("F1.b0", 40, true));
    let body = format!("{copy}.b0");
    add_ok(&mut doc, translate(&body, 5, false));
    let before = booleans(&doc);
    add_ok(&mut doc, flatten_board(&body));
    assert_eq!(booleans(&doc), before);
    let copied = shape(&doc, &body);
    assert_eq!(
        copied.history,
        format!("moved({},45,0,0,inst1)", flat.history)
    );
    assert!(!copied.faces.is_empty());
    for face in &copied.faces {
        let name = face.to_string();
        assert!(name.starts_with(&format!("{copy}:inst1(")), "{name}");
    }
    // The original is bent as it was, and flattens on its own.
    assert_eq!(shape(&doc, "F1.b0"), was_bent);
    add_ok(&mut doc, flatten_board("F1.b0"));
    assert_eq!(shape(&doc, "F1.b0"), flat);
}

#[test]
fn a_moved_copy_flattens_in_a_copied_design_too() {
    // A copy of a design takes the results of the design's features where
    // it can (mitcad#6081): the Box's and the copying Move's here. Its
    // Flatten Board is evaluated, and asks the Move it took how far the
    // copy of the board went.
    let (mut source, ..) = bent();
    let copy = add_ok(&mut source, translate("F1.b0", 40, true));
    let body = format!("{copy}.b0");
    add_ok(&mut source, flatten_board(&body));
    let flat = shape(&source, &body);

    let mut doc = Document::new(kernel());
    let (into, _) = doc
        .add_component(Some("Holder"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    let copied = doc
        .fill_component_copy(&source, into, Some("Shelf"))
        .unwrap();
    assert_eq!(copied.results.taken, 2, "{:?}", copied.results);
    // (The one component of an empty design: the same uids.)
    for feature in doc.features() {
        let status = doc.status(feature.uid);
        assert_eq!(status, Some(&FeatureStatus::Ok), "{}", feature.name);
    }
    assert_eq!(shape(&doc, &body).history, flat.history);
}

#[test]
fn refuses_wood_across_a_bend_by_the_names_of_both() {
    // The mock compares nothing: told apart by their boxes, every piece of
    // the board touches what was added.
    let (mut doc, ..) = bent();
    add_ok(&mut doc, block("join"));
    let uid = add(&mut doc, flatten_board("F1.b0"));
    assert_eq!(
        error(&doc, uid),
        "Box2 joins wood across the bend of KerfCuts1: join it to one side of the bend"
    );
}

#[test]
fn a_flattened_board_is_a_flat_one_to_later_features() {
    // Kerf Cuts measures it as it does one that was never bent. (On the
    // curled board the mock's bounds give no thickness.)
    let mut never_bent = board();
    add_ok(&mut never_bent, kerf_cuts(100, 90));
    let expected = add_ok(&mut never_bent, kerf_cuts(700, 30));
    let expected = never_bent.kerf_cuts_output(expected).unwrap();
    let (mut doc, ..) = bent();
    let on_the_bent = add(&mut doc, kerf_cuts(700, 30));
    assert!(matches!(
        doc.status(on_the_bent),
        Some(FeatureStatus::Failed(_))
    ));
    doc.set_suppressed(on_the_bent, true).unwrap();
    add_ok(&mut doc, flatten_board("F1.b0"));
    let uid = add_ok(&mut doc, kerf_cuts(700, 30));
    let output = doc.kerf_cuts_output(uid).unwrap();
    assert_eq!(output.thickness, expected.thickness);
    assert_eq!(output.board_length, 1000.0);
    assert_eq!(output.frame, expected.frame);
    // To be bent, the board must be bent again first.
    let uid = add(&mut doc, bend_board(uid));
    assert_eq!(
        error(&doc, uid),
        "Body1 is flattened by FlattenBoard1: bend it again first"
    );
}

fn switch(doc: &mut Document<MockKernel>, body: &str, to: BoardShape) -> Switched {
    switched(doc, body, to).unwrap()
}

/// As the `switch_board` command switches: a toolpath that reads the board
/// keeps its last switch.
fn switched(
    doc: &mut Document<MockKernel>,
    body: &str,
    to: BoardShape,
) -> Result<Switched, ModelError> {
    doc.switch_board(body.parse().unwrap(), to, |doc, body| {
        doc.cam_holds_version(body)
    })
}

/// Switches, expecting a feature to be added that succeeds.
fn switch_adding(doc: &mut Document<MockKernel>, body: &str, to: BoardShape) -> FeatureUid {
    match switch(doc, body, to) {
        Switched::Added(added) => {
            assert_eq!(doc.status(added.uid), Some(&FeatureStatus::Ok));
            added.uid
        }
        removed => panic!("expected a feature, got {removed:?}"),
    }
}

fn timeline(doc: &Document<MockKernel>) -> Vec<String> {
    doc.features().map(|f| f.name.clone()).collect()
}

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn board_states(doc: &Document<MockKernel>) -> Value {
    let query = json!({"query": "board_states"}).to_string();
    serde_json::from_str(&doc.query(&query).unwrap()).unwrap()
}

/// A sketch on a face of the board.
fn sketch_on_top(doc: &Document<MockKernel>) -> Value {
    // The mock gives a box's faces as planes only with its outlines.
    doc.kernel().box_face_outlines.set(true);
    json!({"type": "sketch",
           "plane": {"body": "F1.b0", "face": "F1:top"}})
}

#[test]
fn switches_there_and_back_leaving_nothing() {
    let (mut doc, _, flat) = bent();
    let was_bent = shape(&doc, "F1.b0");
    let before = timeline(&doc);
    let undo = doc.undo_label().map(str::to_owned);

    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    assert_eq!(doc.feature(flatten).unwrap().name, "FlattenBoard1");
    assert_eq!(doc.undo_label(), Some("Flatten Board"));
    assert_eq!(shape(&doc, "F1.b0"), flat);

    let back = switch(&mut doc, "F1.b0", BoardShape::Bent);
    assert_eq!(back, Switched::Removed(flatten));
    assert_eq!(doc.undo_label(), Some("Bend Again"));
    assert_eq!(timeline(&doc), before);
    assert_eq!(shape(&doc, "F1.b0"), was_bent);

    // One step each.
    doc.undo().unwrap();
    assert_eq!(shape(&doc, "F1.b0"), flat);
    doc.undo().unwrap();
    assert_eq!(timeline(&doc), before);
    assert_eq!(doc.undo_label().map(str::to_owned), undo);
}

#[test]
fn adds_bend_again_when_something_was_cut_flat() {
    let (mut doc, ..) = bent();
    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    add_ok(&mut doc, block("cut"));
    doc.kernel().split.set(Some(0));
    let again = switch_adding(&mut doc, "F1.b0", BoardShape::Bent);
    assert_eq!(doc.feature(again).unwrap().name, "BendAgain1");
    assert_eq!(doc.undo_label(), Some("Bend Again"));
    assert!(doc.feature(flatten).is_some());
    // With nothing done since, flat again is the Bend Again taken back: the
    // board is flat by its Flatten Board.
    let flat = switch(&mut doc, "F1.b0", BoardShape::Flat);
    assert_eq!(flat, Switched::Removed(again));
    assert_eq!(doc.undo_label(), Some("Flatten Board"));
    assert_eq!(
        board_states(&doc),
        json!([{"body": "F1.b0", "shape": "flat", "last_switch": flatten}])
    );
}

#[test]
fn keeps_a_switch_a_later_feature_uses() {
    // A sketch on the flat board's face.
    let (mut doc, ..) = bent();
    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    let sketch = sketch_on_top(&doc);
    add_ok(&mut doc, sketch);
    let again = switch_adding(&mut doc, "F1.b0", BoardShape::Bent);
    assert!(doc.feature(flatten).is_some());
    assert!(again != flatten);

    // Also one that is suppressed: it may come back.
    let (mut doc, ..) = bent();
    switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    let sketch = sketch_on_top(&doc);
    let sketch = add_ok(&mut doc, sketch);
    doc.set_suppressed(sketch, true).unwrap();
    switch_adding(&mut doc, "F1.b0", BoardShape::Bent);

    // And a suppressed cut of whatever it reaches, which names no body.
    let (mut doc, ..) = bent();
    switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    let mut cut = block("cut");
    cut.as_object_mut().unwrap().remove("participants");
    let cut = add_ok(&mut doc, cut);
    doc.set_suppressed(cut, true).unwrap();
    switch_adding(&mut doc, "F1.b0", BoardShape::Bent);

    // A suppressed mirror of a cut made before the switch: it names the
    // cut and not the board.
    let (mut doc, ..) = bent();
    let other = add_ok(
        &mut doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [-50, 500],
               "length": 100, "width": 100, "height": 20, "operation": "new_body"}),
    );
    let mut cut = block("cut");
    cut["corner"] = json!([-10, 510]);
    cut["participants"] = json!([format!("{other}.b0")]);
    let cut = add_ok(&mut doc, cut);
    switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    let mirrored = add_ok(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "features", "features": [cut]},
               "plane": {"type": "origin", "plane": "yz"}}),
    );
    doc.set_suppressed(mirrored, true).unwrap();
    switch_adding(&mut doc, "F1.b0", BoardShape::Bent);

    // A cut of whatever it reaches, which names no body and looked at the
    // board and missed it.
    let (mut doc, ..) = bent();
    switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    add_ok(
        &mut doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 600],
               "length": 100, "width": 100, "height": 20, "operation": "new_body"}),
    );
    doc.kernel().cuts_by_bounds.set(true);
    let mut cut = block("cut");
    cut.as_object_mut().unwrap().remove("participants");
    cut["corner"] = json!([10, 610]);
    let flat = shape(&doc, "F1.b0");
    add_ok(&mut doc, cut);
    assert_eq!(shape(&doc, "F1.b0"), flat);
    switch_adding(&mut doc, "F1.b0", BoardShape::Bent);

    // One that is not built, even of a new body elsewhere: what it does
    // when it is built is not known.
    let (mut doc, ..) = bent();
    switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    let other = add_ok(
        &mut doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 500],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}),
    );
    doc.set_suppressed(other, true).unwrap();
    switch_adding(&mut doc, "F1.b0", BoardShape::Bent);

    // A move of the board after the switch.
    let (mut doc, ..) = bent();
    switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    add_ok(&mut doc, translate("F1.b0", 40, false));
    switch_adding(&mut doc, "F1.b0", BoardShape::Bent);

    // A suppressed Bend Board, which names its Kerf Cuts and not the board.
    let mut doc = board();
    let kerfs = [kerf_cuts(100, 90), kerf_cuts(700, 30)].map(|def| add_ok(&mut doc, def));
    add_ok(&mut doc, bend_board(kerfs[0]));
    switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    add_ok(&mut doc, block("cut"));
    doc.kernel().split.set(Some(0));
    let again = switch_adding(&mut doc, "F1.b0", BoardShape::Bent);
    // (The mock's split leaves nothing while it is told so.)
    doc.kernel().split.set(None);
    let second = add_ok(&mut doc, bend_board(kerfs[1]));
    doc.set_suppressed(second, true).unwrap();
    switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    assert!(doc.feature(again).is_some());

    // A Bend Again behind the marker uses its Flatten Board.
    let (mut doc, ..) = bent();
    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    let marker = doc.marker();
    add_ok(&mut doc, bend_again_of("F1.b0", flatten));
    doc.set_marker(marker).unwrap();
    switch_adding(&mut doc, "F1.b0", BoardShape::Bent);
    assert!(doc.feature(flatten).is_some());
}

fn bend_again_of(body: &str, flatten: FeatureUid) -> Value {
    json!({"type": "bend_again", "body": body, "flatten": flatten})
}

#[test]
fn takes_a_switch_back_past_features_of_other_bodies() {
    let (mut doc, ..) = bent();
    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    add_ok(
        &mut doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 500],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}),
    );
    let back = switch(&mut doc, "F1.b0", BoardShape::Bent);
    assert_eq!(back, Switched::Removed(flatten));
}

/// A new body clear of the board: it has nothing to do with it.
fn elsewhere() -> Value {
    json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 500],
           "length": 10, "width": 10, "height": 10, "operation": "new_body"})
}

#[test]
fn keeps_a_switch_a_feature_behind_the_marker_uses() {
    // The flat board and `then` behind the marker, which is right after the
    // switch: the switch stays.
    let kept = |doc: &mut Document<MockKernel>, flatten, then: FeatureUid| {
        let end = doc.marker();
        assert_eq!(doc.status(then), Some(&FeatureStatus::RolledBack));
        let again = switch_adding(doc, "F1.b0", BoardShape::Bent);
        assert!(doc.feature(flatten).is_some());
        assert_eq!(doc.marker(), end + 1);
        // The next look likewise.
        switch_adding(doc, "F1.b0", BoardShape::Flat);
        assert!(doc.feature(again).is_some());
    };
    let flat = || {
        let (mut doc, ..) = bent();
        let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
        let marker = doc.marker();
        (doc, flatten, marker)
    };

    // A cut that names the board.
    let (mut doc, flatten, marker) = flat();
    let cut = add_ok(&mut doc, block("cut"));
    doc.set_marker(marker).unwrap();
    kept(&mut doc, flatten, cut);

    // It counts also when it was not built since the design was opened.
    let (mut doc, flatten, marker) = flat();
    let cut = add_ok(&mut doc, block("cut"));
    doc.set_marker(marker).unwrap();
    let mut doc = Document::from_json(&doc.to_json(), kernel()).unwrap();
    doc.recompute();
    kept(&mut doc, flatten, cut);

    // One that names no body: it cut the board when it was last built, or
    // only looked at it.
    for corner in [[10, 10], [0, 500]] {
        let (mut doc, flatten, marker) = flat();
        add_ok(&mut doc, elsewhere());
        doc.kernel().cuts_by_bounds.set(true);
        let mut cut = block("cut");
        cut.as_object_mut().unwrap().remove("participants");
        cut["corner"] = json!(corner);
        let cut = add_ok(&mut doc, cut);
        doc.set_marker(marker).unwrap();
        kept(&mut doc, flatten, cut);
    }
}

#[test]
fn takes_a_switch_back_before_features_of_other_bodies() {
    // Behind the marker a new body, and one that is suppressed: neither has
    // to do with the board.
    let (mut doc, ..) = bent();
    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    let marker = doc.marker();
    add_ok(&mut doc, elsewhere());
    let other = add_ok(&mut doc, elsewhere());
    doc.set_suppressed(other, true).unwrap();
    doc.set_marker(marker).unwrap();
    let back = switch(&mut doc, "F1.b0", BoardShape::Bent);
    assert_eq!(back, Switched::Removed(flatten));
}

/// Adds a setup that machines `body` with one Contour round its face `face`,
/// not computed yet.
fn contour(doc: &mut Document<MockKernel>, body: &str, face: &str) {
    // The mock is told the face's outline.
    let name: FaceName = face.parse().unwrap();
    let circle = Curve3::Conic {
        center: [500.0, 50.0, 20.0],
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: 40.0,
        minor: 40.0,
        start: 0.0,
        end: 2.0 * std::f64::consts::PI,
        closed: true,
    };
    doc.kernel().face_boundaries.borrow_mut().insert(
        face.to_owned(),
        vec![(EdgeName::new(name.clone(), name), circle)],
    );
    command(
        doc,
        json!([
            {"cmd": "cam_machine_put", "machine": {
                "id": "mill",
                "machine": {"name": "Mill", "controller": "linuxcnc",
                    "travel": {"min": [0, 0, -300], "max": [2000, 1000, 0]},
                    "spindle": {"min_rpm": 100, "max_rpm": 10000, "nose_diameter": 60,
                                "nose_length": 80},
                    "max_feed": 6000, "rapid_feed": 6000,
                    "tool_changer": {"kind": "controller"}},
                "tools": {"tools": [
                    {"number": 1, "name": "10 mm end mill", "shape": {"kind": "flat"},
                     "diameter": 10, "flute_length": 25, "length": 40,
                     "cutting": {"spindle_rpm": 8000, "feed": 1000, "plunge_feed": 300}}]}}},
            {"cmd": "cam_setup_add", "setup": {"machine": "mill", "bodies": [{"body": body}]}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "contour", "side": "outside"}, "tool": 1,
                "depths": {"bottom": -5},
                "inputs": [{"kind": "face", "body": body, "face": face}]}},
        ]),
    );
}

fn generate(doc: &mut Document<MockKernel>) {
    let made = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(toolpath(doc), "up_to_date", "{made}");
}

/// The state of [`contour`]'s operation.
fn toolpath(doc: &Document<MockKernel>) -> String {
    let query = json!({"query": "cam_operations", "setup": 1}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&query).unwrap()).unwrap();
    answer["operations"][0]["state"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn keeps_a_switch_while_a_toolpath_uses_its_shape() {
    let (mut doc, ..) = bent();
    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    contour(&mut doc, "F1.b0", "F1:top");
    generate(&mut doc);
    // Out of date, it holds the switch to the bent board no more, and is up
    // to date again without being computed.
    for _ in 0..2 {
        let again = switch_adding(&mut doc, "F1.b0", BoardShape::Bent);
        assert_eq!(toolpath(&doc), "out_of_date");
        let back = switch(&mut doc, "F1.b0", BoardShape::Flat);
        assert_eq!(back, Switched::Removed(again));
        assert_eq!(toolpath(&doc), "up_to_date");
    }
    assert_eq!(
        board_states(&doc),
        json!([{"body": "F1.b0", "shape": "flat", "last_switch": flatten}])
    );
}

#[test]
fn keeps_a_switch_back_while_a_toolpath_uses_the_bent_board() {
    // Bent by its Bend Board only: the switch to flat goes again.
    let (mut doc, ..) = bent();
    contour(&mut doc, "F1.b0", "F1:top");
    generate(&mut doc);
    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    assert_eq!(toolpath(&doc), "out_of_date");
    let back = switch(&mut doc, "F1.b0", BoardShape::Bent);
    assert_eq!(back, Switched::Removed(flatten));
    assert_eq!(toolpath(&doc), "up_to_date");

    // Bent by a Bend Again, which it holds.
    switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    let sketch = sketch_on_top(&doc);
    add_ok(&mut doc, sketch);
    let again = switch_adding(&mut doc, "F1.b0", BoardShape::Bent);
    generate(&mut doc);
    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    assert_ne!(flatten, again);
    assert_eq!(toolpath(&doc), "out_of_date");
    let back = switch(&mut doc, "F1.b0", BoardShape::Bent);
    assert_eq!(back, Switched::Removed(flatten));
    assert_eq!(toolpath(&doc), "up_to_date");
}

#[test]
fn takes_a_switch_back_past_a_toolpath_that_is_not_up_to_date() {
    let (mut doc, ..) = bent();
    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    contour(&mut doc, "F1.b0", "F1:top");
    assert_eq!(toolpath(&doc), "not_generated");
    let back = switch(&mut doc, "F1.b0", BoardShape::Bent);
    assert_eq!(back, Switched::Removed(flatten));

    // Computed, then its depth changed.
    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    generate(&mut doc);
    let id = doc.cam().setups[0].operations[0].id;
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id,
               "changes": {"depths": {"bottom": -6}}}),
    );
    assert_eq!(toolpath(&doc), "out_of_date");
    let back = switch(&mut doc, "F1.b0", BoardShape::Bent);
    assert_eq!(back, Switched::Removed(flatten));

    // Computed, then suppressed.
    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    generate(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"suppressed": true}}),
    );
    assert_eq!(toolpath(&doc), "suppressed");
    let back = switch(&mut doc, "F1.b0", BoardShape::Bent);
    assert_eq!(back, Switched::Removed(flatten));
}

#[test]
fn a_toolpath_on_another_body_holds_no_switch() {
    let (mut doc, ..) = bent();
    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    let other = add_ok(
        &mut doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 500],
               "length": 1000, "width": 100, "height": 20, "operation": "new_body"}),
    );
    contour(&mut doc, &format!("{other}.b0"), &format!("{other}:top"));
    generate(&mut doc);
    let back = switch(&mut doc, "F1.b0", BoardShape::Bent);
    assert_eq!(back, Switched::Removed(flatten));
    assert_eq!(toolpath(&doc), "up_to_date");

    // A setup that names no bodies has its stock round all of them, the
    // board too. Where another one is larger on every side the toolpath is
    // up to date for either shape, and the switches leave no trace.
    add_ok(
        &mut doc,
        json!({"type": "box", "plane": {"origin": [0, 0, -2000], "normal": [0, 0, 1]},
               "corner": [-2000, -2000], "length": 4000, "width": 4000, "height": 4000,
               "operation": "new_body"}),
    );
    switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"bodies": []}}),
    );
    generate(&mut doc);
    let before = timeline(&doc).len();
    for _ in 0..2 {
        switch(&mut doc, "F1.b0", BoardShape::Bent);
        assert_eq!(toolpath(&doc), "up_to_date");
        assert_eq!(timeline(&doc).len(), before - 1);
        switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
        assert_eq!(toolpath(&doc), "up_to_date");
    }
}

#[test]
fn switches_a_copy_without_touching_the_original() {
    let (mut doc, ..) = bent();
    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    let copy = add_ok(&mut doc, translate("F1.b0", 40, true));
    let body = format!("{copy}.b0");
    let again = switch_adding(&mut doc, &body, BoardShape::Bent);
    assert!(doc.feature(flatten).is_some());
    assert_eq!(
        board_states(&doc),
        json!([
            {"body": "F1.b0", "shape": "flat", "last_switch": flatten},
            {"body": body, "shape": "bent", "last_switch": again},
        ])
    );
}

#[test]
fn switches_in_the_boards_own_component() {
    let (mut doc, ..) = bent();
    let (other, _) = doc
        .create_component(Some("Other"), Transform::IDENTITY, true)
        .unwrap();
    assert!(other != ComponentUid::ROOT);
    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    assert_eq!(doc.feature(flatten).unwrap().component, ComponentUid::ROOT);
}

/// The bent board in a component of its own that is placed twice, the
/// root component active and the board flat: the document, the component,
/// its first occurrence and the Flatten Board.
fn flat_board_placed_twice() -> (
    Document<MockKernel>,
    ComponentUid,
    OccurrenceUid,
    FeatureUid,
) {
    let mut doc = Document::new(kernel());
    let (component, occurrence) = doc
        .create_component(Some("Board"), Transform::IDENTITY, true)
        .unwrap();
    add_board(&mut doc);
    let kerfs = add_ok(&mut doc, kerf_cuts(100, 90));
    add_ok(&mut doc, bend_board(kerfs));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.copy_occurrence(occurrence, Some(Transform::translation([0.0, 500.0, 0.0])))
        .unwrap();
    let flatten = switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    (doc, component, occurrence, flatten)
}

/// A cut from the root component through a square sketched there.
fn root_cut(doc: &mut Document<MockKernel>, targets: Value) -> Value {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [2.0, 2.0], &num(4.0), &num(4.0))
        .unwrap()
        .region;
    json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
           "extent": {"type": "distance", "distance": 60}, "operation": "cut",
           "cut_scope": {"context": {"component": "C0", "occurrence": ""}, "targets": targets}})
}

#[test]
fn keeps_a_switch_an_assembly_cut_uses() {
    // A cut that machines one of the board's two occurrences only.
    let (mut doc, component, occurrence, flatten) = flat_board_placed_twice();
    let included = json!([{"component": component, "occurrence": occurrence}]);
    let cut = root_cut(&mut doc, json!({"type": "explicit", "included": included}));
    let cut = add_ok(&mut doc, cut);
    let machined = doc
        .machined_occurrences()
        .at(&[occurrence])
        .expect("machined");
    assert_eq!(machined.cuts, vec![cut]);
    switch_adding(&mut doc, "F1.b0", BoardShape::Bent);
    assert!(doc.feature(flatten).is_some());

    // An automatic one that cuts a body of the root: it looked at the
    // board, which another switch would give another shape.
    let (mut doc, _, _, flatten) = flat_board_placed_twice();
    add_ok(
        &mut doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}),
    );
    let cut = root_cut(&mut doc, json!({"type": "automatic"}));
    add_ok(&mut doc, cut);
    switch_adding(&mut doc, "F1.b0", BoardShape::Bent);
    assert!(doc.feature(flatten).is_some());
}

#[test]
fn keeps_a_switch_another_component_reads() {
    // A box around the board's component, from the root: it names an
    // occurrence, no body.
    let (mut doc, _, occurrence, flatten) = flat_board_placed_twice();
    add_ok(
        &mut doc,
        json!({"type": "envelope", "occurrence": occurrence, "shape": "box"}),
    );
    switch_adding(&mut doc, "F1.b0", BoardShape::Bent);
    assert!(doc.feature(flatten).is_some());
}

#[test]
fn refuses_a_switch_to_the_shape_it_has() {
    let refused = |doc: &mut Document<MockKernel>, body: &str, to| {
        let before = timeline(doc);
        let error = switched(doc, body, to).unwrap_err();
        assert_eq!(timeline(doc), before);
        error.to_string()
    };
    let (mut doc, ..) = bent();
    assert_eq!(
        refused(&mut doc, "F1.b0", BoardShape::Bent),
        "Body1 is already bent"
    );
    switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    assert_eq!(
        refused(&mut doc, "F1.b0", BoardShape::Flat),
        "Body1 is already flat"
    );
    assert_eq!(
        refused(&mut doc, "F9.b0", BoardShape::Flat),
        "body F9.b0 does not exist"
    );
    let mut doc = board();
    add_ok(&mut doc, kerf_cuts(100, 90));
    for to in [BoardShape::Flat, BoardShape::Bent] {
        assert_eq!(
            refused(&mut doc, "F1.b0", to),
            "Body1 is not bent by a Bend Board"
        );
    }
    // The other half of a split.
    let (mut doc, ..) = bent();
    let split = add_ok(
        &mut doc,
        json!({"type": "split_body", "bodies": ["F1.b0"], "tool": "xz", "offset": 50}),
    );
    assert_eq!(
        refused(&mut doc, &format!("{split}.b0"), BoardShape::Flat),
        "Body2 was split off a bent board and cannot be switched: copy the board with \
         Move/Copy and cut each copy instead"
    );
}

#[test]
fn lists_only_bent_boards() {
    let mut doc = board();
    let kerfs = add_ok(&mut doc, kerf_cuts(100, 90));
    assert_eq!(board_states(&doc), json!([]));
    let bend = add_ok(&mut doc, bend_board(kerfs));
    add_ok(
        &mut doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 500],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}),
    );
    assert_eq!(
        board_states(&doc),
        json!([{"body": "F1.b0", "shape": "bent", "last_switch": null}])
    );
    let states = doc.board_states();
    assert_eq!(states.len(), 1);
    assert_eq!(states[0].shape, BoardShape::Bent);
    // At the marker: before its Bend Board it was never bent.
    doc.set_marker(2).unwrap();
    assert_eq!(board_states(&doc), json!([]));
    doc.set_marker(3).unwrap();
    doc.set_suppressed(bend, true).unwrap();
    assert_eq!(board_states(&doc), json!([]));
}

#[test]
fn the_command_answers_what_it_did() {
    let (mut doc, ..) = bent();
    let answer = command(
        &mut doc,
        json!({"cmd": "switch_board", "body": "F1.b0", "to": "flat"}),
    );
    let added = answer["added"].clone();
    assert_eq!(answer["status"], "ok", "{answer}");
    assert!(added.is_string(), "{answer}");
    assert!(answer.get("warnings").is_none(), "{answer}");
    let answer = command(
        &mut doc,
        json!({"cmd": "switch_board", "body": "F1.b0", "to": "bent"}),
    );
    assert_eq!(answer["removed"], added, "{answer}");
    assert!(answer.get("added").is_none(), "{answer}");
    let wrong = json!({"cmd": "switch_board", "body": "F1.b0", "to": "round"});
    assert!(doc.command(&wrong.to_string()).is_err());
}

/// Everything a refused command leaves as it was.
fn untouched(doc: &Document<MockKernel>) -> impl PartialEq + std::fmt::Debug + use<> {
    (
        timeline(doc),
        doc.marker(),
        doc.revision(),
        doc.is_modified(),
        doc.undo_label().map(str::to_owned),
        doc.redo_label().map(str::to_owned),
        shape(doc, "F1.b0"),
    )
}

/// Switches, expecting the refusal of the feature it would have added:
/// nothing is left of it, also not of the steps taken back before.
fn switch_refused(doc: &mut Document<MockKernel>, to: BoardShape) -> String {
    doc.add_parameter("spare", 1.0, "mm").unwrap();
    doc.undo().unwrap();
    doc.mark_saved();
    assert!(doc.redo_label().is_some());
    let before = untouched(doc);
    let error = switched(doc, "F1.b0", to).unwrap_err();
    assert_eq!(untouched(doc), before);
    doc.redo().unwrap();
    error.to_string()
}

#[test]
fn a_switch_with_warnings_is_added() {
    // A cut splits the bent board in two; edited, the board is another
    // piece of it than before, which the Flatten Board warns of.
    let (mut doc, ..) = bent();
    let piece = |x0: f64, x1: f64| BoundingBox {
        min: [x0, 0.0, 0.0],
        max: [x1, 100.0, 20.0],
    };
    doc.kernel().measures.set(true);
    *doc.kernel().piece_boxes.borrow_mut() = Some(vec![piece(0.0, 990.0), piece(995.0, 1000.0)]);
    let cut = add_ok(&mut doc, block("cut"));
    *doc.kernel().piece_boxes.borrow_mut() = Some(vec![
        piece(0.0, 400.0),
        piece(405.0, 420.0),
        piece(425.0, 440.0),
    ]);
    let mut taller = block("cut");
    taller["height"] = json!(21);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": cut, "def": taller}),
    );
    // (Told to leave nothing of a cut, the mock finds no wood in the board
    // that the bent one has not, nor the other way round.)
    doc.kernel().measures.set(false);
    *doc.kernel().piece_boxes.borrow_mut() = None;
    doc.kernel().split.set(Some(0));

    let answer = command(
        &mut doc,
        json!({"cmd": "switch_board", "body": "F1.b0", "to": "flat"}),
    );
    assert_eq!(answer["status"], "ok", "{answer}");
    let warnings = answer["warnings"].to_string();
    assert!(warnings.contains("is now another piece"), "{answer}");
    let added = answer["added"].as_str().unwrap().parse().unwrap();
    assert!(doc.feature(added).is_some());
}

#[test]
fn a_switch_that_would_fail_adds_nothing() {
    let across = "Box2 joins wood across the bend of KerfCuts1: join it to one side of the bend";
    let (mut doc, ..) = bent();
    add_ok(&mut doc, block("join"));
    assert_eq!(switch_refused(&mut doc, BoardShape::Flat), across);

    let (mut doc, ..) = bent();
    switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    add_ok(&mut doc, block("join"));
    assert_eq!(switch_refused(&mut doc, BoardShape::Bent), across);

    // The command answers with the feature's words.
    let wrong = json!({"cmd": "switch_board", "body": "F1.b0", "to": "bent"});
    let before = untouched(&doc);
    let refusal = doc.command(&wrong.to_string()).unwrap_err();
    assert_eq!(refusal.to_string(), across);
    assert_eq!(untouched(&doc), before);

    // `add_feature` keeps the feature that fails.
    let (mut doc, ..) = bent();
    add_ok(&mut doc, block("join"));
    let uid = add(&mut doc, flatten_board("F1.b0"));
    assert_eq!(error(&doc, uid), across);
}

#[test]
fn a_switch_is_not_refused_for_another_features_failure() {
    let (mut doc, ..) = bent();
    let failed = add(&mut doc, kerf_cuts(700, 30));
    assert!(matches!(doc.status(failed), Some(FeatureStatus::Failed(_))));
    switch_adding(&mut doc, "F1.b0", BoardShape::Flat);

    // Nor when a later one, behind the marker, fails once it is rolled
    // forward to again.
    let (mut doc, ..) = bent();
    let marker = doc.marker();
    let sketch = sketch_on_top(&doc);
    let later = add_ok(&mut doc, sketch);
    doc.set_marker(marker).unwrap();
    switch_adding(&mut doc, "F1.b0", BoardShape::Flat);
    assert!(doc.feature(later).is_some());
}
