// SPDX-License-Identifier: MIT
//! A two-sided rectangular pattern (mitcad#3209, reference/solid-features.md
//! "rectangular_pattern"): two runs from the original along one axis, each
//! with its own quantity and spacing, sharing the original, without the
//! copies at the combinations of the two that a grid makes. With the mock
//! kernel, on a cut 10 mm wide along Y as the reported design has it,
//! patterned with Optimized.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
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

/// The preview's elements' translations, by element number.
fn offsets(preview: &Value) -> Vec<[f64; 3]> {
    preview["elements"]
        .as_array()
        .unwrap_or_else(|| panic!("no elements: {preview}"))
        .iter()
        .map(|rows| std::array::from_fn(|r| rows[r][3].as_f64().expect("a number")))
        .collect()
}

/// The elements are translations along Y by these distances, in this order.
fn assert_along_y(preview: &Value, expected: &[f64], what: &str) {
    let at = offsets(preview);
    assert_eq!(at.len(), expected.len(), "{what}: {preview}");
    for (e, (offset, y)) in at.iter().zip(expected).enumerate() {
        assert!(
            offset[0].abs() < 1e-9 && (offset[1] - y).abs() < 1e-9 && offset[2].abs() < 1e-9,
            "{what}, element {e}: {offset:?}, expected y {y}"
        );
    }
}

