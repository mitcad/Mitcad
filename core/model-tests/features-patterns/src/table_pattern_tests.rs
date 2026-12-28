// SPDX-License-Identifier: MIT
//! Table Pattern (mitcad#2691, `docs/table-patterns.md`) with the mock
//! kernel: a copy of features for each row of a design table, at the row's
//! place and built with the row's values. A tray with pockets of the sizes
//! a table gives, and blocks whose copies' boxes show each row's sizes.

use serde_json::{Value, json};

use mitcad_model::datum::Datum;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::BoundingBox;
use mitcad_model::tables::{Table, TableCell};
use mitcad_model::test_support::{def, extrude, num, side};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::{Document, FeatureStatus, Instance, ValueInput};

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn named(name: &str) -> ValueInput {
    ValueInput::Name(name.to_owned())
}

/// A table of places and sizes (`X`, `Y`, `W`, `H`, all in mm).
fn table(name: &str, rows: &[[f64; 4]]) -> Table {
    serde_json::from_value(json!({
        "name": name,
        "columns": [
            {"name": "X", "unit": "mm"}, {"name": "Y", "unit": "mm"},
            {"name": "W", "unit": "mm"}, {"name": "H", "unit": "mm"}],
        "rows": rows,
    }))
    .unwrap()
}

fn bounds(doc: &Document<MockKernel>, body: &str) -> BoundingBox {
    let uid: BodyUid = body.parse().unwrap();
    doc.body_shape(uid)
        .unwrap_or_else(|| panic!("no body {body}"))
        .bounds
        .expect("bounds")
}

fn assert_bounds(doc: &Document<MockKernel>, body: &str, min: [f64; 3], max: [f64; 3]) {
    let b = bounds(doc, body);
    let near = |a: [f64; 3], e: [f64; 3]| (0..3).all(|i| (a[i] - e[i]).abs() < 1e-6);
    assert!(
        near(b.min, min) && near(b.max, max),
        "{body}: {:?} .. {:?}, expected {min:?} .. {max:?}",
        b.min,
        b.max
    );
}

fn faces(doc: &Document<MockKernel>, body: &str) -> Vec<FaceName> {
    let uid: BodyUid = body.parse().unwrap();
    doc.body_shape(uid).expect("the body").faces.clone()
}

/// The copy of `face` that row `row` of the pattern makes.
fn copy(pattern: FeatureUid, row: u32, face: FaceName) -> FaceName {
    Instance {
        feature: pattern,
        index: row,
        cell: None,
    }
    .face(face)
}

/// A design of blocks: the parameters Block_W = 20 and Block_H = 10,
/// Sketch1 (F1) with a Block_W x Block_H rectangle from the origin, raised
/// 5 mm into Body1 (F2.b0) by Extrude1 (F2), and the table Blocks.
fn blocks(rows: &[[f64; 4]]) -> (Document<MockKernel>, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("Block_W", 20.0, "").unwrap();
    doc.add_parameter("Block_H", 10.0, "").unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &named("Block_W"), &named("Block_H"))
        .unwrap()
        .region;
    let block = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    doc.set_table(table("Blocks", rows)).unwrap();
    (doc, block)
}

fn block_pattern(block: FeatureUid) -> Value {
    json!({"type": "table_pattern", "objects": {"type": "features", "features": [block]},
           "table": "Blocks", "placement": {"x": "X", "y": "Y"},
           "variables": {"W": "Block_W", "H": "Block_H"}})
}

