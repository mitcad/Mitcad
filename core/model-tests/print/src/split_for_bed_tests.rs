// SPDX-License-Identifier: MIT
//! Split for the print bed (mitcad#2691, reference/solid-features.md "Split for the print
//! bed") with the mock kernel: a 400 × 120 × 20 mm shelf board on a
//! printer with a 220 × 220 mm bed split in two with pins, the pieces and
//! the pins named after the board and counted × 2 on a print plate; the
//! printer's bed followed when it changes; a board that fits staying
//! whole; cuts by the user with dovetails; the refusals in words; saved
//! and read back, undone and redone.

use serde_json::{Value, json};

use crate::print_files_tests::command;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

/// A mock kernel that splits by planes, keeps the bounds of what a cut
/// leaves, tells inside from outside by the bounds and takes shapes of
/// one size for copies.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.split_bounds.set(true);
    kernel.cuts_keep_bounds.set(true);
    kernel.copies_by_bounds.set(true);
    kernel.copies_by_size.set(true);
    kernel
}

/// A query's answer.
fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A design on a printer with a `bed` × `bed` mm bed, 250 mm high, and a
/// board of `length` × 120 × `thickness` mm named Shelf.
fn board(bed: f64, length: f64, thickness: f64) -> (Document<MockKernel>, BodyUid) {
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!([
            {"cmd": "create_print_profile", "kind": "printer", "name": "Small",
             "values": {"bed_shape": [[0, 0], [bed, 0], [bed, bed], [0, bed]],
                        "max_print_height": 250}},
            {"cmd": "set_property", "owner": "C0", "set": "Print Printer", "key": "profile",
             "value": "small"},
        ]),
    );
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(length), &num(120.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(
            &extrude(sketch, &[&region], thickness, "new_body", &[]),
            None,
        )
        .unwrap()
        .uid;
    let body = BodyUid::new(uid, 0);
    doc.rename_body(body, "Shelf").unwrap();
    (doc, body)
}

/// Adds a Split for the print bed of `body` with the fields of `fields`.
fn split(doc: &mut Document<MockKernel>, body: BodyUid, fields: Value) -> FeatureUid {
    let mut definition = json!({"type": "split_for_bed", "body": body.to_string()});
    for (key, value) in fields.as_object().unwrap() {
        definition[key] = value.clone();
    }
    doc.add_feature(&def(definition), None).unwrap().uid
}

/// The bodies at the marker: uid, name and box.
fn bodies(doc: &Document<MockKernel>) -> Vec<(BodyUid, String, [f64; 3], [f64; 3])> {
    doc.bodies()
        .iter()
        .map(|b| {
            let bounds = doc.body_shape(b.uid).unwrap().bounds.unwrap();
            (b.uid, doc.body_name(b.uid), bounds.min, bounds.max)
        })
        .collect()
}

