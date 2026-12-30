// SPDX-License-Identifier: MIT
//! Purge, Audit and Overkill of 2D drafting (mitcad#4757): the commands
//! `drafting_purge`, `drafting_audit` and `drafting_overkill` and the
//! query `drafting_purgeable` as JSON, each command one undo step when it
//! changed the drawing; the command line's Purge, Audit and Overkill
//! through `drafting_command_line` with their reports; a layer a sheet's
//! model space view freezes kept by both.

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
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": text}}),
    )
}

fn layer_names(doc: &Document<MockKernel>) -> Vec<String> {
    query(doc, json!({"query": "drafting_layers", "drawing": "D1"}))["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["name"].as_str().unwrap().to_owned())
        .collect()
}

fn handles(doc: &Document<MockKernel>) -> Vec<String> {
    query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]]}),
    )["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["handle"].as_str().unwrap().to_owned())
        .collect()
}

fn row<'a>(report: &'a Value, key: &str) -> &'a Value {
    report["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == key)
        .unwrap_or_else(|| panic!("no {key}: {report}"))
}

/// A drawing with a line on layer Walls, unused layers Old and Older, and
/// layer Hidden frozen in a model space view of its sheet.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    for name in ["Walls", "Old", "Older", "Hidden"] {
        command(
            &mut doc,
            json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": name}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "layer": "Walls", "start": [0, 0], "end": [100, 0]}
        ]}),
    );
    let view = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": {"type": "model_space",
                           "window": {"min": [-5.0, -5.0], "max": [105.0, 25.0]},
                           "scale": 0.5},
               "at": [100, 100]}),
    )["view"]
        .as_u64()
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "drafting_viewport_layers", "drawing": "D1", "view": view,
               "freeze": ["Hidden"]}),
    );
    doc
}

#[test]
fn purgeable_lists_and_purge_removes_as_one_undo_step() {
    let mut doc = design();
    let before = undo_label(&doc);
    let would = query(
        &doc,
        json!({"query": "drafting_purgeable", "drawing": "D1"}),
    );
    let would_layers: Vec<&str> = would["removed"]["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    for name in ["Old", "Older"] {
        assert!(would_layers.contains(&name), "{name}: {would}");
    }
    for name in ["0", "Walls", "Hidden"] {
        assert!(!would_layers.contains(&name), "{name}: {would}");
    }
    assert_eq!(undo_label(&doc), before, "the query changes nothing");

    let purged = command(
        &mut doc,
        json!({"cmd": "drafting_purge", "drawing": "D1", "kinds": ["layers"],
               "names": ["old"]}),
    );
    assert_eq!(purged["count"], 1, "{purged}");
    assert_eq!(purged["removed"]["layers"][0]["name"], "Old");
    assert_eq!(undo_label(&doc), "Purge Drawing1");
    let names = layer_names(&doc);
    assert!(!names.contains(&"Old".to_owned()) && names.contains(&"Older".to_owned()));

    // Every named kind: Older and the unused line types go; Hidden, which
    // the view freezes, and Walls stay.
    let purged = command(&mut doc, json!({"cmd": "drafting_purge", "drawing": "D1"}));
    assert!(
        purged["removed"]["layers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["name"] == "Older"),
        "{purged}"
    );
    let names = layer_names(&doc);
    for kept in ["0", "Walls", "Hidden"] {
        assert!(names.contains(&kept.to_owned()), "{kept}: {names:?}");
    }
    assert!(!names.contains(&"Older".to_owned()));

    // Nothing left: no undo step.
    let label = undo_label(&doc);
    let purged = command(&mut doc, json!({"cmd": "drafting_purge", "drawing": "D1"}));
    assert_eq!(purged["count"], 0);
    assert_eq!(undo_label(&doc), label);
    let error = refused(
        &mut doc,
        json!({"cmd": "drafting_purge", "drawing": "D1", "kinds": []}),
    );
    assert!(error.contains("needs a kind"), "{error}");
}

#[test]
fn the_command_line_purge_reports_and_keeps_a_frozen_layer() {
    let mut doc = design();
    // A name typed purges that one alone.
    typed(&mut doc, "pu");
    typed(&mut doc, "layers");
    let r = typed(&mut doc, "old");
    assert_eq!(r["message"], "Purged 1 unused item.", "{r}");
    assert!(layer_names(&doc).contains(&"Older".to_owned()));
    command(&mut doc, json!({"cmd": "undo"}));
    let r = typed(&mut doc, "pu");
    assert_eq!(r["command"], "purge", "{r}");
    typed(&mut doc, "layers");
    let r = typed(&mut doc, "*");
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(row(&r["report"], "layers")["shown"], "2", "{r}");
    assert_eq!(row(&r["report"], "purged")["main"], true);
    assert_eq!(r["message"], "Purged 2 unused items.");
    assert_eq!(undo_label(&doc), "Purge in the model space of Drawing1");
    let names = layer_names(&doc);
    assert!(names.contains(&"Hidden".to_owned()), "{names:?}");
}

#[test]
fn audit_of_a_sound_drawing_finds_nothing_and_changes_nothing() {
    let mut doc = design();
    let before = undo_label(&doc);
    let checked = command(
        &mut doc,
        json!({"cmd": "drafting_audit", "drawing": "D1", "fix": false}),
    );
    assert_eq!(checked["count"], 0, "{checked}");
    assert_eq!(checked["fixed"], false);
    assert_eq!(checked["message"], "Audit found no defects.");
    let fixed = command(&mut doc, json!({"cmd": "drafting_audit", "drawing": "D1"}));
    assert_eq!(fixed["count"], 0, "{fixed}");
    assert_eq!(fixed["fixed"], true);
    assert_eq!(undo_label(&doc), before, "nothing fixed, no undo step");

    let r = typed(&mut doc, "audit");
    assert_eq!(r["prompt"]["prompt"], "Fix the defects found?", "{r}");
    let r = typed(&mut doc, "n");
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(row(&r["report"], "defects")["shown"], "0");
    assert_eq!(undo_label(&doc), before);
}

#[test]
fn overkill_erases_duplicates_and_combines_overlaps() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "layer": "Walls", "start": [0, 0], "end": [100, 0]},
            {"type": "LINE", "layer": "Walls", "start": [80, 0], "end": [150, 0]},
            {"type": "LINE", "layer": "Walls", "start": [150, 0], "end": [200, 0]}
        ]}),
    );
    let all = handles(&doc);
    assert_eq!(all.len(), 4);
    let error = refused(
        &mut doc,
        json!({"cmd": "drafting_overkill", "drawing": "D1", "handles": ["FFFFF"]}),
    );
    assert!(error.contains("has no entity"), "{error}");
    let done = command(
        &mut doc,
        json!({"cmd": "drafting_overkill", "drawing": "D1"}),
    );
    assert_eq!(done["duplicates"], json!([all[1]]), "{done}");
    assert_eq!(done["combined"], json!([all[2]]), "{done}");
    assert_eq!(done["changed"], json!([all[0]]), "{done}");
    assert_eq!(undo_label(&doc), "Overkill in the model space of Drawing1");
    assert_eq!(handles(&doc), [all[0].clone(), all[3].clone()]);

    // End to end as well: the last line joins the first.
    let done = command(
        &mut doc,
        json!({"cmd": "drafting_overkill", "drawing": "D1", "end_to_end": true,
               "tolerance": 0.001, "ignore": ["color"]}),
    );
    assert_eq!(done["combined"], json!([all[3]]), "{done}");
    assert_eq!(handles(&doc), [all[0].clone()]);
}
