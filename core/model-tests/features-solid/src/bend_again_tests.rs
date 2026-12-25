// SPDX-License-Identifier: MIT
//! Bend Again in documents with the mock kernel:
//!
//! - a board nothing changed since its Flatten Board comes back as it was
//!   flattened, without a comparison: one bend, several, moved since, a copy
//!   on its own, and after the bend's Amount was edited;
//! - one that was changed is compared with the flat one, and only where it
//!   was changed;
//! - the refusals: a board that is not flattened, or by another Flatten
//!   Board, one that is suppressed or failed, a board changed as a whole,
//!   wood across a bend;
//! - what later features see: a Bend Board bends kerfs cut while the board
//!   was flat, where the board is then.
//!
//! The geometry is checked with OCCT in `cli.flatten_board`
//! (`tools/cli/tests/flatten_board.json`).

use serde_json::{Value, json};

use mitcad_model::features::bend_board::hinges::Row;
use mitcad_model::features::{FeatureDef, ValueInput};
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};

use crate::flatten_board_tests::{
    add, add_ok, bend_board, bent, block, board, booleans, error, flatten_board, kerf_cuts, mirror,
    scale, shape, translate,
};

fn bend_again(body: &str, flatten: FeatureUid) -> Value {
    json!({"type": "bend_again", "body": body, "flatten": flatten})
}

/// The board bent by BendBoard1 and laid flat by FlattenBoard1.
fn flattened() -> (Document<MockKernel>, FeatureUid, FeatureUid) {
    let (mut doc, bend, _) = bent();
    let flatten = add_ok(&mut doc, flatten_board("F1.b0"));
    (doc, bend, flatten)
}

#[test]
fn the_definition_round_trips() {
    let text = r#"{"type":"bend_again","body":"F1.b0","flatten":"F4"}"#;
    let parsed: FeatureDef<ValueInput> = serde_json::from_str(text).unwrap();
    assert_eq!(serde_json::to_string(&parsed).unwrap(), text);
    assert!(FeatureDef::TYPE_NAMES.contains(&"bend_again"));
    let mut slots = 0;
    parsed
        .map_params(&mut |_, _| {
            slots += 1;
            Ok::<_, ()>(())
        })
        .unwrap();
    assert_eq!(slots, 0);
    for wrong in [
        r#"{"type":"bend_again","body":"F1.b0","flatten":"F4","amount":1}"#,
        r#"{"type":"bend_again","body":"F1.b0"}"#,
    ] {
        assert!(serde_json::from_str::<FeatureDef<ValueInput>>(wrong).is_err());
    }
}

#[test]
fn bends_back_to_the_board_that_was_flattened() {
    let (mut doc, bend, flat) = bent();
    // As it was flattened, not as the Bend Board made it.
    add_ok(&mut doc, block("cut"));
    let was_bent = shape(&doc, "F1.b0");
    doc.kernel().split.set(Some(0));
    let flatten = add_ok(&mut doc, flatten_board("F1.b0"));
    let before = booleans(&doc);
    let uid = add_ok(&mut doc, bend_again("F1.b0", flatten));
    assert_eq!(doc.feature(uid).unwrap().name, "BendAgain1");
    assert_eq!(booleans(&doc), before);
    assert_eq!(shape(&doc, "F1.b0"), was_bent);
    let pairs = doc.bend_board_pairs(uid);
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].bend_board, bend);
    assert_eq!(pairs[0].flat, flat);
    assert_eq!(pairs[0].bent, was_bent);
    // And there again, and back again.
    let flatten = add_ok(&mut doc, flatten_board("F1.b0"));
    assert_eq!(shape(&doc, "F1.b0"), flat);
    add_ok(&mut doc, bend_again("F1.b0", flatten));
    assert_eq!(shape(&doc, "F1.b0"), was_bent);
    assert_eq!(booleans(&doc), before);
}

