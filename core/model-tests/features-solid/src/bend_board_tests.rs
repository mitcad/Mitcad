// SPDX-License-Identifier: MIT
//! Bend Board in documents with the mock kernel:
//!
//! - the board bent around the kerfs of an earlier Kerf Cuts under its id
//!   (split, moved, united, also at Amount 0), slanted kerfs bent at their
//!   positions, the fill under each kerf, a second Bend Board on the board
//!   the first one bent, and which piece of a split is which segment;
//! - the refusals: picks that are no Kerf Cuts, one bent twice (also by a
//!   Bend Board added before the other in the timeline), two boards,
//!   kerfs in one place, two legs of an earlier bend, an Amount out of
//!   range, kerfs that are not where they were cut, a board picked again
//!   after its Kerf Cuts, and one the kerfs no longer divide;
//! - a board moved between its Kerf Cuts and its Bend Board, flat or bent;
//! - a Kerf Cuts that is suppressed, fails or is edited;
//! - the `bend_board` query and the panel's preview.
//!
//! The geometry is checked with OCCT in `cli.bend_board`
//! (`tools/cli/tests/bend_board.json`).

use serde_json::{Value, json};

use mitcad_model::features::bend_board::pairs::BoardPair;
use mitcad_model::features::{FeatureDef, ValueInput};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::{BoundingBox, Curve3, Plane};
use mitcad_model::test_support::def;
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::{Document, FeatureStatus, ModelError};
use mitcad_model_commands::prelude::*;

fn add(doc: &mut Document<MockKernel>, value: Value) -> Result<FeatureUid, ModelError> {
    doc.add_feature(&def(value), None).map(|added| added.uid)
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

/// How often the mock kernel was asked for `op`.
fn calls(doc: &Document<MockKernel>, op: &str) -> usize {
    doc.kernel().calls.borrow().get(op).copied().unwrap_or(0)
}

fn line(start: [f64; 3], end: [f64; 3]) -> Curve3 {
    Curve3::Line { start, end }
}

/// The top face's outline from x = `from` to x = `to`, 100 across, at
/// z = 20.
fn outline(from: f64, to: f64) -> Vec<Curve3> {
    vec![
        line([from, 0.0, 20.0], [to, 0.0, 20.0]),
        line([to, 0.0, 20.0], [to, 100.0, 20.0]),
        line([to, 100.0, 20.0], [from, 100.0, 20.0]),
        line([from, 100.0, 20.0], [from, 0.0, 20.0]),
    ]
}

/// A board 1000 x 100 x 20 (Box1, F1.b0): its top F1:top (z = 20) is cut,
/// its end F1:side3 (x = 0) is From.
fn board() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    // The fill finds the face a split left by the splitting face's name.
    doc.kernel().split_keys.set(true);
    *doc.kernel().curves.borrow_mut() = outline(0.0, 1000.0);
    add(
        &mut doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
               "length": 1000, "width": 100, "height": 20, "operation": "new_body"}),
    )
    .unwrap();
    doc
}

/// blocklayer's example: 300 outside, 90°, a 2 mm kerf, 3 mm of wood left,
/// its spacing (Glue Gap, empty), from 100 along the board; `more` fields
/// replace these.
fn kerf_cuts(more: Value) -> Value {
    let mut def = json!({"type": "kerf_cuts", "body": "F1.b0", "face": "F1:top",
                         "from_face": "F1:side3", "distance": 100, "radius": 300,
                         "angle": "90 deg", "kerf_width": 2, "min_thickness": 3,
                         "kerfs_close": "glue_gap"});
    for (key, value) in more.as_object().unwrap() {
        if value.is_null() {
            def.as_object_mut().unwrap().remove(key);
        } else {
            def[key] = value.clone();
        }
    }
    def
}

/// A Bend Board of the Kerf Cuts `uid` by `amount`.
fn bend_board(uid: FeatureUid, amount: Value) -> Value {
    json!({"type": "bend_board", "bends": [{"kerf_cuts": uid, "amount": amount}]})
}

/// The voids of the kerfs of `kerf_cuts` (blocklayer's 2 wide and 17 deep
/// into the top, square), moved `shift` along x: the mock cuts nothing out
/// of its boxes, so `points_inside` is told where the kerfs are.
fn hollow_kerfs(doc: &Document<MockKernel>, kerf_cuts: FeatureUid, shift: f64) {
    let centers = doc
        .kerf_cuts_output(kerf_cuts)
        .unwrap()
        .layout
        .centers
        .clone();
    doc.kernel()
        .hollows
        .borrow_mut()
        .extend(centers.iter().map(|c| BoundingBox {
            min: [c + shift - 1.0, -1.0, 3.0],
            max: [c + shift + 1.0, 101.0, 21.0],
        }));
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6)
}

fn parse(json: &str) -> FeatureDef<ValueInput> {
    serde_json::from_str(json).unwrap()
}

