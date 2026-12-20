// SPDX-License-Identifier: MIT
//! Join for every pattern of bodies (mitcad#5483): a row of copies of a
//! body, each touching the next, is one body with `combine`, and stays one
//! body when the pattern gets more copies; without `combine` each copy is
//! a body of its own, as before. Rectangular Pattern, Pattern on Path,
//! Pattern at Points and Table Pattern, with the mock kernel (its joins
//! join every target, the joined body's box the union of theirs).

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::BoundingBox;
use mitcad_model::tables::Table;
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn uids(doc: &Document<MockKernel>) -> Vec<String> {
    doc.bodies().iter().map(|b| b.uid.to_string()).collect()
}

fn bounds(doc: &Document<MockKernel>, body: &str) -> BoundingBox {
    doc.body_shape(body.parse().unwrap())
        .unwrap_or_else(|| panic!("no body {body}"))
        .bounds
        .expect("bounds")
}

/// The definition as the design saves it.
fn saved_def(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let answer: Value = serde_json::from_str(
        &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
            .unwrap(),
    )
    .unwrap();
    answer["def"].clone()
}

/// The block (Body1, F2.b0: x 0..60, y 0..40, z 0..20) joined with
/// `copies` copies of it 60 apart along x: one body, `copies` joins, its
/// box the whole row.
fn assert_one_row(doc: &Document<MockKernel>, copies: usize) {
    assert_eq!(uids(doc), ["F2.b0"]);
    let history = doc
        .body_shape("F2.b0".parse().unwrap())
        .unwrap()
        .history
        .clone();
    assert_eq!(history.matches("join(").count(), copies, "{history}");
    let b = bounds(doc, "F2.b0");
    let end = 60.0 * (copies as f64 + 1.0);
    let near = |a: [f64; 3], e: [f64; 3]| (0..3).all(|i| (a[i] - e[i]).abs() < 1e-9);
    assert!(
        near(b.min, [0.0, 0.0, 0.0]) && near(b.max, [end, 40.0, 20.0]),
        "{:?} .. {:?}",
        b.min,
        b.max
    );
}

/// Without `combine`: the block and `copies` bodies of the pattern (in
/// any order).
fn assert_separate(doc: &Document<MockKernel>, pattern: FeatureUid, copies: usize) {
    let mut expected = vec!["F2.b0".to_owned()];
    expected.extend((0..copies).map(|k| format!("{pattern}.b{k}")));
    let mut found = uids(doc);
    found.sort();
    expected.sort();
    assert_eq!(found, expected);
}

/// Edits the pattern to `value`; it recomputes without error.
fn edit(doc: &mut Document<MockKernel>, uid: FeatureUid, value: &Value) {
    doc.edit_feature(uid, &def(value.clone())).unwrap();
    assert_eq!(status(doc, uid), FeatureStatus::Ok);
}

#[test]
fn rectangular_pattern_join_is_one_body_at_any_quantity() {
    let mut b = block();
    b.doc
        .add_parameter_expression("Count", "10", None, "")
        .unwrap();
    let mut pattern = json!({"type": "rectangular_pattern",
        "objects": {"type": "bodies", "bodies": ["F2.b0"]},
        "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": "Count",
                       "distance": 60},
        "distance_type": "spacing", "combine": true});
    let uid = add(&mut b.doc, pattern.clone());
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_one_row(&b.doc, 9);
    // A saved Join reloads as Join.
    assert_eq!(saved_def(&b.doc, uid)["combine"], json!(true));
    // More copies: one body again, with no other step.
    b.doc.set_parameter_expression("Count", "12", None).unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_one_row(&b.doc, 11);
    // New Body (no `combine`): a body per copy, saved without the key.
    pattern.as_object_mut().unwrap().remove("combine");
    edit(&mut b.doc, uid, &pattern);
    assert_separate(&b.doc, uid, 11);
    assert!(saved_def(&b.doc, uid).get("combine").is_none());
}

#[test]
fn path_pattern_join_is_one_body_at_any_quantity() {
    let mut b = block();
    b.doc
        .add_parameter_expression("Count", "10", None, "")
        .unwrap();
    // Line c1 of the block's rectangle runs from (0, 0) to (60, 0); past
    // its end the path goes on straight.
    let mut pattern = json!({"type": "path_pattern",
        "objects": {"type": "bodies", "bodies": ["F2.b0"]},
        "path": {"type": "sketch_curve", "sketch": "F1", "curve": "c1"},
        "quantity": "Count", "distance": 60, "distance_type": "spacing", "combine": true});
    let uid = add(&mut b.doc, pattern.clone());
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_one_row(&b.doc, 9);
    assert_eq!(saved_def(&b.doc, uid)["combine"], json!(true));
    b.doc.set_parameter_expression("Count", "12", None).unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_one_row(&b.doc, 11);
    pattern.as_object_mut().unwrap().remove("combine");
    edit(&mut b.doc, uid, &pattern);
    assert_separate(&b.doc, uid, 11);
}

