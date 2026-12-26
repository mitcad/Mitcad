// SPDX-License-Identifier: MIT
//! Table Pattern rows that leave out some of the copied features
//! (mitcad#2691, `docs/table-patterns.md`, "Rows that leave features
//! out"), with the mock kernel: a tray whose compartments each get a
//! pocket, and a scoop only where the table's Scoop column says so. The
//! scoop's suppression follows `not(Has_scoop)`, and the column Scoop sets
//! the boolean parameter Has_scoop for each row.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::tables::{Table, TableCell};
use mitcad_model::test_support::{def, extrude, num, side};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::{Document, FeatureStatus, Instance, ValueInput};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

pub(crate) fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

pub(crate) fn command(doc: &mut Document<MockKernel>, command: Value) {
    doc.command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
}

fn named(name: &str) -> ValueInput {
    ValueInput::Name(name.to_owned())
}

fn faces(doc: &Document<MockKernel>) -> Vec<FaceName> {
    let uid: BodyUid = "F2.b0".parse().unwrap();
    doc.body_shape(uid).expect("the tray").faces.clone()
}

/// The copy of `face` that row `row` of the pattern makes.
pub(crate) fn copy(pattern: FeatureUid, row: u32, face: FaceName) -> FaceName {
    Instance {
        feature: pattern,
        index: row,
        cell: None,
    }
    .face(face)
}

/// The table Compartments: places and sizes in mm, and `Scoop` in a
/// column of `scoop_unit` (`""` for 0 and 1, `"Text"` for true and false).
pub(crate) fn compartments(scoop_unit: &str, rows: Value) -> Table {
    serde_json::from_value(json!({
        "name": "Compartments",
        "columns": [
            {"name": "X", "unit": "mm"}, {"name": "Y", "unit": "mm"},
            {"name": "W", "unit": "mm"}, {"name": "H", "unit": "mm"},
            {"name": "Scoop", "unit": scoop_unit}],
        "rows": rows,
    }))
    .unwrap()
}

/// Three compartments, the second without a scoop.
pub(crate) fn three() -> Value {
    json!([
        [100, 50, 60, 40, 1],
        [200, 50, 40, 40, 0],
        [150, 130, 80, 30, 1]
    ])
}

/// A compartment tray: a 300 x 200 x 30 mm tray (Sketch1 F1, Extrude1 F2
/// into F2.b0); the parameters Pocket_W = 60, Pocket_H = 40 and the
/// boolean Has_scoop = 1; a Pocket_W x Pocket_H pocket from the origin
/// (Sketch2 F3, cut 10 mm by Extrude2 F4); a 10 x 10 scoop at (5, 5)
/// (Sketch3 F5, cut 15 mm by Extrude3 F6) suppressed when
/// `not(Has_scoop)`; the table Compartments and TablePattern1 (F7) of the
/// pocket and the scoop over its rows. Returns the scoop and the pattern.
pub(crate) fn tray(table: Table) -> (Document<MockKernel>, FeatureUid, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(300.0), &num(200.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 30.0, "new_body", &[]), None)
        .unwrap();
    doc.add_parameter("Pocket_W", 60.0, "").unwrap();
    doc.add_parameter("Pocket_H", 40.0, "").unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Has_scoop", "expression": "1", "unit": "",
               "type": "boolean"}),
    );
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &named("Pocket_W"), &named("Pocket_H"))
        .unwrap()
        .region;
    let pocket = doc
        .add_feature(&extrude(sketch, &[&region], 10.0, "cut", &[]), None)
        .unwrap()
        .uid;
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [5.0, 5.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let scoop = doc
        .add_feature(&extrude(sketch, &[&region], 15.0, "cut", &[]), None)
        .unwrap()
        .uid;
    doc.bind_suppressed(scoop, "not(Has_scoop)").unwrap();
    doc.set_table(table).unwrap();
    let pattern = add(
        &mut doc,
        json!({"type": "table_pattern",
               "objects": {"type": "features", "features": [pocket, scoop]},
               "table": "Compartments", "placement": {"x": "X", "y": "Y"},
               "variables": {"W": "Pocket_W", "H": "Pocket_H", "Scoop": "Has_scoop"}}),
    );
    (doc, scoop, pattern)
}

