// SPDX-License-Identifier: MIT
//! A script's preview that is to fail (mitcad#2697): `"error_contains"`
//! beside `"preview"` requires the panel's preview to fail with that text,
//! as a panel refuses a rounding that does not fit before its OK; without
//! it a preview that fails still fails the script.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::test_support::{block, corner};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::{DocumentApi, ScriptApi};

const WIDER: &str = "the fillet is wider than the face beside its edge";

/// The block (Extrude1 F2) with a fillet of radius 2 on one corner, and
/// that fillet's uid.
fn filleted() -> (Document<MockKernel>, String, Value) {
    let b = block();
    let mut doc = b.doc;
    let edges = json!([corner(b.extrude, 1, 0)]);
    let def = json!({"type": "fillet", "body": "F2.b0", "edges": edges, "radius": 2});
    let added: Value = serde_json::from_str(
        &doc.command(&json!({"cmd": "add_feature", "def": def}).to_string())
            .unwrap(),
    )
    .unwrap();
    let uid = added["uid"]
        .as_str()
        .unwrap_or_else(|| panic!("no uid in {added}"))
        .to_owned();
    (doc, uid, edges)
}

/// A script of one preview of the fillet at `radius`, with `error_contains`
/// beside it when given.
fn preview(uid: &str, edges: &Value, radius: f64, error_contains: Option<&str>) -> String {
    let def = json!({"type": "fillet", "body": "F2.b0", "edges": edges, "radius": radius});
    let mut step = json!({"preview": {"cmd": "edit_feature", "uid": uid, "def": def}});
    if let Some(text) = error_contains {
        step["error_contains"] = json!(text);
    }
    json!([step]).to_string()
}

#[test]
fn a_preview_expected_to_fail_passes_when_it_fails_with_the_text() {
    let (mut doc, uid, edges) = filleted();
    doc.kernel()
        .fail_text
        .borrow_mut()
        .insert("fillet", WIDER.to_owned());
    doc.run_script(&preview(&uid, &edges, 16.0, Some("is wider than")))
        .unwrap();
    // Another text than the error's is a failure that says both.
    let error = doc
        .run_script(&preview(&uid, &edges, 17.0, Some("does not reach")))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("expected the preview to fail with “does not reach”"),
        "{error}"
    );
    assert!(error.contains(WIDER), "{error}");
    // Without error_contains a failing preview still fails the script.
    let error = doc
        .run_script(&preview(&uid, &edges, 18.0, None))
        .unwrap_err()
        .to_string();
    assert!(error.contains("the preview's status is"), "{error}");
}

#[test]
fn a_preview_expected_to_fail_fails_when_it_succeeds() {
    let (mut doc, uid, edges) = filleted();
    let error = doc
        .run_script(&preview(&uid, &edges, 3.0, Some("is wider than")))
        .unwrap_err()
        .to_string();
    assert!(error.contains("steps[0]"), "{error}");
    assert!(error.contains("expected the preview to fail"), "{error}");
    assert!(error.contains("\"ok\""), "{error}");
    // As before, a preview that succeeds passes without it.
    doc.run_script(&preview(&uid, &edges, 4.0, None)).unwrap();
}