/// Targets for `copies` copies of the block 60 apart along x: its
/// automatic anchor is the centre of its box, (30, 20, 10).
fn row_targets(copies: usize) -> Value {
    Value::Array(
        (1..=copies)
            .map(|k| json!({"point": {"point": [30.0 + 60.0 * k as f64, 20.0, 10.0]}}))
            .collect(),
    )
}

#[test]
fn pattern_at_points_join_is_one_body_for_any_targets() {
    let mut b = block();
    let mut pattern = json!({"type": "pattern_at_points",
        "objects": {"type": "bodies", "bodies": ["F2.b0"]},
        "targets": row_targets(9), "combine": true});
    let uid = add(&mut b.doc, pattern.clone());
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_one_row(&b.doc, 9);
    assert_eq!(saved_def(&b.doc, uid)["combine"], json!(true));
    // More points: one body again.
    pattern["targets"] = row_targets(11);
    edit(&mut b.doc, uid, &pattern);
    assert_one_row(&b.doc, 11);
    // New Body: a body per copy, saved without the key.
    pattern.as_object_mut().unwrap().remove("combine");
    edit(&mut b.doc, uid, &pattern);
    assert_separate(&b.doc, uid, 11);
    assert!(saved_def(&b.doc, uid).get("combine").is_none());
}

/// A table of `copies` rows 60 apart along x (`X`, `Y` in mm).
fn row_table(copies: usize) -> Table {
    let rows: Vec<Value> = (1..=copies)
        .map(|k| json!([60.0 * k as f64, 0.0]))
        .collect();
    serde_json::from_value(json!({
        "name": "Places",
        "columns": [{"name": "X", "unit": "mm"}, {"name": "Y", "unit": "mm"}],
        "rows": rows,
    }))
    .unwrap()
}

#[test]
fn table_pattern_join_is_one_body_for_any_rows() {
    let mut b = block();
    b.doc.set_table(row_table(9)).unwrap();
    let mut pattern = json!({"type": "table_pattern",
        "objects": {"type": "bodies", "bodies": ["F2.b0"]},
        "table": "Places", "placement": {"x": "X", "y": "Y"}, "combine": true});
    let uid = add(&mut b.doc, pattern.clone());
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_one_row(&b.doc, 9);
    assert_eq!(saved_def(&b.doc, uid)["combine"], json!(true));
    // More rows: one body again, with no other step.
    b.doc.set_table(row_table(11)).unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_one_row(&b.doc, 11);
    pattern.as_object_mut().unwrap().remove("combine");
    edit(&mut b.doc, uid, &pattern);
    assert_separate(&b.doc, uid, 11);
    assert!(saved_def(&b.doc, uid).get("combine").is_none());
}

#[test]
fn point_and_table_patterns_check_join_as_the_other_patterns() {
    let mut b = block();
    b.doc.set_table(row_table(2)).unwrap();
    let refused = |doc: &mut Document<MockKernel>, value: Value| {
        doc.add_feature(&def(value), None).unwrap_err().to_string()
    };
    // `combine_any` needs `combine`.
    let error = refused(
        &mut b.doc,
        json!({"type": "pattern_at_points",
               "objects": {"type": "bodies", "bodies": ["F2.b0"]},
               "targets": row_targets(1), "combine_any": true}),
    );
    assert!(error.contains("combine_any needs combine"), "{error}");
    let error = refused(
        &mut b.doc,
        json!({"type": "table_pattern",
               "objects": {"type": "bodies", "bodies": ["F2.b0"]},
               "table": "Places", "placement": {"x": "X", "y": "Y"}, "combine_any": true}),
    );
    assert!(error.contains("combine_any needs combine"), "{error}");
    // Features are not joined so.
    let error = refused(
        &mut b.doc,
        json!({"type": "pattern_at_points",
               "objects": {"type": "features", "features": ["F2"]},
               "targets": row_targets(1), "combine": true}),
    );
    assert!(
        error.contains("bodies and patterns of bodies only"),
        "{error}"
    );
    let error = refused(
        &mut b.doc,
        json!({"type": "table_pattern",
               "objects": {"type": "features", "features": ["F2"]},
               "table": "Places", "placement": {"x": "X", "y": "Y"}, "combine": true}),
    );
    assert!(
        error.contains("bodies and patterns of bodies only"),
        "{error}"
    );
}
