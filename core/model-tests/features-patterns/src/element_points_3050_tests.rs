// SPDX-License-Identifier: MIT
//! Where a pattern's elements are (mitcad#3050): the preview's
//! `element_points`, by element number as its `elements`, place each dot of
//! the panel's Suppressed at its copy as built, and at the original moved
//! there while the element is suppressed. With the mock kernel: an Adjust
//! path pattern along a body's edges (a straight and a round one) of an
//! extrusion up to a face joined half outside the block, as a reported
//! design has it, and a table pattern whose rows build copies of other
//! sizes than the original's.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::tables::Table;
use mitcad_model::test_support::{def, extrude, num, side};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::{Document, FeatureStatus, ValueInput};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn preview(doc: &mut Document<MockKernel>, command: &Value) -> Value {
    serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap()
}

/// The preview's `element_points`, each a point.
fn points(preview: &Value) -> Vec<[f64; 3]> {
    preview["element_points"]
        .as_array()
        .unwrap_or_else(|| panic!("no element points: {preview}"))
        .iter()
        .map(|p| std::array::from_fn(|i| p[i].as_f64().expect("a point")))
        .collect()
}

fn assert_near(at: [f64; 3], expected: [f64; 3], what: &str) {
    assert!(
        (0..3).all(|i| (at[i] - expected[i]).abs() < 1e-4),
        "{what}: {at:?}, expected {expected:?}"
    );
}

/// The block's edges the path runs along: the top edge over c1 and the
/// one over c2.
fn path_edges(doc: &Document<MockKernel>) -> [EdgeName; 2] {
    let block: FeatureUid = "F2".parse().unwrap();
    let top = doc
        .body_shape("F2.b0".parse().unwrap())
        .expect("the block")
        .faces
        .iter()
        .find(|f| f.to_string().starts_with("F2:end("))
        .cloned()
        .expect("the block's top");
    [
        EdgeName::new(side(block, 1, 0), top.clone()),
        EdgeName::new(side(block, 1, 1), top),
    ]
}