/// The shelf board split in two with two pins, the pieces and the pins
/// named after it and each counted × 2 on the plate.
#[test]
fn a_long_board_splits_in_two_with_pins_counted_on_a_plate() {
    let (mut doc, board) = board(220.0, 400.0, 20.0);
    let feature = split(&mut doc, board, json!({}));
    assert_eq!(doc.status(feature), Some(&FeatureStatus::Ok));
    let piece = |k: u32| BodyUid::new(feature, k);
    let found = bodies(&doc);
    let names: Vec<&str> = found.iter().map(|(_, n, _, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "Shelf piece 1",
            "Shelf piece 2",
            "Shelf pin 1",
            "Shelf pin 2"
        ]
    );
    assert_eq!(
        found.iter().map(|(u, _, _, _)| *u).collect::<Vec<_>>(),
        [piece(0), piece(1), piece(1000), piece(1001)]
    );
    // The pieces meet at the middle of the board.
    assert_eq!((found[0].2[0], found[0].3[0]), (0.0, 200.0));
    assert_eq!((found[1].2[0], found[1].3[0]), (200.0, 400.0));
    // The pins lie across the cut at the middle of the thickness, spread
    // along the cut face: 8 mm (0.4 of 20 mm) by 24 mm.
    let pin = &found[2];
    assert!((pin.2[0] - 188.0).abs() < 1e-9, "{pin:?}");
    assert!((pin.2[1] - 30.0).abs() < 1e-9, "{pin:?}");
    assert!((pin.2[2] - 10.0).abs() < 1e-9, "{pin:?}");
    assert!((found[3].2[1] - 90.0).abs() < 1e-9, "{:?}", found[3]);
    let infos = doc.infos(feature).to_vec();
    // In sentences, the room said to be the bed less the margin, no-break
    // spaces in the sizes (mitcad#2691).
    let pieces = "2 pieces, 200\u{a0}×\u{a0}120\u{a0}×\u{a0}20\u{a0}mm each, within \
                  210\u{a0}×\u{a0}210\u{a0}mm (the bed less the margin).";
    assert!(infos.contains(&pieces.to_owned()), "{infos:?}");
    let alike = "Pieces 1, 2 are alike: a print plate prints 2 copies of piece 1.";
    assert!(infos.contains(&alike.to_owned()), "{infos:?}");
    assert!(
        doc.warnings(feature).is_empty(),
        "{:?}",
        doc.warnings(feature)
    );
    // On a print plate the alike pieces and pins print as copies.
    command(&mut doc, json!({"cmd": "add_print_plate", "name": "Shelf"}));
    let plates = query(&doc, json!({"query": "print_plates"}));
    assert_eq!(plates["plates"][0]["pieces"], 4, "{plates}");
    assert_eq!(
        plates["unplaced"],
        json!([
            {"body": piece(0).to_string(), "name": "Shelf piece 1", "occurrence": "",
             "occurrence_name": "", "count": 2, "copies": [piece(1).to_string()]},
            {"body": piece(1000).to_string(), "name": "Shelf pin 1", "occurrence": "",
             "occurrence_name": "", "count": 2, "copies": [piece(1001).to_string()]},
        ])
    );
    // A piece put on the plate by itself keeps its item; its twin is no
    // longer counted with it.
    command(
        &mut doc,
        json!({"cmd": "place_on_plate", "plate": "Shelf",
               "items": [{"body": piece(0).to_string()}]}),
    );
    let plates = query(&doc, json!({"query": "print_plates"}));
    assert_eq!(plates["plates"][0]["pieces"], 4, "{plates}");
    let unplaced = plates["unplaced"].as_array().unwrap();
    assert_eq!(unplaced.len(), 2, "{plates}");
    assert_eq!(unplaced[0]["body"], piece(1).to_string());
    assert!(unplaced[0].get("count").is_none(), "{plates}");
    // Undone, the board is whole; redone, split again.
    doc.undo();
    doc.undo();
    doc.undo();
    assert_eq!(
        bodies(&doc)
            .iter()
            .map(|(u, _, _, _)| *u)
            .collect::<Vec<_>>(),
        [board]
    );
    doc.redo();
    assert_eq!(bodies(&doc).len(), 4);
}

/// The printer's bed is read as a parameter is: a larger bed leaves the
/// board whole, saved and read back the split stays.
#[test]
fn the_printer_s_bed_is_followed_and_kept_in_the_file() {
    let (mut doc, board) = board(220.0, 400.0, 20.0);
    let feature = split(&mut doc, board, json!({"margin": 10}));
    assert_eq!(bodies(&doc).len(), 4);
    let saved = doc.to_json();
    assert!(saved.contains("\"split_for_bed\""), "{saved}");
    // A design read from its file is evaluated by its first recompute.
    let mut reopened = Document::from_json(&saved, kernel()).unwrap();
    command(&mut reopened, json!({"cmd": "recompute"}));
    let names: Vec<String> = bodies(&reopened).into_iter().map(|b| b.1).collect();
    assert_eq!(
        names,
        [
            "Shelf piece 1",
            "Shelf piece 2",
            "Shelf pin 1",
            "Shelf pin 2"
        ]
    );
    command(
        &mut doc,
        json!({"cmd": "edit_print_profile", "id": "small",
               "values": {"bed_shape": [[0, 0], [450, 0], [450, 450], [0, 450]]}}),
    );
    assert_eq!(
        bodies(&doc)
            .iter()
            .map(|(u, _, _, _)| *u)
            .collect::<Vec<_>>(),
        [board]
    );
    assert!(
        doc.infos(feature)
            .contains(&"The body fits the bed as it is: nothing to split.".to_owned()),
        "{:?}",
        doc.infos(feature)
    );
}