#[test]
fn bends_every_bend_of_a_chain_again() {
    let mut doc = board();
    let kerfs = [kerf_cuts(100, 90), kerf_cuts(700, 30)].map(|def| add_ok(&mut doc, def));
    let bends = kerfs.map(|uid| add_ok(&mut doc, bend_board(uid)));
    let was_bent = shape(&doc, "F1.b0");
    let kept = doc.bend_board_pairs(bends[1]);
    let flatten = add_ok(&mut doc, flatten_board("F1.b0"));
    let before = booleans(&doc);
    let uid = add_ok(&mut doc, bend_again("F1.b0", flatten));
    assert_eq!(booleans(&doc), before);
    assert_eq!(shape(&doc, "F1.b0"), was_bent);
    let pairs = doc.bend_board_pairs(uid);
    assert_eq!([pairs[0].bend_board, pairs[1].bend_board], bends);
    for (pair, kept) in pairs.iter().zip(&kept) {
        assert_eq!((&pair.flat, &pair.bent), (&kept.flat, &kept.bent));
    }
}

#[test]
fn bends_again_where_the_board_was_moved_to() {
    let (mut doc, _, flatten) = flattened();
    let was_bent = doc.bend_board_pairs(flatten)[0].bent.clone();
    add_ok(&mut doc, translate("F1.b0", 40, false));
    add_ok(&mut doc, translate("F1.b0", 5, false));
    let before = booleans(&doc);
    add_ok(&mut doc, bend_again("F1.b0", flatten));
    assert_eq!(booleans(&doc), before);
    let history = shape(&doc, "F1.b0").history;
    assert_eq!(history, format!("moved({},45,0,0)", was_bent.history));
}

#[test]
fn a_copy_of_the_flat_board_bends_again_on_its_own() {
    let (mut doc, _, flatten) = flattened();
    let flat = shape(&doc, "F1.b0");
    let was_bent = doc.bend_board_pairs(flatten)[0].bent.clone();
    let copy = add_ok(&mut doc, translate("F1.b0", 40, true));
    let body = format!("{copy}.b0");
    add_ok(&mut doc, bend_again(&body, flatten));
    assert_eq!(
        shape(&doc, &body).history,
        format!("moved({},40,0,0,inst1)", was_bent.history)
    );
    assert_eq!(shape(&doc, "F1.b0"), flat);
    add_ok(&mut doc, bend_again("F1.b0", flatten));
    assert_eq!(shape(&doc, "F1.b0"), was_bent);
}

#[test]
fn compares_only_when_the_board_changed() {
    let (mut doc, _, flatten) = flattened();
    let was_bent = doc.bend_board_pairs(flatten)[0].bent.clone();
    let hole = add_ok(&mut doc, block("cut"));
    let changed = shape(&doc, "F1.b0");
    // Told that a cut leaves nothing, the mock finds the same wood.
    doc.kernel().split.set(Some(0));
    let before = doc.kernel().calls.borrow()["cut"];
    let uid = add_ok(&mut doc, bend_again("F1.b0", flatten));
    assert_eq!(doc.kernel().calls.borrow()["cut"], before + 2);
    assert_eq!(shape(&doc, "F1.b0"), was_bent);
    // What is kept as the flat board is the board as it was bent.
    assert_eq!(doc.bend_board_pairs(uid)[0].flat, changed);
    let before = doc.kernel().calls.borrow()["cut"];
    doc.set_suppressed(hole, true).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(doc.kernel().calls.borrow()["cut"], before);
}

#[test]
fn refuses_a_board_that_is_not_flattened() {
    let (mut doc, bend, flatten) = flattened();
    add_ok(&mut doc, bend_again("F1.b0", flatten));
    let uid = add(&mut doc, bend_again("F1.b0", flatten));
    assert_eq!(error(&doc, uid), "Body1 is not flattened by FlattenBoard1");
    // What it undoes is a Flatten Board.
    let refused = doc
        .add_feature(&def(bend_again("F1.b0", bend)), None)
        .unwrap_err();
    let expected = format!("BendBoard1 ({bend}) is not a Flatten Board feature");
    assert!(refused.to_string().contains(&expected), "{refused}");
}