#[test]
fn each_row_makes_a_copy_at_its_place_with_its_sizes() {
    let rows = [
        [100.0, 0.0, 30.0, 10.0],
        [200.0, 50.0, 40.0, 20.0],
        [0.0, 100.0, 50.0, 30.0],
    ];
    let (mut doc, block) = blocks(&rows);
    let pattern = add(&mut doc, block_pattern(block));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(
        doc.warnings(pattern).is_empty(),
        "{:?}",
        doc.warnings(pattern)
    );
    // The original keeps the design's sizes; each copy has its row's.
    assert_bounds(&doc, "F2.b0", [0.0, 0.0, 0.0], [20.0, 10.0, 5.0]);
    assert_bounds(&doc, "F3.b0", [100.0, 0.0, 0.0], [130.0, 10.0, 5.0]);
    assert_bounds(&doc, "F3.b1", [200.0, 50.0, 0.0], [240.0, 70.0, 5.0]);
    assert_bounds(&doc, "F3.b2", [0.0, 100.0, 0.0], [50.0, 130.0, 5.0]);
    // A row's copy's faces carry the row's number.
    let start = faces(&doc, "F3.b1");
    assert!(
        start
            .iter()
            .any(|f| f.to_string().starts_with("F3:inst2(F2:")),
        "{start:?}"
    );
    // The design's parameters are as they were.
    let params = doc.parameters();
    assert_eq!(params.value(params.find("Block_W").unwrap()), Some(20.0));

    // Changing one row's width changes only that copy; undo brings it back.
    let mut wider = rows;
    wider[1][2] = 45.0;
    doc.set_table(table("Blocks", &wider)).unwrap();
    assert!(doc.stats().evaluated.contains(&pattern));
    assert_bounds(&doc, "F3.b0", [100.0, 0.0, 0.0], [130.0, 10.0, 5.0]);
    assert_bounds(&doc, "F3.b1", [200.0, 50.0, 0.0], [245.0, 70.0, 5.0]);
    assert_bounds(&doc, "F3.b2", [0.0, 100.0, 0.0], [50.0, 130.0, 5.0]);
    doc.undo();
    assert_bounds(&doc, "F3.b1", [200.0, 50.0, 0.0], [240.0, 70.0, 5.0]);

    // A row more is a copy more.
    let mut more = rows.to_vec();
    more.push([300.0, 0.0, 10.0, 10.0]);
    doc.set_table(table("Blocks", &more)).unwrap();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert_bounds(&doc, "F3.b3", [300.0, 0.0, 0.0], [310.0, 10.0, 5.0]);

    // A suppressed row makes no copy.
    let mut suppressed = block_pattern(block);
    suppressed["suppressed_elements"] = json!([1]);
    doc.edit_feature(pattern, &def(suppressed)).unwrap();
    assert_bounds(&doc, "F3.b0", [200.0, 50.0, 0.0], [240.0, 70.0, 5.0]);
}

#[test]
fn rows_that_cannot_make_a_copy_say_so() {
    let (mut doc, block) = blocks(&[[100.0, 0.0, 30.0, 10.0], [200.0, 50.0, 40.0, 20.0]]);
    let mut blocks_table = doc.table("Blocks").unwrap().clone();
    blocks_table.rows[1][2] = TableCell::Empty;
    blocks_table.rows.push(vec![TableCell::Empty; 4]);
    doc.set_table(blocks_table).unwrap();
    let pattern = add(&mut doc, block_pattern(block));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let warnings = doc.warnings(pattern).to_vec();
    assert!(
        warnings
            .iter()
            .any(|w| w.starts_with("row 2") && w.contains("its W cell is empty")),
        "{warnings:?}"
    );
    assert!(
        warnings.iter().any(|w| w.starts_with("row 3 is empty")),
        "{warnings:?}"
    );
    // The first row's copy is made.
    assert_bounds(&doc, "F3.b0", [100.0, 0.0, 0.0], [130.0, 10.0, 5.0]);
    assert_eq!(doc.bodies().len(), 2);

    // A column that is not in the table fails the pattern.
    let mut wrong = block_pattern(block);
    wrong["placement"]["x"] = json!("Left");
    doc.edit_feature(pattern, &def(wrong)).unwrap();
    let failed = status(&doc, pattern);
    assert!(
        matches!(&failed, FeatureStatus::Failed(e) if e.to_string().contains("no column Left")),
        "{failed:?}"
    );
}

/// A 300 x 200 x 30 mm tray (F2.b0, from Sketch1 F1 and Extrude1 F2), the
/// parameters Pocket_W = 60 and Pocket_H = 40, Sketch2 (F3) with a
/// Pocket_W x Pocket_H rectangle from the origin cut 10 mm into the tray's
/// underside by Extrude2 (F4), the table Pockets and TablePattern1 (F5) of
/// the pocket over its rows.
fn tray(rows: &[[f64; 4]]) -> (Document<MockKernel>, FeatureUid, FeatureUid) {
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
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &named("Pocket_W"), &named("Pocket_H"))
        .unwrap()
        .region;
    let pocket = doc
        .add_feature(&extrude(sketch, &[&region], 10.0, "cut", &[]), None)
        .unwrap()
        .uid;
    doc.set_table(table("Pockets", rows)).unwrap();
    let pattern = add(
        &mut doc,
        json!({"type": "table_pattern", "objects": {"type": "features", "features": [pocket]},
               "table": "Pockets", "placement": {"x": "X", "y": "Y"},
               "variables": {"W": "Pocket_W", "H": "Pocket_H"}}),
    );
    (doc, pocket, pattern)
}