/// A bed given in the feature's fields, turned: a 300 mm board fits a
/// 310 × 210 mm room turned, and stays whole.
#[test]
fn a_board_that_fits_turned_stays_whole() {
    let (mut doc, board) = board(220.0, 300.0, 20.0);
    let feature = split(
        &mut doc,
        board,
        json!({"bed_x": 220, "bed_y": 320, "margin": 5}),
    );
    assert_eq!(doc.status(feature), Some(&FeatureStatus::Ok));
    assert_eq!(bodies(&doc).len(), 1);
    assert_eq!(
        doc.infos(feature),
        ["The body fits the bed as it is: nothing to split."]
    );
}

/// Cuts by the user, a piece still too long warned, joined by dovetails
/// (no parts of their own).
#[test]
fn cuts_by_the_user_join_with_dovetails() {
    let (mut doc, board) = board(220.0, 400.0, 20.0);
    let feature = split(
        &mut doc,
        board,
        json!({"cuts": {"x": [150]}, "connector": "dovetail"}),
    );
    assert_eq!(doc.status(feature), Some(&FeatureStatus::Ok));
    let found = bodies(&doc);
    let names: Vec<&str> = found.iter().map(|(_, n, _, _)| n.as_str()).collect();
    assert_eq!(names, ["Shelf piece 1", "Shelf piece 2"]);
    let larger = "piece 2 is 250\u{a0}×\u{a0}120\u{a0}mm: larger than \
                  210\u{a0}×\u{a0}210\u{a0}mm, the bed less the margin";
    assert_eq!(doc.warnings(feature), [larger]);
    assert!(
        doc.kernel()
            .calls
            .borrow()
            .get("extrude")
            .copied()
            .unwrap_or(0)
            >= 4
    );
    let pieces = "2 pieces within 210\u{a0}×\u{a0}210\u{a0}mm (the bed less the margin).";
    assert!(
        doc.infos(feature).contains(&pieces.to_owned()),
        "{:?}",
        doc.infos(feature)
    );
}

/// What cannot be split is said in words.
#[test]
fn refusals_say_why() {
    let (mut doc, board) = board(220.0, 400.0, 20.0);
    let refused = |doc: &mut Document<MockKernel>, fields: Value| -> String {
        let mut definition = json!({"type": "split_for_bed", "body": board.to_string()});
        for (key, value) in fields.as_object().unwrap() {
            definition[key] = value.clone();
        }
        doc.add_feature(&def(definition), None)
            .unwrap_err()
            .to_string()
    };
    let error = refused(&mut doc, json!({"bed_x": 220}));
    assert!(
        error.contains("give the bed's size along both X and Y, or neither"),
        "{error}"
    );
    let error = refused(&mut doc, json!({"count": 2.5}));
    assert!(error.contains("a whole number from 1 to 20"), "{error}");
    let error = refused(&mut doc, json!({"clearance": -0.1}));
    assert!(
        error.contains("the clearance must not be negative"),
        "{error}"
    );
    // Failures of the evaluation, in words.
    let failed = |doc: &mut Document<MockKernel>, fields: Value| -> String {
        let feature = split(doc, board, fields);
        let status = doc.status(feature).cloned();
        doc.undo();
        match status {
            Some(FeatureStatus::Failed(message)) => message.to_string(),
            other => panic!("{other:?}"),
        }
    };
    let error = failed(&mut doc, json!({"cuts": {"x": [450]}}));
    assert!(
        error.contains("a cut along X at 450 mm lies outside the body: it is 400 mm long along X"),
        "{error}"
    );
    let error = failed(&mut doc, json!({"bed_x": 20, "bed_y": 220, "margin": 10}));
    assert!(
        error.contains("the bed is 20 mm wide along X: no larger than twice the margin of 10 mm"),
        "{error}"
    );
    let error = failed(&mut doc, json!({"length": 500}));
    assert!(
        error.contains("pins 500 mm long reach through piece 1, 200 mm long along X"),
        "{error}"
    );
    // A thin board has no room for pins of the default size.
    let (mut thin, plate) = board_of(4.0);
    let feature = split(&mut thin, plate, json!({}));
    match thin.status(feature) {
        Some(FeatureStatus::Failed(message)) => assert!(
            message.to_string().contains(
                "the cut face is 4 mm thick: too thin for pins, which need 5 mm; choose \
                 Dovetail or None, or give the pins' size"
            ),
            "{message:?}"
        ),
        other => panic!("{other:?}"),
    }
    // With no connectors a thin board splits plainly.
    let plain = split(&mut thin, plate, json!({"connector": "none"}));
    assert_eq!(thin.status(plain), Some(&FeatureStatus::Ok));
}