#[test]
fn the_definition_round_trips_with_its_slots() {
    let short = r#"{"type":"bend_board","bends":[{"kerf_cuts":"F2","amount":50.0}]}"#;
    assert_eq!(serde_json::to_string(&parse(short)).unwrap(), short);
    let full = r#"{"type":"bend_board","bends":[{"kerf_cuts":"F2","amount":50.0},{"kerf_cuts":"F3","amount":100.0}],"fixed":"other_end"}"#;
    let def = parse(full);
    assert_eq!(serde_json::to_string(&def).unwrap(), full);
    let mut slots = Vec::new();
    def.map_params(&mut |slot, _| {
        slots.push(slot.to_owned());
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(slots, ["bends.0.amount", "bends.1.amount"]);
    for unknown in [
        r#"{"type":"bend_board","bends":[{"kerf_cuts":"F2","amount":50,"angle":1}]}"#,
        r#"{"type":"bend_board","bends":[{"kerf_cuts":"F2","amount":50}],"hinge":1}"#,
    ] {
        let error = serde_json::from_str::<FeatureDef<ValueInput>>(unknown).unwrap_err();
        assert!(error.to_string().contains("unknown field"), "{error}");
    }
    // A percentage, not a length: "50" is 50 in an inch design too.
    assert!(mitcad_model::parameters::slot_unit("bends.0.amount").is_unitless());
}

#[test]
fn bends_the_board_and_keeps_its_id() {
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let uid = add(&mut doc, bend_board(kerfs, json!(50))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let shape = doc.body_shape("F1.b0".parse().unwrap()).expect("the board");
    assert!(shape.history.starts_with("unite("), "{}", shape.history);
    // The mock kernel moves a shape (`move_shape`) as `transform_shape`.
    for op in ["split_body", "transform", "unite"] {
        assert!(calls(&doc, op) > 0, "{op}");
    }
    let output = doc.bend_board_output(uid).expect("the bend is kept");
    assert_eq!(output.body, "F1.b0".parse().unwrap());
    assert_eq!(output.row.hinges.len(), 16);
    assert_eq!(output.transforms.len(), 17);
    let report = &output.bends[0];
    assert_eq!(report.kerf_cuts, kerfs);
    assert_eq!(report.amount, 50.0);
    assert_eq!(report.hinges, 16);
    assert!((report.turned - std::f64::consts::FRAC_PI_4).abs() < 1e-9);
}

#[test]
fn amount_zero_still_splits() {
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let (splits, unions) = (calls(&doc, "split_body"), calls(&doc, "unite"));
    let uid = add(&mut doc, bend_board(kerfs, json!(0))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert!(calls(&doc, "split_body") > splits);
    assert!(calls(&doc, "unite") > unions);
}

#[test]
fn bends_a_slanted_kerf_cuts_at_its_positions() {
    // blocklayer's spacing: the kerfs close about the board's far face, 20
    // under the top. The second kerf crosses the centre line 136.28 from
    // the end (built from the centres it would be at 157.36).
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({"kerf_angle": "30 deg"}))).unwrap();
    let uid = add(&mut doc, bend_board(kerfs, json!(100))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let row = &doc.bend_board_output(uid).unwrap().row;
    assert!(close(row.axis, [-0.5, 0.8660254, 0.0]), "{:?}", row.axis);
    let pivot = |k: usize| row.hinges[k].pivot;
    assert!(close(pivot(0), [100.0, 50.0, 0.0]), "{:?}", pivot(0));
    assert!(
        pivot(1)
            .iter()
            .zip([136.2759873, 50.0, 0.0])
            .all(|(a, b)| (a - b).abs() < 1e-6),
        "{:?}",
        pivot(1)
    );
}

#[test]
fn refuses_an_amount_out_of_range() {
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    for amount in [120, -5] {
        let result = add(&mut doc, bend_board(kerfs, json!(amount)));
        let message = result.expect_err("refused").to_string();
        assert!(
            message.contains(&format!(
                "the bend board's amount must be from 0 to 100, got {amount}"
            )),
            "{amount}: {message}"
        );
    }
}

#[test]
fn fails_when_a_parameter_leaves_the_range() {
    let mut doc = board();
    doc.add_parameter_expression("bend", "50", None, "")
        .unwrap();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let uid = add(&mut doc, bend_board(kerfs, json!("bend"))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_eq!(doc.bend_board_output(uid).unwrap().bends[0].amount, 50.0);
    doc.set_parameter("bend", 120.0).unwrap();
    assert_eq!(
        error(&doc, uid),
        "the bend board's amount must be from 0 to 100, got 120"
    );
}

#[test]
fn refuses_a_kerf_cuts_bent_twice() {
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    add(&mut doc, bend_board(kerfs, json!(50))).unwrap();
    let message = add(&mut doc, bend_board(kerfs, json!(100)))
        .expect_err("refused")
        .to_string();
    assert!(
        message.contains("KerfCuts1 is already bent by BendBoard1: change its Amount there"),
        "{message}"
    );
    // Nor twice in one Bend Board.
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let twice = json!({"type": "bend_board", "bends": [{"kerf_cuts": kerfs, "amount": 50},
                                                      {"kerf_cuts": kerfs, "amount": 50}]});
    let message = add(&mut doc, twice).expect_err("refused").to_string();
    assert!(
        message.contains("KerfCuts1 is listed more than once"),
        "{message}"
    );
}

/// The board with KerfCuts1 and two Bend Boards of it, in timeline order: the
/// first, by `amount`, was added last, at a marker rolled back before the
/// other.
fn bent_before_its_bend_board(amount: u32) -> (Document<MockKernel>, [FeatureUid; 2]) {
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let later = add(&mut doc, bend_board(kerfs, json!(40))).unwrap();
    doc.set_marker(2).unwrap();
    let earlier = add(&mut doc, bend_board(kerfs, json!(amount))).unwrap();
    assert_eq!(status(&doc, earlier), FeatureStatus::Ok);
    doc.set_marker(4).unwrap();
    (doc, [earlier, later])
}

#[test]
fn the_later_of_two_bend_boards_of_one_kerf_cuts_fails() {
    let twice = "KerfCuts1 is already bent by BendBoard2: change its Amount there";
    // At Amount 0 it has the Kerf Cuts all the same.
    for amount in [40, 0] {
        let (mut doc, [earlier, later]) = bent_before_its_bend_board(amount);
        assert_eq!(status(&doc, earlier), FeatureStatus::Ok);
        assert_eq!(error(&doc, later), twice);

        // Saved like this the design opens again, and the earlier one's
        // Amount can be changed, as the message advises.
        let opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
        assert_eq!(opened.features().count(), 4);
        let kerfs = doc.bend_board_output(earlier).unwrap().bends[0].kerf_cuts;
        doc.edit_feature(earlier, &def(bend_board(kerfs, json!(60))))
            .unwrap();
        assert_eq!(status(&doc, earlier), FeatureStatus::Ok);
        assert_eq!(error(&doc, later), twice);
        // Neither takes on a Kerf Cuts the other one bends.
        let more = more_kerf_cuts(json!({}));
        doc.set_marker(2).unwrap();
        let second = add(&mut doc, more).unwrap();
        let only = add(&mut doc, bend_board(second, json!(0))).unwrap();
        doc.set_marker(6).unwrap();
        let both = json!({"type": "bend_board", "bends": [
            {"kerf_cuts": kerfs, "amount": 0}, {"kerf_cuts": second, "amount": 0}]});
        let refused = doc.edit_feature(earlier, &def(both)).expect_err("refused");
        assert!(
            refused.to_string().contains("is already bent by"),
            "{refused}"
        );
        doc.delete_feature(only, false).unwrap();
        doc.delete_feature(second, false).unwrap();

        // Suppressed or gone, the earlier one bends nothing: the later one
        // does.
        doc.set_suppressed(earlier, true).unwrap();
        assert_eq!(status(&doc, later), FeatureStatus::Ok);
        doc.set_suppressed(earlier, false).unwrap();
        assert_eq!(error(&doc, later), twice);
        doc.delete_feature(earlier, false).unwrap();
        assert_eq!(status(&doc, later), FeatureStatus::Ok);
    }
}

#[test]
fn a_copy_of_a_bent_board_bends_its_own_kerf_cuts() {
    // The copy goes on from its original's Bend Board, and bends a Kerf Cuts
    // of its own; the original its second one, after the copy.
    let mut doc = board();
    let first = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let second = add(&mut doc, more_kerf_cuts(json!({}))).unwrap();
    add(&mut doc, bend_board(first, json!(0))).unwrap();
    let mut by = translate("F1.b0", 0.0);
    by["copy"] = json!(true);
    let copy = add(&mut doc, by).unwrap();
    let on_copy = json!({"body": format!("{copy}.b0"), "face": format!("{copy}:inst1(F1:top)"),
                         "from_face": format!("{copy}:inst1(F1:side3)")});
    doc.kernel().measures_selections.set(true);
    for (face, origin, normal) in [
        ("top", [0.0, 0.0, 20.0], [0.0, 0.0, 1.0]),
        ("side3", [0.0; 3], [-1.0, 0.0, 0.0]),
    ] {
        doc.kernel()
            .side_planes
            .borrow_mut()
            .insert(format!("{copy}:inst1(F1:{face})"), Plane { origin, normal });
    }
    let on_copy = add(&mut doc, more_kerf_cuts(on_copy)).unwrap();
    for kerfs in [on_copy, second] {
        assert_eq!(status(&doc, kerfs), FeatureStatus::Ok);
        let bend = add(&mut doc, bend_board(kerfs, json!(100))).unwrap();
        assert_eq!(status(&doc, bend), FeatureStatus::Ok);
    }
}

#[test]
fn refuses_kerf_cuts_of_two_bodies() {
    let mut doc = board();
    add(
        &mut doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
               "length": 1000, "width": 100, "height": 20, "operation": "new_body"}),
    )
    .unwrap();
    let first = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let second = add(
        &mut doc,
        kerf_cuts(json!({"body": "F2.b0", "face": "F2:top", "from_face": "F2:side3"})),
    )
    .unwrap();
    let both = json!({"type": "bend_board", "bends": [{"kerf_cuts": first, "amount": 50},
                                                     {"kerf_cuts": second, "amount": 50}]});
    let message = add(&mut doc, both).expect_err("refused").to_string();
    assert!(
        message.contains("KerfCuts2 cuts another body than KerfCuts1"),
        "{message}"
    );
}

#[test]
fn refuses_two_kerf_cuts_with_a_kerf_in_one_place() {
    // The same kerfs cut twice: the board cannot be split at one kerf for
    // two hinges.
    let mut doc = board();
    let first = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let second = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let both = json!({"type": "bend_board", "bends": [{"kerf_cuts": first, "amount": 50},
                                                     {"kerf_cuts": second, "amount": 50}]});
    let uid = add(&mut doc, both).unwrap();
    assert_eq!(
        error(&doc, uid),
        "KerfCuts2 has a kerf where KerfCuts1 has one"
    );
}

#[test]
fn refuses_a_feature_that_is_not_kerf_cuts() {
    let mut doc = board();
    let message = add(&mut doc, bend_board(FeatureUid(1), json!(50)))
        .expect_err("refused")
        .to_string();
    assert!(
        message.contains("Box1 (F1) is not a Kerf Cuts feature"),
        "{message}"
    );
}

#[test]
fn fails_with_its_kerf_cuts() {
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let uid = add(&mut doc, bend_board(kerfs, json!(50))).unwrap();
    doc.set_suppressed(kerfs, true).unwrap();
    assert_eq!(
        error(&doc, uid),
        "Bend Board needs KerfCuts1, which is suppressed"
    );
    doc.set_suppressed(kerfs, false).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // The bend pushed off the board.
    doc.edit_feature(kerfs, &def(kerf_cuts(json!({"distance": 600}))))
        .unwrap();
    assert!(matches!(status(&doc, kerfs), FeatureStatus::Failed(_)));
    assert_eq!(error(&doc, uid), "Bend Board needs KerfCuts1, which failed");
    assert!(doc.bend_board_output(uid).is_none());
}

#[test]
fn follows_a_kerf_cuts_edit() {
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let uid = add(&mut doc, bend_board(kerfs, json!(100))).unwrap();
    assert_eq!(doc.bend_board_output(uid).unwrap().row.hinges.len(), 16);
    // A wider saw: fewer kerfs (the count follows the angle and the tool,
    // not the radius, which only spaces them).
    doc.edit_feature(kerfs, &def(kerf_cuts(json!({"kerf_width": 3}))))
        .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let count = doc.kerf_cuts_output(kerfs).unwrap().layout.count;
    assert_ne!(count, 16);
    let output = doc.bend_board_output(uid).unwrap();
    assert_eq!(output.row.hinges.len(), count);
    assert_eq!(output.bends[0].hinges, count);

    // Slanted kerfs of the other hand tilt the row the other way.
    doc.edit_feature(kerfs, &def(kerf_cuts(json!({"kerf_angle": "30 deg"}))))
        .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let axis = doc.bend_board_output(uid).unwrap().row.axis;
    assert!(close(axis, [-0.5, 0.8660254, 0.0]), "{axis:?}");
    doc.edit_feature(
        kerfs,
        &def(kerf_cuts(json!({"kerf_angle": "30 deg", "hand": "left"}))),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let axis = doc.bend_board_output(uid).unwrap().row.axis;
    assert!(close(axis, [0.5, 0.8660254, 0.0]), "{axis:?}");
}

#[test]
fn fails_when_the_kerfs_no_longer_divide_the_board() {
    // Each split at a kerf must give two pieces where the kernel cannot tell
    // what they are: here the board falls apart into three.
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    doc.kernel().split.set(Some(3));
    let uid = add(&mut doc, bend_board(kerfs, json!(50))).unwrap();
    assert_eq!(
        error(&doc, uid),
        "the board was changed after KerfCuts1: the kerfs no longer divide it"
    );
}

#[test]
fn bends_a_board_with_a_hole_at_the_middle_of_a_kerf() {
    // A hole in the flat board covers the middle of the second kerf, the
    // wood just before it included: the pieces on its sides are told apart all
    // the same. The mock cuts no holes either: it is told (`hollows`).
    let mut doc = board();
    doc.kernel().copies_by_bounds.set(true);
    doc.kernel().split_patch_bounds.set(true);
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    hollow_kerfs(&doc, kerfs, 0.0);
    let at = doc.kerf_cuts_output(kerfs).unwrap().layout.centers[1];
    doc.kernel().hollows.borrow_mut().push(BoundingBox {
        min: [at - 5.0, 45.0, -1.0],
        max: [at + 5.0, 55.0, 21.0],
    });
    let uid = add(&mut doc, bend_board(kerfs, json!(100))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
}

#[test]
fn fills_the_wood_under_each_kerf() {
    // Touching: the kerfs close about their bottoms, 17 under the face, so
    // the 3 mm of wood under each opens a wedge that its section, the face
    // the split left there, fills. blocklayer's spacing pivots on the far face: nothing to fill.
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({"kerfs_close": null}))).unwrap();
    let uid = add(&mut doc, bend_board(kerfs, json!(50))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let output = doc.bend_board_output(uid).unwrap();
    let hinges = output.row.hinges.len();
    assert_eq!(calls(&doc, "revolve_face"), hinges);
    let alpha = output.bends[0].per_hinge;
    assert!((alpha - std::f64::consts::FRAC_PI_4 / hinges as f64).abs() < 1e-12);
    let specs = doc.kernel().specs.borrow().clone();
    let sector = specs
        .iter()
        .find(|s| s.starts_with("revolve_face F3 F3:split("))
        .expect("a sector");
    assert!(sector.contains(&format!("angles {alpha}")), "{sector}");

    // Flat: nothing turns, nothing to fill.
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({"kerfs_close": null}))).unwrap();
    add(&mut doc, bend_board(kerfs, json!(0))).unwrap();
    assert_eq!(calls(&doc, "revolve_face"), 0);

    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    add(&mut doc, bend_board(kerfs, json!(100))).unwrap();
    assert_eq!(calls(&doc, "revolve_face"), 0);
}

#[test]
fn a_later_bend_board_bends_where_the_board_is_now() {
    // Two bends cut flat; the first bent fully, then the second, whose
    // kerfs the first bend carried along with its last segment.
    let mut doc = board();
    let first = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let second = add(
        &mut doc,
        kerf_cuts(json!({"distance": 700, "angle": "30 deg"})),
    )
    .unwrap();
    let earlier = add(&mut doc, bend_board(first, json!(100))).unwrap();
    let later = add(&mut doc, bend_board(second, json!(100))).unwrap();
    assert_eq!(status(&doc, later), FeatureStatus::Ok);
    let carried = doc.bend_board_output(earlier).unwrap().transforms[16];
    let flat = doc.kerf_cuts_output(second).unwrap().frame;
    let moved = carried.apply_frame(&flat);
    let row = &doc.bend_board_output(later).unwrap().row;
    assert!(close(row.frame.origin, moved.origin), "{:?}", row.frame);
    assert!(close(row.frame.x_axis, moved.x_axis), "{:?}", row.frame);
    assert!(close(row.frame.y_axis, moved.y_axis), "{:?}", row.frame);
    // Turned a quarter about the first bend's axis (+y): the face's normal
    // now points along -x.
    assert!(close(moved.y_axis, [1.0, 0.0, 0.0]), "{moved:?}");
}

#[test]
fn finds_each_hinges_sides_on_a_curled_board() {
    // A 180° bend at 300 curls the board's far part back over its start;
    // a lip bent after it at 20. The kernel's order of a split's pieces
    // does not say which is before the kerf (OCCT orders them by their
    // middles, and the curled far piece's lies before the lip's kerf): the
    // wood each piece has beside the kerf does. The mock gives the
    // piece on the patch's high side, after the kerf, first (#0), and
    // models the pieces as boxes, so it shows which piece is taken for
    // which segment, not the bent geometry (`cli.bend_board` checks that).
    let mut doc = board();
    doc.kernel().split_patch_bounds.set(true);
    doc.kernel().copies_by_bounds.set(true);
    let curl = add(
        &mut doc,
        kerf_cuts(json!({"distance": 300, "radius": 100, "angle": "180 deg"})),
    )
    .unwrap();
    let lip = add(
        &mut doc,
        kerf_cuts(json!({"distance": 20, "radius": 50, "angle": "30 deg"})),
    )
    .unwrap();
    // The kerfs' voids, where each Bend Board finds them (the curl leaves
    // the lip's where they were cut).
    hollow_kerfs(&doc, curl, 0.0);
    hollow_kerfs(&doc, lip, 0.0);
    let first = add(&mut doc, bend_board(curl, json!(100))).unwrap();
    assert_eq!(status(&doc, first), FeatureStatus::Ok);
    let board_uid = "F1.b0".parse().unwrap();
    let curled = doc.body_shape(board_uid).unwrap().history.clone();
    let uid = add(&mut doc, bend_board(lip, json!(100))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let bent = doc.body_shape(board_uid).unwrap().history.clone();
    // From End: the lip's end, before its first kerf (#1), stays.
    let lip_end = format!("unite(moved(split({curled})#1,0,0,0),");
    assert!(bent.starts_with(&lip_end), "{bent}");
    // The rest (#0) is split on at the next kerf, its piece before that
    // kerf turned by the first hinge.
    let next = format!("moved(split(split({curled})#0)#1,");
    let turned = &bent[bent.find(&next).expect("the second segment") + next.len()..];
    assert!(!turned.starts_with("0,0,0)"), "{turned}");
}

#[test]
fn the_type_is_listed() {
    assert!(FeatureDef::TYPE_NAMES.contains(&"bend_board"));
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    use mitcad_model_api::DocumentApi;
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn near(value: &Value, expected: f64) -> bool {
    value.as_f64().is_some_and(|v| (v - expected).abs() < 1e-9)
}

#[test]
fn the_query_reports_the_bend() {
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let uid = add(&mut doc, bend_board(kerfs, json!(50))).unwrap();
    let answer = query(&doc, json!({"query": "bend_board", "uid": uid}));
    assert_eq!(answer["status"], "ok", "{answer}");
    assert_eq!(answer["name"], "BendBoard1");
    assert_eq!(answer["fixed"], "from_end");
    assert_eq!(answer["axis"], json!([0.0, 1.0, 0.0]));
    // blocklayer's 16 kerfs of 90°, half way: each 45° / 16 about the
    // outside face (Glue Gap empty), 31.416 apart.
    let bend = &answer["bends"][0];
    assert_eq!(bend["kerf_cuts"], json!(kerfs));
    assert!(near(&bend["amount"], 50.0), "{bend}");
    assert!(near(&bend["turned_deg"], 45.0), "{bend}");
    assert!(near(&bend["target_deg"], 90.0), "{bend}");
    assert_eq!(bend["hinges"], 16);
    let alpha = 45.0 / 16.0;
    assert!(near(&bend["per_hinge_deg"], alpha), "{bend}");
    let half = (alpha / 2.0_f64).to_radians();
    assert!(
        near(&bend["opening"], 2.0 - 2.0 * 20.0 * half.tan()),
        "{bend}"
    );
    let spacing = std::f64::consts::PI * 300.0 / 2.0 / 15.0;
    assert!(
        near(&bend["radius"], spacing / (2.0 * half.sin())),
        "{bend}"
    );
    let hinges = answer["hinges"].as_array().unwrap();
    assert_eq!(hinges.len(), 16);
    assert!(near(&hinges[0]["at"], 100.0), "{answer}");
    assert_eq!(hinges[0]["kerf_cuts"], json!(kerfs));
}

#[test]
fn the_query_reports_a_failure_and_no_preview_without_one() {
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({"distance": 600}))).unwrap();
    let uid = add(&mut doc, bend_board(kerfs, json!(100))).unwrap();
    let answer = query(&doc, json!({"query": "bend_board", "uid": uid}));
    assert_eq!(answer["status"], "error", "{answer}");
    assert_eq!(answer["error"], "Bend Board needs KerfCuts1, which failed");
    assert!(answer.get("bends").is_none(), "{answer}");
    use mitcad_model_api::DocumentApi;
    let not = doc.query(&json!({"query": "bend_board", "uid": kerfs}).to_string());
    assert!(
        not.unwrap_err()
            .to_string()
            .contains("KerfCuts1 is not a Bend Board feature")
    );
    let none = doc.query(&json!({"query": "bend_board", "preview": true}).to_string());
    assert!(
        none.unwrap_err()
            .to_string()
            .contains("no Bend Board feature is being previewed")
    );
}

#[test]
fn the_preview_reports_the_bend_for_the_panel() {
    use mitcad_model_api::DocumentApi;
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let command = json!({"cmd": "add_feature", "def": bend_board(kerfs, json!(100))});
    let report: Value = serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap();
    assert!(
        near(&report["bend_board"]["bends"][0]["turned_deg"], 90.0),
        "{report}"
    );
    assert_eq!(report["bend_board"]["hinges"].as_array().unwrap().len(), 16);
    let previewed = query(&doc, json!({"query": "bend_board", "preview": true}));
    assert_eq!(previewed["status"], "preview");
    assert_eq!(previewed["bends"][0]["hinges"], 16);
    assert!(previewed.get("fixed").is_none(), "{previewed}");
}

// A Kerf Cuts on the opposite face turns its hinges the other way: only its
// report says so.
#[test]
fn reports_a_bend_on_the_opposite_face_as_the_other_way() {
    let mut doc = board();
    let top = add(&mut doc, kerf_cuts(json!({"distance": 100, "radius": 100}))).unwrap();
    let bottom = add(
        &mut doc,
        kerf_cuts(json!({"face": "F1:bottom", "distance": 700, "radius": 100})),
    )
    .unwrap();
    let uid = add(
        &mut doc,
        json!({"type": "bend_board", "bends": [
            {"kerf_cuts": top, "amount": 100}, {"kerf_cuts": bottom, "amount": 100}]}),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let output = doc.bend_board_output(uid).expect("the bend is kept");
    assert!(!output.bends[0].other_way);
    assert!(output.bends[1].other_way);
    let query = query(&doc, json!({"query": "bend_board", "uid": uid}));
    assert!(query["bends"][0].get("other_way").is_none());
    assert_eq!(query["bends"][1]["other_way"], json!(true));
}

#[test]
fn refuses_bends_on_two_legs_of_an_earlier_bend() {
    // An L: BendBoard1 folds the board 90° at 400 (KerfCuts2). KerfCuts1
    // (at 50) lies on its first leg, KerfCuts3 (at 800) on the turned one:
    // one row of hinges along the first leg would not follow the second.
    let mut doc = board();
    let bend = |distance: u32| kerf_cuts(json!({"distance": distance, "radius": 50}));
    let first_leg = add(&mut doc, bend(50)).unwrap();
    let fold = add(&mut doc, bend(400)).unwrap();
    let second_leg = add(&mut doc, bend(800)).unwrap();
    let earlier = add(&mut doc, bend_board(fold, json!(100))).unwrap();
    assert_eq!(status(&doc, earlier), FeatureStatus::Ok);
    let both = json!({"type": "bend_board", "bends": [{"kerf_cuts": first_leg, "amount": 100},
                                                     {"kerf_cuts": second_leg, "amount": 100}]});
    let uid = add(&mut doc, both).unwrap();
    assert_eq!(
        error(&doc, uid),
        "KerfCuts1 and KerfCuts3 lie on either side of a bend BendBoard1 made: bend them with a Bend Board each"
    );
}

/// A Move of the board, or of a copy of it.
fn translate(body: &str, x: f64) -> Value {
    json!({"type": "move", "bodies": [body],
           "transform": {"type": "translate_xyz", "x": x, "y": 0, "z": 0}})
}

/// A turn of the board about the axis along z through `origin`.
fn turn(body: &str, origin: [f64; 3], degrees: f64) -> Value {
    json!({"type": "move", "bodies": [body],
           "transform": {"type": "rotate", "angle": format!("{degrees} deg"),
                         "axis": {"origin": origin, "direction": [0, 0, 1]}}})
}

#[test]
fn bends_a_board_moved_after_its_kerf_cuts() {
    // A Move between the Kerf Cuts and the Bend Board takes the board, and
    // its kerfs, 50 along x: the hinges are there. The mock cuts no kerfs:
    // their voids are told it (`hollows`).
    let mut doc = board();
    doc.kernel().copies_by_bounds.set(true);
    doc.kernel().split_patch_bounds.set(true);
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let flat = doc.kerf_cuts_output(kerfs).unwrap().frame;
    let moved = add(&mut doc, translate("F1.b0", 50.0)).unwrap();
    hollow_kerfs(&doc, kerfs, 50.0);
    let uid = add(&mut doc, bend_board(kerfs, json!(100))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let row = &doc.bend_board_output(uid).unwrap().row;
    // KerfCuts1's frame is at (0, 50, 20), its first kerf at 100; it pivots
    // on the far face.
    assert!(close(row.frame.origin, [50.0, 50.0, 20.0]), "{row:?}");
    assert!(close(row.hinges[0].pivot, [150.0, 50.0, 0.0]), "{row:?}");

    // The Move edited, and suppressed: the bend follows.
    doc.kernel().hollows.borrow_mut().clear();
    hollow_kerfs(&doc, kerfs, 80.0);
    doc.edit_feature(moved, &def(translate("F1.b0", 80.0)))
        .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let origin = doc.bend_board_output(uid).unwrap().row.frame.origin;
    assert!(close(origin, [80.0, 50.0, 20.0]), "{origin:?}");
    doc.kernel().hollows.borrow_mut().clear();
    hollow_kerfs(&doc, kerfs, 0.0);
    doc.set_suppressed(moved, true).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let origin = doc.bend_board_output(uid).unwrap().row.frame.origin;
    assert!(close(origin, flat.origin), "{origin:?}");

    // Turned 30° about z: x goes to (cos 30°, sin 30°). (The mock's boxes
    // lie along the axes, so it is not asked where the turned kerfs are.)
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    add(&mut doc, turn("F1.b0", [0.0; 3], 30.0)).unwrap();
    let uid = add(&mut doc, bend_board(kerfs, json!(100))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let row = &doc.bend_board_output(uid).unwrap().row;
    let (cos, sin) = (0.75_f64.sqrt(), 0.5);
    assert!(close(row.frame.x_axis, [cos, sin, 0.0]), "{row:?}");
    assert!(close(row.frame.y_axis, [0.0, 0.0, -1.0]), "{row:?}");
    assert!(close(row.axis, [-sin, cos, 0.0]), "{row:?}");
    // (100, 50, 0) turned.
    let pivot = [100.0 * cos - 50.0 * sin, 100.0 * sin + 50.0 * cos, 0.0];
    assert!(close(row.hinges[0].pivot, pivot), "{row:?}");
}

#[test]
fn a_later_bend_board_follows_a_bent_board_moved() {
    // As `a_later_bend_board_bends_where_the_board_is_now`, the bent board
    // turned and moved between the two: the second's kerfs go by the first
    // bend, then by both Moves.
    let mut doc = board();
    let first = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let second = add(
        &mut doc,
        kerf_cuts(json!({"distance": 700, "angle": "30 deg"})),
    )
    .unwrap();
    let earlier = add(&mut doc, bend_board(first, json!(100))).unwrap();
    add(&mut doc, turn("F1.b0", [0.0; 3], 90.0)).unwrap();
    add(&mut doc, translate("F1.b0", 40.0)).unwrap();
    let later = add(&mut doc, bend_board(second, json!(100))).unwrap();
    assert_eq!(status(&doc, later), FeatureStatus::Ok);
    let flat = doc.kerf_cuts_output(second).unwrap().frame;
    let bent = doc.bend_board_output(earlier).unwrap().transforms[16].apply_frame(&flat);
    let row = &doc.bend_board_output(later).unwrap().row;
    // A quarter turn about z: (x, y, z) to (-y, x, z).
    let [x, y, z] = bent.origin;
    assert!(close(row.frame.origin, [40.0 - y, x, z]), "{row:?}");
    let [x, y, z] = bent.y_axis;
    assert!(close(row.frame.y_axis, [-y, x, z]), "{row:?}");
}

#[test]
fn a_move_of_another_body_leaves_a_bend_board_as_it_is() {
    let mut doc = board();
    add(
        &mut doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
               "length": 1000, "width": 100, "height": 20, "operation": "new_body"}),
    )
    .unwrap();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let other = add(&mut doc, translate("F2.b0", 50.0)).unwrap();
    let mut copy = translate("F1.b0", 50.0);
    copy["copy"] = json!(true);
    add(&mut doc, copy).unwrap();
    let uid = add(&mut doc, bend_board(kerfs, json!(100))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let origin = doc.bend_board_output(uid).unwrap().row.frame.origin;
    assert!(close(origin, [0.0, 50.0, 20.0]), "{origin:?}");
    doc.edit_feature(other, &def(translate("F2.b0", 70.0)))
        .unwrap();
    assert_eq!(doc.stats().evaluated, [other]);
    // Now it moves the board.
    doc.edit_feature(other, &def(translate("F1.b0", 70.0)))
        .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let origin = doc.bend_board_output(uid).unwrap().row.frame.origin;
    assert!(close(origin, [70.0, 50.0, 20.0]), "{origin:?}");
}

#[test]
fn refuses_kerfs_that_are_not_where_they_were_cut() {
    // The voids are 50 along x from where the Kerf Cuts cut them, and no
    // Move says why. The mock cuts no kerfs: their voids are told it
    // (`hollows`), so it shows that the Bend Board looks for a void where
    // the kerf was cut and finds wood, not that a real cut leaves one there.
    let mut doc = board();
    doc.kernel().copies_by_bounds.set(true);
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    hollow_kerfs(&doc, kerfs, 50.0);
    let uid = add(&mut doc, bend_board(kerfs, json!(100))).unwrap();
    assert_eq!(
        error(&doc, uid),
        "KerfCuts1's kerfs are not where it cut them: the board was changed after it"
    );

    // Each kerf's void where it was cut.
    let mut doc = board();
    doc.kernel().copies_by_bounds.set(true);
    doc.kernel().split_patch_bounds.set(true);
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    hollow_kerfs(&doc, kerfs, 0.0);
    let uid = add(&mut doc, bend_board(kerfs, json!(100))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
}

#[test]
fn fails_when_a_kerf_cuts_is_picked_again_on_another_board() {
    // Both Kerf Cuts cut Box1's board when the Bend Board was made. Picking
    // the second again on Box2's is refused as an edit, and a design file
    // that says so (written by hand or by another build) is refused when
    // opened. (The Bend Board's evaluation says the same, should a Kerf
    // Cuts ever reach it on another board.)
    let mut doc = board();
    add(
        &mut doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
               "length": 1000, "width": 100, "height": 20, "operation": "new_body"}),
    )
    .unwrap();
    let first = add(&mut doc, kerf_cuts(json!({"radius": 100}))).unwrap();
    let second = add(&mut doc, kerf_cuts(json!({"distance": 700, "radius": 100}))).unwrap();
    let both = json!({"type": "bend_board", "bends": [{"kerf_cuts": first, "amount": 100},
                                                     {"kerf_cuts": second, "amount": 100}]});
    let uid = add(&mut doc, both).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let other = json!({"body": "F2.b0", "face": "F2:top", "from_face": "F2:side3"});
    let repicked = kerf_cuts(
        json!({"body": "F2.b0", "face": "F2:top", "from_face": "F2:side3",
                                    "distance": 700, "radius": 100}),
    );
    let message = doc
        .edit_feature(second, &def(repicked))
        .expect_err("refused")
        .to_string();
    assert!(
        message.contains("KerfCuts2 cuts another body than KerfCuts1"),
        "{message}"
    );
    // The file: KerfCuts2 on Box2's board.
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    fn repick(value: &mut Value, other: &Value) -> bool {
        match value {
            Value::Object(map) if map.get("name") == Some(&json!("KerfCuts2")) => {
                for (key, field) in other.as_object().unwrap() {
                    map.insert(key.clone(), field.clone());
                }
                true
            }
            Value::Object(map) => map.values_mut().any(|v| repick(v, other)),
            Value::Array(items) => items.iter_mut().any(|v| repick(v, other)),
            _ => false,
        }
    }
    assert!(repick(&mut file, &other), "{file}");
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let Err(error) = Document::from_json(&file.to_string(), kernel) else {
        panic!("the file is refused");
    };
    assert!(
        error
            .to_string()
            .contains("KerfCuts2 cuts another body than KerfCuts1: a Bend Board bends one board"),
        "{error}"
    );
}

#[test]
fn a_kerf_closed_past_its_face_is_reported_closed() {
    // blocklayer's spacing turns each kerf w / T = 0.1 rad, a little past
    // where its face edges meet (2·atan(w / 2T) = 0.09992): 8 kerfs of
    // 0.8 rad close 2 − 2·20·tan 0.05 = −0.00167 at the face, reported 0.
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({"angle": 0.8}))).unwrap();
    let uid = add(&mut doc, bend_board(kerfs, json!(100))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let report = &doc.bend_board_output(uid).unwrap().bends[0];
    assert_eq!(report.hinges, 8);
    assert!((report.per_hinge - 0.1).abs() < 1e-12, "{report:?}");
    assert_eq!(report.opening, 0.0);
    let answer = query(&doc, json!({"query": "bend_board", "uid": uid}));
    assert_eq!(answer["bends"][0]["opening"], json!(0.0), "{answer}");
}

#[test]
fn keeps_the_board_before_and_after_its_bend() {
    // Touching kerfs, so that there is wood under each to fill.
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({"kerfs_close": null}))).unwrap();
    let id = "F1.b0".parse().unwrap();
    let flat = doc.body_shape(id).expect("the board").history.clone();
    let uid = add(&mut doc, bend_board(kerfs, json!(50))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let pairs = doc.bend_board_pairs(uid);
    assert_eq!(pairs.len(), 1);
    let pair = &pairs[0];
    let output = doc.bend_board_output(uid).unwrap();
    let hinges = output.row.hinges.len();
    assert_eq!(pair.bend_board, uid);
    assert_eq!(pair.flat.history, flat);
    assert_eq!(pair.bent.history, doc.body_shape(id).unwrap().history);
    assert_eq!(pair.row, output.row);
    assert_eq!(pair.transforms, output.transforms);
    assert_eq!(pair.fixed, Default::default());
    // Each segment and each wedge as it went into the union, in its order.
    assert_eq!(pair.pieces.len(), hinges + 1);
    assert_eq!(pair.wedges.len(), hinges);
    assert!(pair.pieces.iter().all(|piece| piece.len() == 1));
    assert!(pair.wedges.iter().all(|wedge| wedge.len() == 1));
    let parts: Vec<&str> = pair
        .pieces
        .iter()
        .chain(&pair.wedges)
        .flatten()
        .map(|part| part.history.as_str())
        .collect();
    assert_eq!(pair.bent.history, format!("unite({})", parts.join(",")));

    // Pivoting on the far face, there is nothing to fill.
    let mut doc = board();
    let kerfs = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let uid = add(&mut doc, bend_board(kerfs, json!(50))).unwrap();
    let pairs = doc.bend_board_pairs(uid);
    assert_eq!(pairs[0].wedges.len(), pairs[0].pieces.len() - 1);
    assert!(pairs[0].wedges.iter().all(Vec::is_empty));
}

