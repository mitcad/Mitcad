// SPDX-License-Identifier: MIT
//! A preview of several features added together (mitcad#3829: Fillet and
//! Chamfer on the edges of two bodies, a feature of their own for each
//! body): `add_feature`'s `more` computes every one of them, the bodies of
//! all are shown changed, and the first that fails is given by
//! `failed_definition`; nothing is committed.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::BodyUid;
use mitcad_model::test_support::{block, corner, extrude};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn preview(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let report = doc
        .preview(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&report).unwrap()
}

fn changed(report: &Value) -> Vec<String> {
    report["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["changed"] == true)
        .map(|b| b["name"].as_str().unwrap().to_owned())
        .collect()
}

/// Body1 (the block, Extrude1) and Body2 (the same rectangle 3 mm high,
/// Extrude2), a new body of its own.
fn two_bodies() -> (
    mitcad_model::test_support::Block,
    mitcad_model::ids::FeatureUid,
) {
    let mut b = block();
    let second = b
        .doc
        .add_feature(&extrude(b.sketch, &[&b.region], 3.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (b, second)
}

#[test]
fn a_fillet_on_each_body_is_previewed_together() {
    let (mut b, second) = two_bodies();
    let body2 = BodyUid::new(second, 0);
    let features = b.doc.features().count();
    let first = json!({"type": "fillet", "body": b.body,
                       "edges": [corner(b.extrude, 1, 0)], "radius": 2});
    let other = json!({"type": "fillet", "body": body2,
                       "edges": [corner(second, 1, 0), corner(second, 1, 1)], "radius": 1});
    let report = preview(
        &mut b.doc,
        json!({"cmd": "add_feature", "def": first, "more": [other]}),
    );
    assert_eq!(report["status"], "ok", "{report}");
    assert_eq!(report["failed_definition"], Value::Null);
    assert_eq!(changed(&report), vec!["Body1", "Body2"]);
    assert!(
        b.doc
            .preview_body(b.body)
            .unwrap()
            .history
            .starts_with("fillet("),
        "{}",
        b.doc.preview_body(b.body).unwrap().history
    );
    assert!(
        b.doc
            .preview_body(body2)
            .unwrap()
            .history
            .starts_with("fillet("),
        "{}",
        b.doc.preview_body(body2).unwrap().history
    );
    // Nothing is added.
    assert_eq!(b.doc.features().count(), features);
    assert_eq!(b.history(body2), "prism(F3:0..3)");

    // Without `more` the preview is the one feature's, as before.
    let report = preview(&mut b.doc, json!({"cmd": "add_feature", "def": first}));
    assert_eq!(report["status"], "ok");
    assert_eq!(changed(&report), vec!["Body1"]);
    assert!(report.get("failed_definition").is_none());
}

#[test]
fn the_second_body_that_fails_is_given_by_its_index() {
    let (mut b, second) = two_bodies();
    let body2 = BodyUid::new(second, 0);
    b.doc.kernel().fail.borrow_mut().insert("chamfer");
    let fillet = json!({"type": "fillet", "body": b.body,
                        "edges": [corner(b.extrude, 1, 0)], "radius": 2});
    let chamfer = json!({"type": "chamfer", "body": body2, "edges": [corner(second, 1, 0)],
                         "size": {"type": "equal_distance", "distance": 1}});
    let report = preview(
        &mut b.doc,
        json!({"cmd": "add_feature", "def": fillet, "more": [chamfer]}),
    );
    assert_eq!(report["status"], "error", "{report}");
    assert_eq!(report["failed_definition"], 1);
    assert!(
        report["error"].as_str().unwrap().contains("chamfer failed"),
        "{report}"
    );

    // The first failing is the first one.
    let report = preview(
        &mut b.doc,
        json!({"cmd": "add_feature", "def": chamfer, "more": [fillet]}),
    );
    assert_eq!(report["status"], "error");
    assert_eq!(report["failed_definition"], 0);
}

#[test]
fn a_batch_takes_no_fitted_faces_or_automatic_operation() {
    let (mut b, second) = two_bodies();
    let fillet = json!({"type": "fillet", "body": b.body,
                        "edges": [corner(b.extrude, 1, 0)], "radius": 2});
    let other = json!({"type": "fillet", "body": BodyUid::new(second, 0),
                       "edges": [corner(second, 1, 0)], "radius": 1});
    for flag in ["fit_faces", "auto_operation"] {
        let mut command = json!({"cmd": "add_feature", "def": fillet, "more": [other]});
        command[flag] = json!(true);
        assert!(b.doc.preview(&command.to_string()).is_err(), "{flag}");
    }
}