const POCKETS: [[f64; 4]; 3] = [
    [100.0, 50.0, 60.0, 40.0],
    [200.0, 50.0, 40.0, 40.0],
    [150.0, 130.0, 80.0, 30.0],
];

#[test]
fn a_tray_has_a_pocket_per_row_and_a_fillet_on_one_survives_edits_of_others() {
    let (mut doc, pocket, pattern) = tray(&POCKETS);
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(
        doc.warnings(pattern).is_empty(),
        "{:?}",
        doc.warnings(pattern)
    );
    let wall = side(pocket, 1, 0);
    let tray = faces(&doc, "F2.b0");
    for row in 1..=3 {
        assert!(
            tray.contains(&copy(pattern, row, wall.clone())),
            "row {row}: {tray:?}"
        );
    }
    assert!(!tray.contains(&copy(pattern, 4, wall.clone())));
    // The table and the parameters name their user.
    assert_eq!(doc.table_users("Pockets"), ["TablePattern1"]);

    // A fillet on a corner of the second row's pocket.
    let corner = EdgeName::new(
        copy(pattern, 2, side(pocket, 1, 3)),
        copy(pattern, 2, side(pocket, 1, 0)),
    );
    let fillet = add(
        &mut doc,
        json!({"type": "fillet", "body": "F2.b0", "edges": [corner], "radius": 1}),
    );
    assert_eq!(status(&doc, fillet), FeatureStatus::Ok);

    // Another row's width changes: the pattern is evaluated again and the
    // fillet stays.
    let mut narrower = POCKETS;
    narrower[2][2] = 70.0;
    doc.set_table(table("Pockets", &narrower)).unwrap();
    assert!(doc.stats().evaluated.contains(&pattern));
    assert_eq!(status(&doc, fillet), FeatureStatus::Ok);

    // A row more is a pocket more; the fillet stays.
    let mut more = narrower.to_vec();
    more.push([20.0, 140.0, 30.0, 30.0]);
    doc.set_table(table("Pockets", &more)).unwrap();
    assert!(faces(&doc, "F2.b0").contains(&copy(pattern, 4, wall.clone())));
    assert_eq!(status(&doc, fillet), FeatureStatus::Ok);

    // The table cannot be deleted while the pattern reads it.
    assert!(doc.delete_table("Pockets").is_err());

    // A column renamed: the pattern follows.
    doc.rename_table_column("Pockets", "W", "Width").unwrap();
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let file = saved["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "table_pattern")
        .expect("the pattern")
        .clone();
    assert_eq!(
        file["variables"],
        json!({"H": "Pocket_H", "Width": "Pocket_W"})
    );
    assert_eq!(file["placement"], json!({"x": "X", "y": "Y"}));
    assert_eq!(file["table"], json!("Pockets"));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert_eq!(status(&doc, fillet), FeatureStatus::Ok);
}

#[test]
fn a_table_pattern_round_trips_through_the_file() {
    let (doc, _, pattern) = tray(&POCKETS);
    let saved = doc.to_json();
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.recompute();
    assert_eq!(status(&opened, pattern), FeatureStatus::Ok);
    assert_eq!(faces(&opened, "F2.b0"), faces(&doc, "F2.b0"));
}

#[test]
fn an_empty_table_makes_no_copies_and_says_so() {
    let (mut doc, pocket, pattern) = tray(&POCKETS);
    doc.set_table(table("Pockets", &[])).unwrap();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let warnings = doc.warnings(pattern).to_vec();
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("table Pockets has no rows")),
        "{warnings:?}"
    );
    let wall = side(pocket, 1, 0);
    assert!(!faces(&doc, "F2.b0").contains(&copy(pattern, 1, wall)));
}