#[test]
fn refuses_another_flatten_board() {
    // An earlier one of the board, and one of a copy.
    let (mut doc, _, first) = flattened();
    add_ok(&mut doc, bend_again("F1.b0", first));
    let copy = add_ok(&mut doc, translate("F1.b0", 40, true));
    let second = add_ok(&mut doc, flatten_board("F1.b0"));
    let copied = add_ok(&mut doc, flatten_board(&format!("{copy}.b0")));
    for (flatten, name) in [(first, "FlattenBoard1"), (copied, "FlattenBoard3")] {
        let uid = add(&mut doc, bend_again("F1.b0", flatten));
        assert_eq!(
            error(&doc, uid),
            format!("Body1 is not flattened by {name}")
        );
        doc.set_suppressed(uid, true).unwrap();
    }
    add_ok(&mut doc, bend_again("F1.b0", second));
}

#[test]
fn a_piece_or_an_image_of_the_flat_board_does_not_bend_again() {
    for make in [
        json!({"type": "split_body", "bodies": ["F1.b0"], "tool": "xz", "offset": 50}),
        mirror(false),
    ] {
        let (mut doc, _, flatten) = flattened();
        let made = add_ok(&mut doc, make);
        let uid = add(&mut doc, bend_again(&format!("{made}.b0"), flatten));
        assert_eq!(error(&doc, uid), "Body2 is not flattened by FlattenBoard1");
    }
}

#[test]
fn refuses_a_board_changed_as_a_whole() {
    for change in [scale(2), mirror(true)] {
        let (mut doc, _, flatten) = flattened();
        add_ok(&mut doc, change);
        let uid = add(&mut doc, bend_again("F1.b0", flatten));
        assert_eq!(
            error(&doc, uid),
            "Body1 is no longer the board BendBoard1 bent"
        );
    }
}

#[test]
fn fails_with_its_flatten_board() {
    let (mut doc, bend, flatten) = flattened();
    let was_bent = doc.bend_board_pairs(flatten)[0].bent.clone();
    let uid = add_ok(&mut doc, bend_again("F1.b0", flatten));
    doc.set_suppressed(flatten, true).unwrap();
    assert_eq!(
        error(&doc, uid),
        "Bend Again needs FlattenBoard1, which is suppressed"
    );
    doc.set_suppressed(flatten, false).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    // Without the bend there is nothing to flatten.
    doc.set_suppressed(bend, true).unwrap();
    assert_eq!(
        error(&doc, uid),
        "Bend Again needs FlattenBoard1, which failed"
    );
    doc.set_suppressed(bend, false).unwrap();
    assert_eq!(shape(&doc, "F1.b0"), was_bent);
}

#[test]
fn follows_an_amount_edit_through_the_switches() {
    let (mut doc, bend, flatten) = flattened();
    let uid = add_ok(&mut doc, bend_again("F1.b0", flatten));
    let at_100 = shape(&doc, "F1.b0");
    let mut half = bend_board(FeatureUid(2));
    half["bends"][0]["amount"] = json!(50);
    doc.edit_feature(bend, &def(half)).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let at_50 = shape(&doc, "F1.b0");
    assert_ne!(at_50, at_100);
    assert_eq!(at_50, doc.bend_board_pairs(bend)[0].bent);
}

#[test]
fn refuses_wood_across_a_bend_by_the_names_of_both() {
    // The mock compares nothing: told apart by their boxes, every piece of
    // the board touches every part of what was added.
    let (mut doc, _, flatten) = flattened();
    add_ok(&mut doc, block("join"));
    let uid = add(&mut doc, bend_again("F1.b0", flatten));
    assert_eq!(
        error(&doc, uid),
        "Box2 joins wood across the bend of KerfCuts1: join it to one side of the bend"
    );
}