/// The rows whose copies have a scoop, of rows 1 to 3.
pub(crate) fn scooped(
    doc: &Document<MockKernel>,
    scoop: FeatureUid,
    pattern: FeatureUid,
) -> Vec<u32> {
    let wall = side(scoop, 1, 0);
    let tray = faces(doc);
    (1..=3)
        .filter(|row| tray.contains(&copy(pattern, *row, wall.clone())))
        .collect()
}

/// Every row's pocket is there (the pocket is Extrude2, F4).
pub(crate) fn assert_pockets(doc: &Document<MockKernel>, pattern: FeatureUid) {
    let pocket: FeatureUid = "F4".parse().unwrap();
    let wall = side(pocket, 1, 0);
    let tray = faces(doc);
    for row in 1..=3 {
        assert!(
            tray.contains(&copy(pattern, row, wall.clone())),
            "row {row}: {tray:?}"
        );
    }
}

/// Whether the pattern warns about row `row` with a message holding
/// `text`.
fn warns(doc: &Document<MockKernel>, pattern: FeatureUid, row: u32, text: &str) -> bool {
    let start = format!("row {row} ");
    doc.warnings(pattern)
        .iter()
        .any(|w| w.starts_with(&start) && w.contains(text))
}

fn assert_no_warnings(doc: &Document<MockKernel>, pattern: FeatureUid) {
    assert!(
        doc.warnings(pattern).is_empty(),
        "{:?}",
        doc.warnings(pattern)
    );
}

#[test]
fn a_row_whose_scoop_column_is_0_has_no_scoop() {
    let (mut doc, scoop, pattern) = tray(compartments("", three()));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert_no_warnings(&doc, pattern);
    assert_pockets(&doc, pattern);
    // Two scoops, the second row none.
    assert_eq!(scooped(&doc, scoop, pattern), [1, 3]);
    // The original keeps the design's value: it has its scoop.
    assert_eq!(status(&doc, scoop), FeatureStatus::Ok);
    assert!(faces(&doc).contains(&side(scoop, 1, 0)));
    let params = doc.parameters();
    assert_eq!(params.value(params.find("Has_scoop").unwrap()), Some(1.0));

    // The second row's Scoop set to 1 adds its scoop; undo takes it away.
    let mut all = doc.table("Compartments").unwrap().clone();
    all.rows[1][4] = TableCell::Number(1.0);
    doc.set_table(all).unwrap();
    assert!(doc.stats().evaluated.contains(&pattern));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert_eq!(scooped(&doc, scoop, pattern), [1, 2, 3]);
    doc.undo();
    assert_eq!(scooped(&doc, scoop, pattern), [1, 3]);
    assert_pockets(&doc, pattern);
}

#[test]
fn the_original_keeps_the_design_s_value() {
    let (mut doc, scoop, pattern) = tray(compartments("", three()));
    // The design without a scoop: the original has none, the rows whose
    // Scoop is 1 still have theirs, built at their places.
    doc.set_parameter("Has_scoop", 0.0).unwrap();
    assert_eq!(status(&doc, scoop), FeatureStatus::Suppressed);
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert_no_warnings(&doc, pattern);
    assert!(!faces(&doc).contains(&side(scoop, 1, 0)));
    assert_eq!(scooped(&doc, scoop, pattern), [1, 3]);
    assert_pockets(&doc, pattern);

    // A condition changed to one the rows do not set: every copy follows
    // the design, which suppresses the scoop.
    doc.bind_suppressed(scoop, "Pocket_W < 1 m").unwrap();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(scooped(&doc, scoop, pattern).is_empty());
    doc.undo();
    assert_eq!(scooped(&doc, scoop, pattern), [1, 3]);

    // Suppressed outright (the condition cleared keeps the suppression it
    // gave): no copy has a scoop, and the pockets stay.
    doc.bind_suppressed(scoop, "").unwrap();
    assert_eq!(status(&doc, scoop), FeatureStatus::Suppressed);
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert_no_warnings(&doc, pattern);
    assert!(scooped(&doc, scoop, pattern).is_empty());
    assert_pockets(&doc, pattern);

    // Unsuppressed outright: every copy has one, whatever its row says.
    doc.set_suppressed(scoop, false).unwrap();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert_eq!(scooped(&doc, scoop, pattern), [1, 2, 3]);
}

