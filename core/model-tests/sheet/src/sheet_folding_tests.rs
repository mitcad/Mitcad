// SPDX-License-Identifier: MIT
//! The `sheet_folding` query on the mock kernel (mitcad#6759), which has
//! flat sheets only: what cannot be folded is told in words, and asking
//! changes nothing in the design. The stages themselves are checked on
//! sheets built by hand (`core/model/src/sheet/folding/tests.rs`) and
//! through OCCT by the CLI script `sheet_folding.json`.

use mitcad_model::Document;
use mitcad_model::notice::user_text_leaks;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

fn refused(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

/// What a person reads of a refusal: before the agents' ids.
fn shown(error: &str) -> &str {
    error.split("\n[placed: ").next().unwrap_or(error)
}

/// A flat 40 x 20 sheet, F3.b0.
fn plate() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let script = json!([
        {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
          "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
          "bend_relief": {"type": "round", "width": 1, "depth": 3},
          "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}},
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 40, "height": 20},
        {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
          "profiles": [{"sketch": "F2", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}},
    ]);
    doc.command(&script.to_string()).expect("the plate");
    doc
}

#[test]
fn what_has_no_folds_is_told_and_nothing_changes() {
    let doc = plate();
    let before = doc.undo_depth();
    let error = refused(&doc, json!({"query": "sheet_folding", "body": "F3.b0"}));
    let said = shown(&error);
    assert!(said.contains("this sheet has no folds"), "{said}");
    assert_eq!(user_text_leaks(said), None, "{said}");
    let error = refused(&doc, json!({"query": "sheet_folding", "body": "F9.b0"}));
    let said = shown(&error);
    assert!(said.contains("not a sheet-metal body"), "{said}");
    assert_eq!(user_text_leaks(said), None, "{said}");
    assert!(
        doc.flat_pattern_defs().is_empty(),
        "no Flat Pattern is made"
    );
    assert_eq!(doc.undo_depth(), before, "no undo step");
}
