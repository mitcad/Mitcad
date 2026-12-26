// SPDX-License-Identifier: MIT
//! The eye of an occurrence's Origin folder (mitcad#6001):
//! `set_occurrence_origin_visible` keeps, per occurrence path, whether the
//! application draws that component's origin where the occurrence places
//! it while the component is not active. Display state: off by default,
//! one undo step each that recomputes nothing, kept when the design is
//! saved and opened, listed by the `document` query's
//! `display.occurrence_origins` while the occurrence is there.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

fn document(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "document"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

/// The `document` query's eyes that are on.
fn shown(doc: &Document<MockKernel>) -> Value {
    document(doc)["display"]["occurrence_origins"].clone()
}

fn eye(occurrence: &str, visible: bool) -> Value {
    json!({"cmd": "set_occurrence_origin_visible", "occurrence": occurrence, "visible": visible})
}

/// Saved and opened again.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    opened
}

/// The design of the ticket: A:1 turned 45 degrees about Z and moved 4 mm
/// up, with B:1 placed in A, A copied as A:2 (so B is at two paths), and
/// the root active. The occurrences' uids: A:1, B:1 in A, A:2.
fn design() -> (Document<MockKernel>, String, String, String) {
    let mut doc = Document::new(MockKernel::default());
    let a = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "A", "policy": "hybrid",
               "transform": {"translation": [0, 0, 4],
                             "rotation": {"axis": [0, 0, 1], "angle": std::f64::consts::FRAC_PI_4}}}),
    );
    let a1 = a["occurrence"].as_str().unwrap().to_owned();
    let b = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "B", "activate": false}),
    );
    let b1 = b["occurrence"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let a2 = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": a1}),
    );
    let a2 = a2["occurrence"].as_str().unwrap().to_owned();
    (doc, a1, b1, a2)
}

#[test]
fn an_occurrence_s_origin_eye_is_off_until_turned_on() {
    let (doc, _, _, _) = design();
    assert!(shown(&doc).is_null(), "no eye is on in a new design");
    // A design saved before has none: nothing is drawn by an eye.
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(file["display"].get("occurrence_origins").is_none());
}

#[test]
fn each_eye_is_one_undo_step_that_recomputes_nothing() {
    let (mut doc, a1, _, _) = design();
    assert!(shown(&doc).is_null(), "no eye is on in a new design");
    let before = document(&doc)["undo"].clone();
    let recomputes = doc.recompute_count();
    command(&mut doc, eye(&a1, true));
    assert_eq!(doc.recompute_count(), recomputes, "nothing is recomputed");
    assert_eq!(shown(&doc), json!([a1]));
    assert_eq!(document(&doc)["undo"], "Show Origin of A:1");
    // Taken again: no step of its own (one undo goes back to before).
    command(&mut doc, eye(&a1, true));
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(shown(&doc).is_null());
    assert_eq!(document(&doc)["undo"], before);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(shown(&doc), json!([a1]));
    // By name too, the same occurrence.
    let recomputes = doc.recompute_count();
    command(&mut doc, eye("A:1", false));
    assert_eq!(doc.recompute_count(), recomputes, "nothing is recomputed");
    assert!(shown(&doc).is_null());
    assert_eq!(document(&doc)["undo"], "Hide Origin of A:1");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(shown(&doc), json!([a1]));
}

#[test]
fn the_eye_is_per_occurrence_path() {
    let (mut doc, a1, b1, a2) = design();
    // B is placed in A, so at A:1/B:1 and A:2/B:1: each path has its own eye.
    let inner = format!("{a2}/{b1}");
    command(&mut doc, eye(&inner, true));
    assert_eq!(document(&doc)["undo"], "Show Origin of A:2/B:1");
    assert_eq!(shown(&doc), json!([inner]));
    command(&mut doc, eye("A:1/B:1", true));
    let mut both = vec![format!("{a1}/{b1}"), inner.clone()];
    both.sort();
    assert_eq!(shown(&doc), json!(both));
    // B:1 alone is placed in two places: its path is needed.
    let error = refused(&mut doc, eye(&b1, true));
    assert!(error.contains("more than one place"), "{error}");
}

#[test]
fn the_root_and_an_unknown_occurrence_are_refused() {
    let (mut doc, _, _, _) = design();
    let error = refused(&mut doc, eye("", true));
    assert!(error.contains("Origin folder's light bulb"), "{error}");
    let error = refused(&mut doc, eye("O99", true));
    assert!(error.contains("no such occurrence"), "{error}");
    assert!(shown(&doc).is_null());
}

#[test]
fn the_eye_is_kept_when_the_design_is_saved_and_opened() {
    let (mut doc, a1, b1, _) = design();
    command(&mut doc, eye(&a1, true));
    let inner = format!("{a1}/{b1}");
    command(&mut doc, eye(&inner, true));
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(
        file["display"]["occurrence_origins"],
        json!([a1.clone(), inner.clone()])
    );
    let opened = reopened(&doc);
    assert_eq!(shown(&opened), json!([a1, inner]));
}

#[test]
fn a_deleted_occurrence_s_eye_is_left_out_and_undo_brings_it_back() {
    let (mut doc, _, _, a2) = design();
    command(&mut doc, eye(&a2, true));
    command(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": a2}),
    );
    assert!(shown(&doc).is_null());
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(shown(&doc), json!([a2]));
}

#[test]
fn the_component_s_own_origins_folder_is_apart() {
    let (mut doc, a1, _, _) = design();
    command(&mut doc, eye(&a1, true));
    command(
        &mut doc,
        json!({"cmd": "set_folder_visible", "component": "A", "folder": "origins", "visible": false}),
    );
    // Both kept: the application draws the origin only while both show it.
    assert_eq!(shown(&doc), json!([a1]));
    assert_eq!(
        document(&doc)["display"]["folders"]["C1"]["origins"],
        json!(false)
    );
}