#[test]
fn a_feature_on_a_left_out_copy_fails_and_the_others_keep_their_names() {
    let (mut doc, scoop, pattern) = tray(compartments("", three()));
    // A fillet on a corner of the third row's scoop.
    let corner = EdgeName::new(
        copy(pattern, 3, side(scoop, 1, 3)),
        copy(pattern, 3, side(scoop, 1, 0)),
    );
    let fillet = add(
        &mut doc,
        json!({"type": "fillet", "body": "F2.b0", "edges": [corner], "radius": 1}),
    );
    assert_eq!(status(&doc, fillet), FeatureStatus::Ok);
    let first_row = |doc: &Document<MockKernel>| {
        let prefix = format!("{pattern}:inst1(");
        let mut names: Vec<String> = faces(doc)
            .iter()
            .map(ToString::to_string)
            .filter(|f| f.starts_with(&prefix))
            .collect();
        names.sort();
        names
    };
    let before = first_row(&doc);
    assert!(!before.is_empty());

    // The third row without a scoop: the fillet's edge is gone, and it
    // says so; the first row's faces keep their names.
    let mut fewer = doc.table("Compartments").unwrap().clone();
    fewer.rows[2][4] = TableCell::Number(0.0);
    doc.set_table(fewer).unwrap();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert_eq!(scooped(&doc, scoop, pattern), [1]);
    let failed = status(&doc, fillet);
    assert!(matches!(failed, FeatureStatus::Failed(_)), "{failed:?}");
    assert_eq!(first_row(&doc), before);

    // Its scoop back: the fillet finds its edge again.
    doc.undo();
    assert_eq!(status(&doc, fillet), FeatureStatus::Ok);
}

#[test]
fn a_column_of_true_and_false_feeds_the_boolean() {
    let rows = json!([
        [100, 50, 60, 40, "true"],
        [200, 50, 40, 40, "False"],
        [150, 130, 80, 30, "TRUE"]
    ]);
    let (mut doc, scoop, pattern) = tray(compartments("Text", rows));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert_no_warnings(&doc, pattern);
    assert_eq!(scooped(&doc, scoop, pattern), [1, 3]);

    // A cell that is neither: that row makes no copy, and says why.
    let mut odd = doc.table("Compartments").unwrap().clone();
    odd.rows[1][4] = TableCell::Text("maybe".to_owned());
    doc.set_table(odd).unwrap();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let said = "its Scoop cell is maybe: Has_scoop is a boolean";
    let warnings = doc.warnings(pattern);
    assert!(warns(&doc, pattern, 2, said), "{warnings:?}");
    assert_eq!(scooped(&doc, scoop, pattern), [1, 3]);

    // A number column takes 0 and 1 only.
    let (mut doc, scoop, pattern) = tray(compartments("", three()));
    let mut two = doc.table("Compartments").unwrap().clone();
    two.rows[0][4] = TableCell::Number(2.0);
    doc.set_table(two).unwrap();
    let said = "its Scoop cell is 2: Has_scoop is a boolean";
    let warnings = doc.warnings(pattern);
    assert!(warns(&doc, pattern, 1, said), "{warnings:?}");
    assert_eq!(scooped(&doc, scoop, pattern), [3]);
}

#[test]
fn rows_that_leave_features_out_round_trip_through_the_file() {
    let (doc, scoop, pattern) = tray(compartments("", three()));
    let saved = doc.to_json();
    assert!(saved.contains("not(Has_scoop)"), "{saved}");
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.recompute();
    assert_eq!(status(&opened, pattern), FeatureStatus::Ok);
    assert_eq!(faces(&opened), faces(&doc));
    assert_eq!(scooped(&opened, scoop, pattern), [1, 3]);
    assert_eq!(opened.suppressed_when(scoop), Some("not(Has_scoop)"));
}