/// A 400 × 120 board `thickness` thick on a 220 mm printer.
fn board_of(thickness: f64) -> (Document<MockKernel>, BodyUid) {
    board(220.0, 400.0, thickness)
}

// ---------------------------------------------------------------------------
// By Plane (mitcad#3779, GitHub mitcad/Mitcad#1182): a body that fits the
// bed cut at a plane the user chooses, a connector at each point.

/// A fixed plane through x = `at` facing +X.
fn plane_at(at: f64) -> Value {
    json!({"origin": [at, 0, 0], "normal": [1, 0, 0]})
}

/// Fixed points.
fn points(at: &[[f64; 3]]) -> Value {
    Value::Array(at.iter().map(|p| json!({"point": p})).collect())
}

/// A 200 mm board that fits the 220 mm bed cut in two at x = 100: both
/// pieces kept, a pin at each point (one picked 3 mm off the plane, laid
/// onto it), the bed not read; a point moved and Flip turn the pins with
/// the edit; saved and read back the same.
#[test]
fn a_board_that_fits_is_cut_at_a_plane_with_a_pin_at_each_point() {
    let (mut doc, board) = board(220.0, 200.0, 20.0);
    let fields = |at: &[[f64; 3]], flip: bool| json!({"plane": plane_at(100.0), "points": points(at), "flip": flip});
    let feature = split(
        &mut doc,
        board,
        fields(&[[100.0, 30.0, 10.0], [103.0, 90.0, 10.0]], false),
    );
    assert_eq!(doc.status(feature), Some(&FeatureStatus::Ok));
    let found = bodies(&doc);
    let names: Vec<&str> = found.iter().map(|(_, n, _, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "Shelf piece 1",
            "Shelf piece 2",
            "Shelf pin 1",
            "Shelf pin 2"
        ]
    );
    // Piece 1 behind the plane along its normal, piece 2 in front.
    assert_eq!((found[0].2[0], found[0].3[0]), (0.0, 100.0));
    assert_eq!((found[1].2[0], found[1].3[0]), (100.0, 200.0));
    // 5 mm pins 15 mm long, half in each piece, at the points on the plane.
    assert_eq!(found[2].2, [92.5, 30.0, 10.0]);
    assert_eq!(found[3].2, [92.5, 90.0, 10.0]);
    let infos = doc.infos(feature).to_vec();
    assert!(
        infos.contains(&"2 pieces cut at the plane, joined by 2 pins.".to_owned()),
        "{infos:?}"
    );
    // The bed is not read: nothing said about it.
    assert!(infos.iter().all(|i| !i.contains("bed")), "{infos:?}");
    assert!(
        doc.warnings(feature).is_empty(),
        "{:?}",
        doc.warnings(feature)
    );
    // Saved and read back: the same pieces.
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, kernel()).unwrap();
    command(&mut reopened, json!({"cmd": "recompute"}));
    assert_eq!(bodies(&reopened).len(), 4);
    // The first point moved: its pin follows.
    let mut definition = json!({"type": "split_for_bed", "body": board.to_string()});
    for (key, value) in fields(&[[100.0, 60.0, 10.0], [100.0, 90.0, 10.0]], false)
        .as_object()
        .unwrap()
    {
        definition[key] = value.clone();
    }
    doc.edit_feature(feature, &def(definition.clone())).unwrap();
    assert_eq!(bodies(&doc)[2].2, [92.5, 60.0, 10.0]);
    // Flipped: the pieces counted from the other side, the pins along -X.
    definition["flip"] = json!(true);
    doc.edit_feature(feature, &def(definition)).unwrap();
    let found = bodies(&doc);
    assert_eq!((found[0].2[0], found[0].3[0]), (100.0, 200.0));
    assert_eq!((found[1].2[0], found[1].3[0]), (0.0, 100.0));
    assert_eq!(found[2].2, [107.5, 60.0, 10.0]);
}