/// A 200 x 100 x 10 mm plate (Sketch1 F1, Extrude1 F2 into F2.b0) with a
/// hole of diameter Hole_D = 5 at (10, 10) on its top (Hole1 F3) and the
/// table Holes of cut-outs `X`, `Y`, `D`.
fn plate(rows: &[[f64; 3]]) -> (Document<MockKernel>, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(200.0), &num(100.0))
        .unwrap()
        .region;
    let plate = doc
        .add_feature(&extrude(sketch, &[&region], 10.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    doc.add_parameter("Hole_D", 5.0, "").unwrap();
    let top = FaceName::end(plate, region);
    let hole = add(
        &mut doc,
        json!({"type": "hole",
               "placement": {"type": "face", "body": "F2.b0", "face": top,
                             "points": [[10, 10, 10]]},
               "diameter": "Hole_D", "extent": {"type": "distance", "depth": 10}}),
    );
    let holes: Table = serde_json::from_value(json!({
        "name": "Holes",
        "columns": [
            {"name": "X", "unit": "mm"}, {"name": "Y", "unit": "mm"},
            {"name": "D", "unit": "mm"}],
        "rows": rows,
    }))
    .unwrap();
    doc.set_table(holes).unwrap();
    (doc, hole)
}

#[test]
fn holes_take_each_row_s_diameter() {
    let (mut doc, hole) = plate(&[[50.0, 20.0, 6.0], [100.0, 20.0, 8.0], [150.0, 20.0, 10.0]]);
    let pattern = add(
        &mut doc,
        json!({"type": "table_pattern", "objects": {"type": "features", "features": [hole]},
               "table": "Holes", "placement": {"x": "X", "y": "Y"},
               "variables": {"D": "Hole_D"}}),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(
        doc.warnings(pattern).is_empty(),
        "{:?}",
        doc.warnings(pattern)
    );
    // The original keeps Hole_D; each copy is drilled at its row's place
    // and D (the holes the kernel was asked for: the copies' tools are
    // built in place, so their names alone move).
    let drilled = |doc: &Document<MockKernel>, x: f64, diameter: &str| {
        doc.kernel().specs.borrow().iter().any(|spec| {
            spec.strip_prefix(&format!("hole {hole} at [(["))
                .and_then(|rest| rest.split(',').next())
                .and_then(|at| at.trim().parse::<f64>().ok())
                .is_some_and(|at| (at - x).abs() < 1e-6)
                && spec.contains(&format!("diameter {diameter} "))
        })
    };
    for (x, diameter) in [
        (10.0, "5.000000"),
        (60.0, "6.000000"),
        (110.0, "8.000000"),
        (160.0, "10.000000"),
    ] {
        assert!(
            drilled(&doc, x, diameter),
            "{x}, {diameter}: {:?}",
            doc.kernel().specs.borrow()
        );
    }
    // Each copy's wall carries its row's number.
    let tray = faces(&doc, "F2.b0");
    let wall: FaceName = format!("{hole}:hole0.wall").parse().unwrap();
    for row in 1..=3 {
        assert!(
            tray.contains(&copy(pattern, row, wall.clone())),
            "row {row}: {tray:?}"
        );
    }
    // Another diameter in a row drills that copy so.
    let rows = [[50.0, 20.0, 6.0], [100.0, 20.0, 9.0], [150.0, 20.0, 10.0]];
    let mut holes = doc.table("Holes").unwrap().clone();
    holes.rows = rows
        .iter()
        .map(|r| r.iter().map(|v| TableCell::Number(*v)).collect())
        .collect();
    doc.kernel().specs.borrow_mut().clear();
    doc.set_table(holes).unwrap();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(
        drilled(&doc, 110.0, "9.000000"),
        "{:?}",
        doc.kernel().specs.borrow()
    );
    assert!(
        !drilled(&doc, 110.0, "8.000000"),
        "{:?}",
        doc.kernel().specs.borrow()
    );
}

#[test]
fn a_revolution_takes_each_row_s_radius() {
    // A disc: Sketch1 (F1) with a Ring_R x 5 rectangle from the origin,
    // turned a full turn about the y axis by Revolve1 (F2).
    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("Ring_R", 10.0, "").unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &named("Ring_R"), &num(5.0))
        .unwrap()
        .region;
    let revolve = add(
        &mut doc,
        json!({"type": "revolve", "profiles": [{"sketch": sketch, "region": region}],
               "axis": "y", "operation": "new_body", "extent": {"type": "full"}}),
    );
    let rings: Table = serde_json::from_value(json!({
        "name": "Rings",
        "columns": [{"name": "X", "unit": "mm"}, {"name": "R", "unit": "mm"}],
        "rows": [[100, 12]],
    }))
    .unwrap();
    doc.set_table(rings.clone()).unwrap();
    let pattern = add(
        &mut doc,
        json!({"type": "table_pattern", "objects": {"type": "features", "features": [revolve]},
               "table": "Rings", "placement": {"x": "X"}, "variables": {"R": "Ring_R"}}),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(
        doc.warnings(pattern).is_empty(),
        "{:?}",
        doc.warnings(pattern)
    );
    assert_eq!(doc.bodies().len(), 2);
    // The outer wall (the rectangle's far side) of the last revolution
    // built: the copy's, at the row's radius about the moved axis.
    let outer = side(revolve, 1, 1).to_string();
    let radius = |doc: &Document<MockKernel>| {
        let cylinders = doc.kernel().face_cylinders.borrow();
        let wall = cylinders.get(&outer).expect("the outer wall");
        (wall.radius, wall.axis.origin[0])
    };
    let (r, x) = radius(&doc);
    assert!(
        (r - 12.0).abs() < 1e-6 && (x - 100.0).abs() < 1e-6,
        "{r} at {x}"
    );
    // Another radius in the row turns the copy so.
    let mut wider = rings;
    wider.rows[0][1] = TableCell::Number(15.0);
    doc.set_table(wider).unwrap();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let (r, _) = radius(&doc);
    assert!((r - 15.0).abs() < 1e-6, "{r}");
}

/// Where the joint origin `uid` lies: its origin and its x axis.
fn origin_frame(doc: &Document<MockKernel>, uid: FeatureUid) -> ([f64; 3], [f64; 3]) {
    match doc.datum(uid) {
        Some(Datum::Plane(plane)) => (plane.origin, plane.x_axis),
        other => panic!("no frame of {uid}: {other:?}"),
    }
}

#[test]
fn a_joint_origin_on_a_row_s_frame_follows_the_row() {
    let mut rows = vec![[100.0, 0.0, 30.0, 10.0], [200.0, 50.0, 40.0, 20.0]];
    let (mut doc, block) = blocks(&rows);
    let pattern = add(&mut doc, block_pattern(block));
    let on = |frame: &str| {
        json!({"type": "joint_origin",
               "geometry": {"mount": format!("{pattern}:mount({frame})")}})
    };
    let joint = add(&mut doc, on("row2"));
    assert_eq!(status(&doc, joint), FeatureStatus::Ok);
    let near = |a: [f64; 3], e: [f64; 3]| (0..3).all(|i| (a[i] - e[i]).abs() < 1e-9);
    let (origin, x) = origin_frame(&doc, joint);
    assert!(near(origin, [200.0, 50.0, 0.0]), "{origin:?}");
    assert!(near(x, [1.0, 0.0, 0.0]), "{x:?}");

    // The row moves, and the joint origin with it.
    rows[1][0] = 220.0;
    doc.set_table(table("Blocks", &rows)).unwrap();
    let (origin, _) = origin_frame(&doc, joint);
    assert!(near(origin, [220.0, 50.0, 0.0]), "{origin:?}");

    // A name that is no row's is refused at once; a row the table does not
    // have, when the joint origin is evaluated.
    for name in ["row0", "row02", "row+2", "row", "end"] {
        let error = doc.add_feature(&def(on(name)), None).unwrap_err();
        assert!(error.to_string().contains("row1, row2"), "{name}: {error}");
    }
    let absent = add(&mut doc, on("row3"));
    assert_ne!(status(&doc, absent), FeatureStatus::Ok);

    // The row taken out of the table: the joint origin on it says so.
    rows.pop();
    doc.set_table(table("Blocks", &rows)).unwrap();
    assert_ne!(status(&doc, joint), FeatureStatus::Ok);
}