/// The two rows' hinges lie in the same places and turn alike.
fn same_row(a: &Row, b: &Row) {
    let near = |a: [f64; 3], b: [f64; 3]| {
        assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-6), "{a:?} {b:?}");
    };
    near(a.frame.origin, b.frame.origin);
    near(a.frame.x_axis, b.frame.x_axis);
    near(a.axis, b.axis);
    assert_eq!(a.hinges.len(), b.hinges.len());
    for (a, b) in a.hinges.iter().zip(&b.hinges) {
        near(a.pivot, b.pivot);
        assert!((a.turn - b.turn).abs() < 1e-9);
    }
}

fn row(doc: &Document<MockKernel>, uid: FeatureUid) -> Row {
    doc.bend_board_output(uid).unwrap().row.clone()
}

#[test]
fn a_bend_board_after_bend_again_bends_new_kerfs() {
    // All kerfs cut before the first bend.
    let mut expected = board();
    let kerfs = [kerf_cuts(100, 90), kerf_cuts(700, 30)].map(|def| add_ok(&mut expected, def));
    let bends = kerfs.map(|uid| add_ok(&mut expected, bend_board(uid)));
    // The second ones cut on the flattened board.
    let (mut doc, _, flatten) = flattened();
    let kerfs = add_ok(&mut doc, kerf_cuts(700, 30));
    doc.kernel().split.set(Some(0));
    add_ok(&mut doc, bend_again("F1.b0", flatten));
    doc.kernel().split.set(None);
    let uid = add_ok(&mut doc, bend_board(kerfs));
    same_row(&row(&doc, uid), &row(&expected, bends[1]));
    assert_eq!(doc.bend_board_pairs(uid).len(), 2);
}

#[test]
fn a_frame_is_carried_through_the_switches_and_moves() {
    // Kerfs cut before the first bend, on the flattened board, and on it
    // after a move, all at 700: where the board is in the end, they lie
    // where those of a board bent once and moved do.
    let mut expected = board();
    let kerfs = [kerf_cuts(100, 90), kerf_cuts(700, 30)].map(|def| add_ok(&mut expected, def));
    add_ok(&mut expected, bend_board(kerfs[0]));
    add_ok(&mut expected, translate("F1.b0", 45, false));
    let last = add_ok(&mut expected, bend_board(kerfs[1]));
    let expected = row(&expected, last);
    for cut in 0..2 {
        let mut doc = board();
        let first = add_ok(&mut doc, kerf_cuts(100, 90));
        let mut kerfs = None;
        let mut cut_at = |doc: &mut Document<MockKernel>, place: i32| {
            if place == cut {
                kerfs = Some(add_ok(doc, kerf_cuts(700, 30)));
            }
        };
        cut_at(&mut doc, 0);
        add_ok(&mut doc, bend_board(first));
        let flatten = add_ok(&mut doc, flatten_board("F1.b0"));
        cut_at(&mut doc, 1);
        add_ok(&mut doc, translate("F1.b0", 40, false));
        doc.kernel().split.set(Some(0));
        add_ok(&mut doc, bend_again("F1.b0", flatten));
        doc.kernel().split.set(None);
        add_ok(&mut doc, translate("F1.b0", 5, false));
        let uid = add_ok(&mut doc, bend_board(kerfs.unwrap()));
        same_row(&row(&doc, uid), &expected);
    }
}

#[test]
fn a_bend_board_on_a_flat_board_is_refused() {
    let (mut doc, _, flatten) = flattened();
    let kerfs = add_ok(&mut doc, kerf_cuts(700, 30));
    let bend = add(&mut doc, bend_board(kerfs));
    assert_eq!(
        error(&doc, bend),
        "Body1 is flattened by FlattenBoard1: bend it again first"
    );
    doc.set_suppressed(bend, true).unwrap();
    doc.kernel().split.set(Some(0));
    add_ok(&mut doc, bend_again("F1.b0", flatten));
}