/// A point off the face the pieces share is left out, not moved, and its
/// warning marks it where it was put.
#[test]
fn a_point_off_the_cut_face_is_marked_not_moved() {
    let (mut doc, board) = board(220.0, 200.0, 20.0);
    let feature = split(
        &mut doc,
        board,
        json!({"plane": plane_at(100.0),
               "points": points(&[[100.0, 30.0, 10.0], [100.0, 118.0, 10.0]])}),
    );
    assert_eq!(doc.status(feature), Some(&FeatureStatus::Ok));
    let warning = "connector 2 has too little material around it on one side of the plane, so \
                   it is left out: move its point within the cut face or make the connectors \
                   smaller";
    assert_eq!(doc.warnings(feature), [warning]);
    assert_eq!(
        serde_json::to_value(doc.warning_places(feature)).unwrap(),
        json!([[warning, [{"kind": "point", "at": [100.0, 118.0, 10.0]}]]])
    );
    // One pin, at the first point.
    let found = bodies(&doc);
    assert_eq!(found.len(), 3);
    assert_eq!(found[2].2, [92.5, 30.0, 10.0]);
    assert!(
        doc.infos(feature)
            .contains(&"2 pieces cut at the plane, joined by 1 pin.".to_owned()),
        "{:?}",
        doc.infos(feature)
    );
}

/// A dovetail at a point, flipped: the tenon grows from the piece behind
/// along the flipped normal; without points the pieces are only cut.
#[test]
fn a_dovetail_at_a_point_and_a_plain_cut() {
    let (mut doc, board) = board(220.0, 200.0, 20.0);
    let feature = split(
        &mut doc,
        board,
        json!({"plane": plane_at(100.0), "points": points(&[[100.0, 60.0, 10.0]]),
               "connector": "dovetail", "flip": true}),
    );
    assert_eq!(doc.status(feature), Some(&FeatureStatus::Ok));
    let found = bodies(&doc);
    assert_eq!(found.len(), 2);
    // Flipped, piece 1 is the one in front of the plane's normal (up to
    // x = 200), its tenon reaching past the plane into piece 2 (the mock
    // joins by the bounds, so its box takes in the other side); piece 2,
    // behind, keeps its box under the socket's cut.
    assert_eq!(found[0].3[0], 200.0);
    assert!(found[0].2[0] < 100.0, "{:?}", found[0]);
    assert_eq!((found[1].2[0], found[1].3[0]), (0.0, 100.0));
    assert!(
        doc.infos(feature)
            .contains(&"2 pieces cut at the plane, joined by 1 dovetail.".to_owned()),
        "{:?}",
        doc.infos(feature)
    );
    assert!(
        doc.kernel()
            .calls
            .borrow()
            .get("extrude")
            .copied()
            .unwrap_or(0)
            >= 2
    );
    doc.undo();
    let plain = split(&mut doc, board, json!({"plane": plane_at(100.0)}));
    assert_eq!(doc.status(plain), Some(&FeatureStatus::Ok));
    assert_eq!(bodies(&doc).len(), 2);
    assert!(
        doc.infos(plain).contains(
            &"2 pieces cut at the plane, not joined: pick points on the plane for the \
              connectors."
                .to_owned()
        ),
        "{:?}",
        doc.infos(plain)
    );
}