/// The path's curves on the mock kernel: a line from (0, 0, 20) to
/// (40, 0, 20), then a quarter circle of radius 20 about (40, 20, 20) on to
/// (60, 20, 20), going on smoothly from the line.
fn give_curves(kernel: &MockKernel, edges: &[EdgeName; 2]) {
    let mut named = kernel.named_curves.borrow_mut();
    named.insert(
        edges[0].to_string(),
        Curve3::Line {
            start: [0.0, 0.0, 20.0],
            end: [40.0, 0.0, 20.0],
        },
    );
    named.insert(
        edges[1].to_string(),
        Curve3::Conic {
            center: [40.0, 20.0, 20.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 20.0,
            minor: 20.0,
            start: -std::f64::consts::FRAC_PI_2,
            end: 0.0,
            closed: false,
        },
    );
}

/// The block (Sketch1 F1, Extrude1 F2: 60 x 40 x 20 from the origin) and
/// Extrude2 (F4 on Sketch2 F3): a circle of radius 3 about (10, 0) on the
/// block's front edge, extruded up to the block's top and joined to it,
/// half of it outside the block.
fn design() -> (Document<MockKernel>, [EdgeName; 2]) {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(60.0), &num(40.0))
        .unwrap()
        .region;
    let block = doc
        .add_feature(&extrude(sketch, &[&region], 20.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let top = FaceName::end(block, region);
    let circle_sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let circle = doc
        .add_circle(circle_sketch, [10.0, 0.0], &num(3.0))
        .unwrap()
        .region;
    let boss = add(
        &mut doc,
        json!({"type": "extrude", "profiles": [{"sketch": circle_sketch, "region": circle}],
               "extent": {"type": "to_object",
                          "object": {"type": "face", "body": "F2.b0", "face": top.to_string()}},
               "operation": "join", "participants": ["F2.b0"]}),
    );
    assert_eq!(status(&doc, boss), FeatureStatus::Ok);
    let edges = path_edges(&doc);
    give_curves(doc.kernel(), &edges);
    (doc, edges)
}

/// Pattern on Path of Extrude2 along the two edges with Adjust: 7 copies
/// 10 mm apart from the extrusion's place, four along the line, three
/// around the quarter circle.
fn path_pattern(edges: &[EdgeName; 2], suppressed: &[u32]) -> Value {
    json!({"type": "path_pattern", "objects": {"type": "features", "features": ["F4"]},
           "path": {"body": "F2.b0", "edges": [edges[0].to_string(), edges[1].to_string()]},
           "tangent_chain": false, "quantity": 7, "distance": 60, "distance_type": "extent",
           "start_point": [10.0, 0.0, 20.0], "along_path": true, "compute": "adjust",
           "suppressed_elements": suppressed})
}

/// Where element `i`'s copy is: the extrusion's middle (10, 0, 5) carried
/// 10 i mm along the path from (10, 0, 20) and turned with it.
fn expected(i: usize) -> [f64; 3] {
    let along = 10.0 + 10.0 * i as f64;
    if along <= 40.0 {
        return [along, 0.0, 5.0];
    }
    let angle = (along - 40.0) / 20.0;
    [40.0 + 20.0 * angle.sin(), 20.0 - 20.0 * angle.cos(), 5.0]
}

/// Whether the block has the faces of the pattern's copy at element `i`.
fn has_copy(doc: &Document<MockKernel>, pattern: FeatureUid, i: usize) -> bool {
    let prefix = format!("{pattern}:inst{i}(");
    doc.body_shape("F2.b0".parse().unwrap())
        .expect("the block")
        .faces
        .iter()
        .any(|f| f.to_string().starts_with(&prefix))
}

#[test]
fn a_path_patterns_dots_are_at_its_copies_along_body_edges() {
    let (mut doc, edges) = design();
    let suppressed = [2, 5];
    let value = path_pattern(&edges, &suppressed);
    let shown = preview(&mut doc, &json!({"cmd": "add_feature", "def": value}));
    assert_eq!(shown["status"], "ok", "{shown}");
    assert_eq!(shown["elements"].as_array().map(Vec::len), Some(7));
    // A point for each element, suppressed ones too, by the same numbers:
    // the original's is the extrusion's own middle, not the middle of the
    // block's faces it shares (its side on the block's front, its ends on
    // the block's top and bottom).
    let at = points(&shown);
    assert_eq!(at.len(), 7, "{shown}");
    for (i, point) in at.iter().enumerate() {
        assert_near(*point, expected(i), &format!("element {i}"));
    }

    // The copies are where their dots are: each element not suppressed
    // has its copy, a suppressed one none.
    let pattern = add(&mut doc, value);
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    for i in 1..7 {
        assert_eq!(
            has_copy(&doc, pattern, i),
            !suppressed.contains(&(i as u32)),
            "copy {i}"
        );
    }

    // A click on element 4's dot (on the round edge) suppresses that
    // copy only; its dot stays where the copy was, the others keep theirs.
    let toggled = path_pattern(&edges, &[2, 4, 5]);
    let edited = preview(
        &mut doc,
        &json!({"cmd": "edit_feature", "uid": pattern, "def": toggled}),
    );
    assert_eq!(points(&edited).len(), 7, "{edited}");
    for (i, point) in points(&edited).iter().enumerate() {
        assert_near(*point, expected(i), &format!("element {i} with 4 off"));
    }
    doc.edit_feature(pattern, &def(toggled)).unwrap();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    for i in 1..7 {
        assert_eq!(
            has_copy(&doc, pattern, i),
            ![2, 4, 5].contains(&i),
            "copy {i} with 4 off"
        );
    }

    // Saved and opened again, the suppressed elements are those chosen and
    // the dots where they were.
    let json = doc.to_json();
    let mut opened = Document::from_json(&json, MockKernel::default()).unwrap();
    give_curves(opened.kernel(), &edges);
    opened.recompute();
    assert_eq!(status(&opened, pattern), FeatureStatus::Ok);
    let answer: Value = serde_json::from_str(
        &opened
            .query(&json!({"query": "feature", "uid": pattern}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        answer["def"]["suppressed_elements"],
        json!([2, 4, 5]),
        "{answer}"
    );
    let reopened = preview(
        &mut opened,
        &json!({"cmd": "edit_feature", "uid": pattern, "def": path_pattern(&edges, &[2, 4, 5])}),
    );
    for (i, point) in points(&reopened).iter().enumerate() {
        assert_near(*point, expected(i), &format!("element {i} reopened"));
    }
}

#[test]
fn a_dot_is_at_the_copy_its_row_builds_not_at_the_original_moved_there() {
    // A 20 x 10 block 5 mm high from the origin, its sizes the parameters
    // the table's W and H drive.
    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("Block_W", 20.0, "").unwrap();
    doc.add_parameter("Block_H", 10.0, "").unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &ValueInput::Name("Block_W".to_owned()),
            &ValueInput::Name("Block_H".to_owned()),
        )
        .unwrap()
        .region;
    let block = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let table: Table = serde_json::from_value(json!({
        "name": "Blocks",
        "columns": [
            {"name": "X", "unit": "mm"}, {"name": "Y", "unit": "mm"},
            {"name": "W", "unit": "mm"}, {"name": "H", "unit": "mm"}],
        "rows": [[100.0, 0.0, 30.0, 10.0], [200.0, 50.0, 40.0, 20.0]],
    }))
    .unwrap();
    doc.set_table(table).unwrap();
    let value = json!({"type": "table_pattern",
        "objects": {"type": "features", "features": [block]},
        "table": "Blocks", "placement": {"x": "X", "y": "Y"},
        "variables": {"W": "Block_W", "H": "Block_H"}, "suppressed_elements": [2]});
    let shown = preview(&mut doc, &json!({"cmd": "add_feature", "def": value}));
    assert_eq!(shown["status"], "ok", "{shown}");
    let at = points(&shown);
    assert_eq!(at.len(), 3, "{shown}");
    assert_near(at[0], [10.0, 5.0, 2.5], "the original");
    // Row 1's copy is 30 x 10 at (100, 0): its middle, not the original's
    // (110, 5) moved there.
    assert_near(at[1], [115.0, 5.0, 2.5], "row 1");
    // Row 2 is left out: the original moved to its place, (200, 50).
    assert_near(at[2], [210.0, 55.0, 2.5], "row 2, left out");
}

/// Where a Rectangular Pattern's Direction arrows start (mitcad#3144): the
/// panel puts them at the original's point, element 0 of `element_points`.
/// For the extrusion joined half outside the block it is the extrusion's
/// own middle, not the middle of the block's faces it shares (its side on
/// the block's front, its ends on the block's top and bottom), which the
/// arrows started from before; each copy's point 20 mm on along x.
#[test]
fn a_rectangular_patterns_original_is_at_the_joined_extrusions_own_middle() {
    let (mut doc, _) = design();
    let value = json!({"type": "rectangular_pattern",
        "objects": {"type": "features", "features": ["F4"]},
        "direction1": {"axis": "x", "quantity": 3, "distance": 20},
        "distance_type": "spacing", "compute": "adjust"});
    let shown = preview(&mut doc, &json!({"cmd": "add_feature", "def": value}));
    assert_eq!(shown["status"], "ok", "{shown}");
    let at = points(&shown);
    assert_eq!(at.len(), 3, "{shown}");
    for (i, point) in at.iter().enumerate() {
        let x = 10.0 + 20.0 * i as f64;
        assert_near(*point, [x, 0.0, 5.0], &format!("element {i}"));
    }
}