/// A block 60 x 200 x 20 from the origin (Extrude1, F2) and Extrude2 (F4
/// on Sketch2, F3): a 20 x 10 rectangle at (20, 80), the 10 mm along Y,
/// cut through the block. Every copy below stays inside the block.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(60.0), &num(200.0))
        .unwrap()
        .region;
    let block = doc
        .add_feature(&extrude(sketch, &[&region], 20.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    assert_eq!(status(&doc, block), FeatureStatus::Ok);
    let slot_sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let slot = doc
        .add_rectangle(slot_sketch, [20.0, 80.0], &num(20.0), &num(10.0))
        .unwrap()
        .region;
    let cut = doc
        .add_feature(
            &extrude(
                slot_sketch,
                &[&slot],
                20.0,
                "cut",
                &["F2.b0".parse().unwrap()],
            ),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(status(&doc, cut), FeatureStatus::Ok);
    assert_eq!(cut.to_string(), "F4");
    doc
}

/// Rectangular Pattern of Extrude2 along Y with Optimized: `first` and
/// `second` the directions' (quantity, spacing), two-sided or a grid.
fn pattern(first: (u32, f64), second: (u32, f64), layout: Option<&str>) -> Value {
    let mut value = json!({"type": "rectangular_pattern",
        "objects": {"type": "features", "features": ["F4"]},
        "direction1": {"axis": {"type": "origin", "axis": "y"},
                       "quantity": first.0, "distance": first.1},
        "direction2": {"axis": {"type": "origin", "axis": "y"},
                       "quantity": second.0, "distance": second.1},
        "distance_type": "spacing", "compute": "optimized"});
    if let Some(layout) = layout {
        value["layout"] = json!(layout);
    }
    value
}

/// Whether the block has the faces of the pattern's copy at element `e`.
fn has_copy(doc: &Document<MockKernel>, pattern: FeatureUid, e: u32) -> bool {
    let prefix = format!("{pattern}:inst{e}(");
    doc.body_shape("F2.b0".parse().unwrap())
        .expect("the block")
        .faces
        .iter()
        .any(|f| f.to_string().starts_with(&prefix))
}

/// The copies the block has among elements 1 to 9.
fn copies(doc: &Document<MockKernel>, pattern: FeatureUid) -> Vec<u32> {
    (1..10).filter(|e| has_copy(doc, pattern, *e)).collect()
}

#[test]
fn two_sided_runs_share_the_original_and_make_no_mixed_copies() {
    let mut doc = design();
    // The reported pattern: 3 at 25 mm one way, 3 at 30 mm the other way
    // (Flip of the second direction). As a grid it has nine elements, four
    // of them mixed, 5 mm from the original and the cut 10 mm wide: the
    // copies overlap.
    let grid = pattern((3, 25.0), (3, -30.0), None);
    let shown = preview(&mut doc, &json!({"cmd": "add_feature", "def": grid}));
    assert_eq!(shown["status"], "ok", "{shown}");
    assert_along_y(
        &shown,
        &[0.0, 25.0, 50.0, -30.0, -5.0, 20.0, -60.0, -35.0, -10.0],
        "the grid",
    );

    // Two-sided: the original at 0, 25 and 50 mm along Y, then 30 and 60 mm
    // against it, element 0 shared by the runs.
    let value = pattern((3, 25.0), (3, -30.0), Some("two_sided"));
    let shown = preview(&mut doc, &json!({"cmd": "add_feature", "def": value}));
    assert_eq!(shown["status"], "ok", "{shown}");
    assert_along_y(&shown, &[0.0, 25.0, 50.0, -30.0, -60.0], "two-sided");
    // A dot for each element in the panel.
    assert_eq!(
        shown["element_points"].as_array().map(Vec::len),
        Some(5),
        "{shown}"
    );

    // The rebuild cuts what the preview showed: four copies, no fifth.
    let uid = add(&mut doc, value.clone());
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_eq!(copies(&doc, uid), vec![1, 2, 3, 4]);
    let rebuilt = preview(
        &mut doc,
        &json!({"cmd": "edit_feature", "uid": uid, "def": value}),
    );
    assert_along_y(&rebuilt, &[0.0, 25.0, 50.0, -30.0, -60.0], "rebuilt");

    // The other reading of the report, both spacings negative along axes
    // of opposite directions: here 25 mm against Y and 30 mm along it.
    let other = pattern((3, -25.0), (3, 30.0), Some("two_sided"));
    doc.edit_feature(uid, &def(other.clone())).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let shown = preview(
        &mut doc,
        &json!({"cmd": "edit_feature", "uid": uid, "def": other}),
    );
    assert_along_y(&shown, &[0.0, -25.0, -50.0, 30.0, 60.0], "flipped");
    assert_eq!(copies(&doc, uid), vec![1, 2, 3, 4]);
}

#[test]
fn each_side_is_edited_on_its_own_and_kept_on_save_and_reopen() {
    let mut doc = design();
    let uid = add(&mut doc, pattern((3, 25.0), (3, -30.0), Some("two_sided")));
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);

    // The second side's quantity and spacing: the first side stays.
    let second = pattern((3, 25.0), (4, -20.0), Some("two_sided"));
    let shown = preview(
        &mut doc,
        &json!({"cmd": "edit_feature", "uid": uid, "def": second}),
    );
    assert_along_y(
        &shown,
        &[0.0, 25.0, 50.0, -20.0, -40.0, -60.0],
        "the second side edited",
    );
    doc.edit_feature(uid, &def(second)).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_eq!(copies(&doc, uid), vec![1, 2, 3, 4, 5]);

    // The first side's: the second stays.
    let first = pattern((2, 15.0), (4, -20.0), Some("two_sided"));
    let shown = preview(
        &mut doc,
        &json!({"cmd": "edit_feature", "uid": uid, "def": first}),
    );
    assert_along_y(
        &shown,
        &[0.0, 15.0, -20.0, -40.0, -60.0],
        "the first side edited",
    );
    doc.edit_feature(uid, &def(first.clone())).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_eq!(copies(&doc, uid), vec![1, 2, 3, 4]);

    // Saved, the layout and the values are in the file; opened again, the
    // pattern is the same and cuts the same copies.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let stored = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "rectangular_pattern")
        .expect("the pattern");
    assert_eq!(stored["layout"], "two_sided", "{stored}");
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.recompute();
    assert_eq!(status(&opened, uid), FeatureStatus::Ok);
    assert_eq!(copies(&opened, uid), vec![1, 2, 3, 4]);
    let answer: Value = serde_json::from_str(
        &opened
            .query(&json!({"query": "feature", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(answer["def"]["layout"], "two_sided", "{answer}");
    let reopened = preview(
        &mut opened,
        &json!({"cmd": "edit_feature", "uid": uid, "def": first}),
    );
    assert_along_y(&reopened, &[0.0, 15.0, -20.0, -40.0, -60.0], "reopened");
}

#[test]
fn a_grid_keeps_its_positions_and_suppressed_numbers() {
    // A grid as saved before (no `layout`): its nine positions, and the
    // element numbers of its suppressed copies (the four mixed ones) as
    // they were.
    let mut doc = design();
    let mut value = pattern((3, 25.0), (3, -30.0), None);
    value["suppressed_elements"] = json!([4, 5, 7, 8]);
    let uid = add(&mut doc, value.clone());
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_eq!(copies(&doc, uid), vec![1, 2, 3, 6]);
    let shown = preview(
        &mut doc,
        &json!({"cmd": "edit_feature", "uid": uid, "def": value}),
    );
    assert_along_y(
        &shown,
        &[0.0, 25.0, 50.0, -30.0, -5.0, 20.0, -60.0, -35.0, -10.0],
        "the grid",
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let stored = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "rectangular_pattern")
        .expect("the pattern");
    assert!(stored.get("layout").is_none(), "{stored}");
    assert_eq!(stored["suppressed_elements"], json!([4, 5, 7, 8]));
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.recompute();
    assert_eq!(copies(&opened, uid), vec![1, 2, 3, 6]);
}

#[test]
fn a_two_sided_pattern_has_two_runs_of_one_way() {
    let mut doc = design();
    let refused = |doc: &mut Document<MockKernel>, value: Value| {
        doc.add_feature(&def(value), None)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default()
    };
    // No second direction.
    let mut alone = pattern((3, 25.0), (3, -30.0), Some("two_sided"));
    alone.as_object_mut().unwrap().remove("direction2");
    assert!(
        refused(&mut doc, alone).contains("needs a second direction"),
        "no second direction"
    );
    // A third direction.
    let mut third = pattern((3, 25.0), (3, -30.0), Some("two_sided"));
    third["direction3"] =
        json!({"axis": {"type": "origin", "axis": "x"}, "quantity": 2, "distance": 10});
    assert!(
        refused(&mut doc, third).contains("no third direction"),
        "a third direction"
    );
    // A symmetric direction.
    let mut symmetric = pattern((3, 25.0), (3, -30.0), Some("two_sided"));
    symmetric["direction2"]["symmetric"] = json!(true);
    assert!(
        refused(&mut doc, symmetric).contains("cannot be symmetric"),
        "a symmetric direction"
    );
}