#[test]
fn a_second_bend_board_keeps_both_pairs() {
    let mut doc = board();
    let first = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let second = add(
        &mut doc,
        kerf_cuts(json!({"distance": 700, "angle": "30 deg"})),
    )
    .unwrap();
    let earlier = add(&mut doc, bend_board(first, json!(100))).unwrap();
    let later = add(&mut doc, bend_board(second, json!(100))).unwrap();
    assert_eq!(status(&doc, later), FeatureStatus::Ok);
    let before = doc.bend_board_pairs(earlier);
    let pairs = doc.bend_board_pairs(later);
    assert_eq!(before.len(), 1);
    let uids: Vec<FeatureUid> = pairs.iter().map(|pair| pair.bend_board).collect();
    assert_eq!(uids, [earlier, later]);
    assert_eq!(pairs[0].flat.history, before[0].flat.history);
    assert_eq!(pairs[0].bent.history, before[0].bent.history);
    assert_eq!(pairs[1].flat.history, pairs[0].bent.history);
    let id = "F1.b0".parse().unwrap();
    assert_eq!(pairs[1].bent.history, doc.body_shape(id).unwrap().history);
}

#[test]
fn the_pairs_are_moved_with_the_board() {
    // The bent board turned and moved between two Bend Boards: the second
    // keeps the first's pair where the board is then.
    let mut doc = board();
    let first = add(&mut doc, kerf_cuts(json!({}))).unwrap();
    let second = add(
        &mut doc,
        kerf_cuts(json!({"distance": 700, "angle": "30 deg"})),
    )
    .unwrap();
    let earlier = add(&mut doc, bend_board(first, json!(100))).unwrap();
    add(&mut doc, turn("F1.b0", [0.0; 3], 90.0)).unwrap();
    add(&mut doc, translate("F1.b0", 40.0)).unwrap();
    let later = add(&mut doc, bend_board(second, json!(100))).unwrap();
    assert_eq!(status(&doc, later), FeatureStatus::Ok);
    let was = &doc.bend_board_pairs(earlier)[0];
    let pairs = doc.bend_board_pairs(later);
    assert_eq!(pairs.len(), 2);
    let now = &pairs[0];
    assert_eq!(now.bend_board, earlier);
    // A quarter turn about z, then 40 along x: (x, y, z) to (40 - y, x, z).
    let moved = |[x, y, z]: [f64; 3]| [40.0 - y, x, z];
    assert!(close(now.row.frame.origin, moved(was.row.frame.origin)));
    for (now, was) in now.row.hinges.iter().zip(&was.row.hinges) {
        assert!(close(now.pivot, moved(was.pivot)), "{now:?}");
    }
    // A motion T of the board where it was is M T M⁻¹ where it is now.
    for (now, was) in now.transforms.iter().zip(&was.transforms) {
        for point in [[0.0; 3], [100.0, 20.0, 5.0], [-3.0, 70.0, 11.0]] {
            let expected = moved(was.apply_point(point));
            assert!(close(now.apply_point(moved(point)), expected));
        }
    }
    // Every shape of it is moved, once for both Moves.
    let parts = |pair: &BoardPair<MockShape>| -> Vec<String> {
        [&pair.flat, &pair.bent]
            .into_iter()
            .chain(pair.pieces.iter().chain(&pair.wedges).flatten())
            .map(|shape| shape.history.clone())
            .collect()
    };
    let (now, was) = (parts(now), parts(was));
    assert_eq!(now.len(), was.len());
    for (now, was) in now.iter().zip(&was) {
        assert_eq!(now, &format!("moved({was},40,0,0)"));
    }
}

