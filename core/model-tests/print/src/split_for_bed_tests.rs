// SPDX-License-Identifier: MIT
//! Split for the print bed (mitcad#2691, commands.md "Split for the print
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