/// What a cut at a plane refuses, in words.
#[test]
fn a_cut_at_a_plane_refuses_in_words() {
    let (mut doc, board) = board(220.0, 200.0, 20.0);
    let refused = |doc: &mut Document<MockKernel>, fields: Value| -> String {
        let mut definition = json!({"type": "split_for_bed", "body": board.to_string()});
        for (key, value) in fields.as_object().unwrap() {
            definition[key] = value.clone();
        }
        doc.add_feature(&def(definition), None)
            .unwrap_err()
            .to_string()
    };
    let error = refused(&mut doc, json!({"points": points(&[[100.0, 60.0, 10.0]])}));
    assert!(
        error.contains("connector points and Flip belong to a cut at a plane"),
        "{error}"
    );
    let error = refused(
        &mut doc,
        json!({"plane": plane_at(100.0), "cuts": {"x": [50]}}),
    );
    assert!(
        error.contains("give either a splitting plane or cut positions, not both"),
        "{error}"
    );
    let error = refused(&mut doc, json!({"plane": plane_at(100.0), "count": 2}));
    assert!(error.contains("leave out their count"), "{error}");
    // A plane beside the body.
    let missed = split(&mut doc, board, json!({"plane": plane_at(500.0)}));
    match doc.status(missed) {
        Some(FeatureStatus::Failed(message)) => assert!(
            message
                .to_string()
                .contains("the splitting plane does not cross the body"),
            "{message:?}"
        ),
        other => panic!("{other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Print orientation (mitcad#2942): the body laid by it before the cuts, the
// pieces and pins taking it as a direction.

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// A body's `print_orientation` in the `bodies` query, or null.
fn orientation_of(doc: &Document<MockKernel>, uid: BodyUid) -> Value {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == uid.to_string())
        .and_then(|b| b.get("print_orientation").cloned())
        .unwrap_or(Value::Null)
}

/// The board laid by its print orientation (mitcad#2942): a 200 × 120 ×
/// 20 mm board fits a bed 150 mm high as the design has it, and stays
/// whole; standing on its end (down −X) it is 200 mm high, so it is cut
/// across its length into two pieces 100 mm high with pins along X. The
/// pieces and the pins take its direction down, by which a print plate
/// lays them; undone, the board lies flat and whole again.
#[test]
fn a_board_standing_on_its_end_splits_by_the_bed_s_height() {
    let (mut doc, board) = board(220.0, 200.0, 20.0);
    let feature = split(&mut doc, board, json!({"bed_z": 150}));
    assert_eq!(doc.status(feature), Some(&FeatureStatus::Ok));
    assert_eq!(bodies(&doc).len(), 1);
    assert_eq!(
        doc.infos(feature),
        ["The body fits the bed as it is: nothing to split."]
    );
    // The orientation evaluates the split again.
    command(
        &mut doc,
        json!({"cmd": "set_print_orientation", "uid": board.to_string(), "down": [-1, 0, 0]}),
    );
    assert_eq!(doc.status(feature), Some(&FeatureStatus::Ok));
    let found = bodies(&doc);
    let names: Vec<&str> = found.iter().map(|(_, n, _, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "Shelf piece 1",
            "Shelf piece 2",
            "Shelf pin 1",
            "Shelf pin 2"
        ]
    );
    // The pieces are cut across the board's length at its middle, as it
    // stands: back in the board's place in the design.
    let (first, second) = (&found[0], &found[1]);
    assert!(
        near(first.2[0], 0.0) && near(first.3[0], 100.0),
        "{first:?}"
    );
    assert!(
        near(second.2[0], 100.0) && near(second.3[0], 200.0),
        "{second:?}"
    );
    for piece in [first, second] {
        assert!(
            near(piece.2[1], 0.0) && near(piece.3[1], 120.0),
            "{piece:?}"
        );
        assert!(near(piece.2[2], 0.0) && near(piece.3[2], 20.0), "{piece:?}");
    }
    // The pins lie along X across the cut, 24 mm long (3 times 8 mm, 0.4
    // of 20 mm), through the middle of the thickness, spread along the
    // 120 mm side.
    let within = |low: f64, at: f64, high: f64| low <= at + 1e-6 && at <= high + 1e-6;
    for (pin, y) in [(&found[2], 30.0), (&found[3], 90.0)] {
        assert!(near(pin.2[0], 88.0) && near(pin.3[0], 112.0), "{pin:?}");
        assert!(within(pin.2[1], y, pin.3[1]), "{pin:?}");
        assert!(within(pin.2[2], 10.0, pin.3[2]), "{pin:?}");
    }
    let infos = doc.infos(feature).to_vec();
    let pieces = "2 pieces, 20\u{a0}×\u{a0}120\u{a0}×\u{a0}100\u{a0}mm each, within \
                  210\u{a0}×\u{a0}210\u{a0}mm (the bed less the margin).";
    assert!(infos.contains(&pieces.to_owned()), "{infos:?}");
    let laid = "Split as the body lies on the bed by its print orientation.";
    assert!(infos.contains(&laid.to_owned()), "{infos:?}");
    assert!(
        doc.warnings(feature).is_empty(),
        "{:?}",
        doc.warnings(feature)
    );
    // Each piece and pin takes the board's direction down.
    for (uid, _, _, _) in &found {
        assert_eq!(
            orientation_of(&doc, *uid),
            json!({"down": [-1.0, 0.0, 0.0]}),
            "{uid}"
        );
        let bed = doc.print_bed_down(*uid).unwrap().unwrap();
        assert_eq!(bed.down, [-1.0, 0.0, 0.0]);
    }
    // A print plate lays a piece so: its −X turned straight down.
    command(&mut doc, json!({"cmd": "add_print_plate", "name": "Shelf"}));
    let piece = BodyUid::new(feature, 0);
    command(
        &mut doc,
        json!({"cmd": "place_on_plate", "plate": "Shelf",
               "items": [{"body": piece.to_string()}]}),
    );
    let layout = query(&doc, json!({"query": "plate_layout", "plate": "Shelf"}));
    let placed = layout["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["body"] == piece.to_string())
        .unwrap_or_else(|| panic!("{layout}"));
    let rows = &placed["transforms"][0];
    let down: [f64; 3] = std::array::from_fn(|r| -rows[r][0].as_f64().unwrap());
    assert!(
        near(down[0], 0.0) && near(down[1], 0.0) && near(down[2], -1.0),
        "{layout}"
    );
    // A piece's own orientation replaces its board's.
    command(
        &mut doc,
        json!({"cmd": "set_print_orientation", "uid": piece.to_string(), "down": [0, 0, -1]}),
    );
    assert_eq!(
        orientation_of(&doc, piece),
        json!({"down": [0.0, 0.0, -1.0]})
    );
    assert_eq!(
        orientation_of(&doc, BodyUid::new(feature, 1)),
        json!({"down": [-1.0, 0.0, 0.0]})
    );
    // Undone back to before the orientation, the board is whole.
    doc.undo();
    doc.undo();
    doc.undo();
    doc.undo();
    assert_eq!(
        bodies(&doc)
            .iter()
            .map(|(u, _, _, _)| *u)
            .collect::<Vec<_>>(),
        [board]
    );
    assert_eq!(orientation_of(&doc, board), Value::Null);
}

/// A board whose print bed face is its top (mitcad#2942): split upside
/// down, the pieces take the face's outward normal (+Z) as their
/// direction down; a board without an orientation splits as before, its
/// pieces with none.
#[test]
fn the_pieces_of_a_board_on_its_top_face_take_its_direction() {
    let (mut doc, board) = board(220.0, 400.0, 20.0);
    let top = doc
        .body_shape(board)
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .find(|f| f.contains(":end("))
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_print_orientation", "uid": board.to_string(), "face": top}),
    );
    let feature = split(&mut doc, board, json!({}));
    assert_eq!(doc.status(feature), Some(&FeatureStatus::Ok));
    let found = bodies(&doc);
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(near(found[0].2[0], 0.0) && near(found[0].3[0], 200.0));
    assert!(near(found[1].2[0], 200.0) && near(found[1].3[0], 400.0));
    for (uid, _, _, _) in &found {
        assert_eq!(
            orientation_of(&doc, *uid),
            json!({"down": [0.0, 0.0, 1.0]}),
            "{uid}"
        );
    }
    // Without an orientation: the same cuts, the pieces with none.
    let (mut plain, flat) = board_of(20.0);
    let feature = split(&mut plain, flat, json!({}));
    let found = bodies(&plain);
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(near(found[0].3[0], 200.0));
    for (uid, _, _, _) in &found {
        assert_eq!(orientation_of(&plain, *uid), Value::Null, "{uid}");
    }
    assert!(
        !plain
            .infos(feature)
            .iter()
            .any(|i| i.contains("print orientation")),
        "{:?}",
        plain.infos(feature)
    );
}

/// A cut at a plane (mitcad#3779) is where the user says in the design:
/// the body is not laid by its orientation for it, but the pieces and the
/// pins still take the body's direction down (mitcad#2942).
#[test]
fn the_pieces_of_a_cut_at_a_plane_take_the_body_s_direction() {
    let (mut doc, board) = board(220.0, 200.0, 20.0);
    command(
        &mut doc,
        json!({"cmd": "set_print_orientation", "uid": board.to_string(), "down": [0, -1, 0]}),
    );
    let feature = split(
        &mut doc,
        board,
        json!({"plane": plane_at(100.0), "points": points(&[[100.0, 60.0, 10.0]])}),
    );
    assert_eq!(doc.status(feature), Some(&FeatureStatus::Ok));
    let found = bodies(&doc);
    assert_eq!(found.len(), 3, "{found:?}");
    // Cut at x = 100 in the design, as without an orientation.
    assert!(near(found[0].2[0], 0.0) && near(found[0].3[0], 100.0));
    assert!(near(found[1].2[0], 100.0) && near(found[1].3[0], 200.0));
    for (uid, _, _, _) in &found {
        assert_eq!(
            orientation_of(&doc, *uid),
            json!({"down": [0.0, -1.0, 0.0]}),
            "{uid}"
        );
    }
    assert!(
        !doc.infos(feature)
            .iter()
            .any(|i| i.contains("print orientation")),
        "{:?}",
        doc.infos(feature)
    );
}