/// A second board's worth of kerfs: clear of `kerf_cuts`' own.
fn more_kerf_cuts(more: Value) -> Value {
    let mut def = kerf_cuts(json!({"distance": 700, "angle": "30 deg"}));
    for (key, value) in more.as_object().unwrap() {
        def[key] = value.clone();
    }
    def
}

#[test]
fn the_pairs_of_a_copy_have_the_copys_names() {
    // The bent board copied, the copy bent again; then a copy of a copy,
    // with a Move between the two copies. (Bent by 0: the mock's bounds of
    // a curled board would give Kerf Cuts no thickness to measure.)
    for twice in [false, true] {
        let mut doc = board();
        let first = add(&mut doc, kerf_cuts(json!({}))).unwrap();
        let earlier = add(&mut doc, bend_board(first, json!(0))).unwrap();
        let mut by = translate("F1.b0", 40.0);
        by["copy"] = json!(true);
        let mut copy = add(&mut doc, by).unwrap();
        let mut prefix = format!("{copy}:inst1(");
        if twice {
            add(&mut doc, translate(&format!("{copy}.b0"), 5.0)).unwrap();
            let mut by = translate(&format!("{copy}.b0"), 7.0);
            by["copy"] = json!(true);
            copy = add(&mut doc, by).unwrap();
            prefix = format!("{copy}:inst1({prefix}");
        }
        let body = format!("{copy}.b0");
        let given = doc.body_shape(body.parse().unwrap()).unwrap().clone();
        let close = if twice { "))" } else { ")" };
        let (top, end) = (
            format!("{prefix}F1:top{close}"),
            format!("{prefix}F1:side3{close}"),
        );
        // The mock knows a box's planes by its own names only.
        doc.kernel().measures_selections.set(true);
        let x = if twice { 52.0 } else { 40.0 };
        *doc.kernel().curves.borrow_mut() = outline(x, x + 1000.0);
        for (face, origin, normal) in [
            (&top, [x, 0.0, 20.0], [0.0, 0.0, 1.0]),
            (&end, [x, 0.0, 0.0], [-1.0, 0.0, 0.0]),
        ] {
            let plane = Plane { origin, normal };
            doc.kernel()
                .side_planes
                .borrow_mut()
                .insert(face.clone(), plane);
        }
        let second = add(
            &mut doc,
            more_kerf_cuts(json!({"body": body, "face": top, "from_face": end})),
        )
        .unwrap();
        assert_eq!(status(&doc, second), FeatureStatus::Ok);
        let later = add(&mut doc, bend_board(second, json!(100))).unwrap();
        assert_eq!(status(&doc, later), FeatureStatus::Ok);
        let pairs = doc.bend_board_pairs(later);
        let uids: Vec<FeatureUid> = pairs.iter().map(|pair| pair.bend_board).collect();
        assert_eq!(uids, [earlier, later]);
        let pair = &pairs[0];
        assert_eq!(pair.bent.faces, given.faces);
        for shape in [&pair.flat, &pair.bent]
            .into_iter()
            .chain(pair.pieces.iter().chain(&pair.wedges).flatten())
        {
            assert!(!shape.faces.is_empty());
            for face in &shape.faces {
                assert!(face.to_string().starts_with(&prefix), "{face}");
            }
        }
        // And the place: the mock writes each motion into the history.
        let place = |history: &str| {
            let was = &doc.bend_board_pairs(earlier)[0].bent.history;
            history.replace(was.as_str(), "bent")
        };
        let x = if twice {
            "moved(moved(bent,52,0,0,inst1),0,0,0,inst1)"
        } else {
            "moved(bent,40,0,0,inst1)"
        };
        assert_eq!(place(&pair.bent.history), x);
    }
}

#[test]
fn a_suppressed_bend_board_leaves_its_pair_out() {
    let mut doc = board();
    let kerfs = [
        kerf_cuts(json!({})),
        more_kerf_cuts(json!({})),
        more_kerf_cuts(json!({"distance": 900, "angle": "10 deg"})),
    ]
    .map(|def| add(&mut doc, def).unwrap());
    let bends = kerfs.map(|uid| add(&mut doc, bend_board(uid, json!(100))).unwrap());
    let kept = |doc: &Document<MockKernel>| -> Vec<FeatureUid> {
        let pairs = doc.bend_board_pairs(bends[2]);
        pairs.iter().map(|pair| pair.bend_board).collect()
    };
    assert_eq!(kept(&doc), bends);
    doc.set_suppressed(bends[1], true).unwrap();
    assert_eq!(status(&doc, bends[2]), FeatureStatus::Ok);
    assert_eq!(kept(&doc), [bends[0], bends[2]]);
}
