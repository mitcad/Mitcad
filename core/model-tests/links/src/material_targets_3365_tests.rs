// SPDX-License-Identifier: MIT
//! The `material_targets` query (mitcad#3365, GitHub mitcad/Mitcad#1131)
//! with the mock kernel: what a Material pick on a component changes.
//!
//! A component stands for the bodies it owns directly, hidden ones too,
//! never those of its child components; the answer says whether they agree
//! and which carry a material binding. A Material pick then assigns every
//! one in one undo step, and Undo brings the earlier assignments and
//! bindings back. A linked design's bodies say what their source gives
//! them and whether a material set in the assembly overrides it; the
//! override stays through Update Link while the other bodies follow the
//! source. Under the Assembly policy at the root the answer says that
//! linked materials are edited in their source.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::ComponentUid;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FileFormat, InsertOptions};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&text).unwrap()
}

/// A block of 10 × 10 × 5 at x = `x` in the active component.
fn block(doc: &mut Document<MockKernel>, x: f64) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [x, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

fn targets(doc: &Document<MockKernel>, component: &Value) -> Value {
    query(
        doc,
        json!({"query": "material_targets", "component": component}),
    )
}

fn uids(answer: &Value) -> Vec<String> {
    answer["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["uid"].as_str().unwrap().to_owned())
        .collect()
}

/// A material's name by its id.
fn name_of(doc: &Document<MockKernel>, id: &str) -> String {
    doc.material(id).unwrap().name.clone()
}

#[test]
fn a_component_stands_for_the_bodies_it_owns() {
    let mut doc = Document::new(MockKernel::default());
    // A bracket of two blocks, one of them hidden, with an insert of one
    // block placed inside it.
    let bracket = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bracket"}),
    )["component"]
        .clone();
    block(&mut doc, 0.0);
    block(&mut doc, 20.0);
    let insert = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Insert"}),
    )["component"]
        .clone();
    block(&mut doc, 40.0);
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let answer = targets(&doc, &bracket);
    let bodies = uids(&answer);
    assert_eq!(bodies.len(), 2, "{answer}");
    let inserts = uids(&targets(&doc, &insert));
    assert_eq!(inserts.len(), 1);
    assert!(!bodies.contains(&inserts[0]), "{answer}");
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": bodies[1], "visible": false}),
    );
    let answer = targets(&doc, &bracket);
    assert_eq!(uids(&answer), bodies, "a hidden body stays a target");
    assert_eq!(answer["bodies"][1]["visible"], false);
    // No material anywhere: they agree on none.
    assert_eq!(answer["mixed"], false);
    assert_eq!(answer["shared"], Value::Null);
    assert_eq!(answer["source_edits"], false);
    assert_eq!(answer["bodies"][0]["source"], "default");

    // Two materials, one of them bound to an expression: mixed.
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": bodies[0], "material": "pla"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": bodies[1], "expression": "'aluminum'"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": inserts[0], "material": "abs"}),
    );
    let answer = targets(&doc, &bracket);
    assert_eq!(answer["mixed"], true, "{answer}");
    assert_eq!(answer["shared"], Value::Null);
    assert_eq!(answer["bindings"], 1);
    assert_eq!(answer["bodies"][0]["material"], "pla");
    assert_eq!(answer["bodies"][0]["material_name"], name_of(&doc, "pla"));
    assert_eq!(answer["bodies"][0]["source"], "body");
    assert_eq!(answer["bodies"][1]["expression"], "'aluminum'");
    assert_eq!(answer["bodies"][1]["material"], "aluminum");

    // The Material pick: every body of the bracket in one undo step, as
    // the application runs it (its commands, then `merge_undo`), the
    // binding replaced; the insert keeps its own.
    let depth = doc.undo_depth();
    command(
        &mut doc,
        json!([
            {"cmd": "set_body_material", "uid": bodies[0], "material": "abs", "appearance": "replace"},
            {"cmd": "set_body_material", "uid": bodies[1], "material": "abs", "appearance": "replace"},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "merge_undo", "depth": depth, "label": "Material"}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    let answer = targets(&doc, &bracket);
    assert_eq!(answer["mixed"], false, "{answer}");
    assert_eq!(answer["shared"], "abs");
    assert_eq!(answer["bindings"], 0);
    assert_eq!(targets(&doc, &insert)["shared"], "abs");
    // Undo brings both assignments back, the binding too.
    command(&mut doc, json!({"cmd": "undo"}));
    let answer = targets(&doc, &bracket);
    assert_eq!(answer["bodies"][0]["material"], "pla", "{answer}");
    assert_eq!(answer["bodies"][1]["expression"], "'aluminum'");
    assert_eq!(answer["bindings"], 1);

    // The component's default stays what it was: the bodies' own come
    // first, a new body takes the default.
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": bracket, "material": "steel"}),
    );
    let answer = targets(&doc, &bracket);
    assert_eq!(answer["default"], "steel");
    assert_eq!(answer["bodies"][0]["material"], "pla");

    // A component of no bodies of its own: no targets, its default kept.
    let empty = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Empty"}),
    )["component"]
        .clone();
    let answer = targets(&doc, &empty);
    assert_eq!(uids(&answer), Vec::<String>::new());
    assert_eq!(answer["mixed"], false);

    // Bodies asked for by their uids, each once.
    let answer = query(
        &doc,
        json!({"query": "material_targets", "bodies": [bodies[0], bodies[0], inserts[0]]}),
    );
    assert_eq!(uids(&answer), vec![bodies[0].clone(), inserts[0].clone()]);
    assert_eq!(answer["mixed"], true);
}

/// The source design: two blocks, the first made of `own`, the second of
/// the design's default material `Test birch`.
fn source(own: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    block(&mut doc, 0.0);
    block(&mut doc, 20.0);
    for (id, name, density) in [
        ("test_nylon", "Test nylon", 1.14),
        ("test_water", "Test water", 1.0),
        ("test_birch", "Test birch", 0.63),
    ] {
        command(
            &mut doc,
            json!({"cmd": "create_material", "id": id, "name": name, "density": density}),
        );
    }
    let mut blocks = doc.component_bodies(ComponentUid::ROOT);
    blocks.sort();
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": blocks[0].to_string(), "material": own}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": "test_birch"}),
    );
    doc
}

fn save_source(dir: &Path, own: &str) {
    source(own)
        .save_file(&dir.join("parts").join("block.mitcad"), FileFormat::Auto)
        .unwrap();
}

fn saved_source(name: &str) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    save_source(&dir, "test_nylon");
    dir
}

#[test]
fn a_linked_designs_bodies_show_what_their_source_gives() {
    let dir = saved_source("material-targets-3365");
    let mut doc = Document::new(MockKernel::default());
    let options = InsertOptions {
        link: true,
        base: Some(dir.clone()),
        ..InsertOptions::default()
    };
    let (linked, _) = doc
        .insert_component("parts/block.mitcad", &options)
        .unwrap();
    let component = json!(linked);
    let answer = targets(&doc, &component);
    assert_eq!(uids(&answer).len(), 2, "{answer}");
    assert_eq!(answer["source_link"], component);
    assert_eq!(answer["overrides"], 0);
    assert_eq!(answer["source_edits"], false, "a new design is Hybrid");
    for (row, name) in answer["bodies"]
        .as_array()
        .unwrap()
        .iter()
        .zip(["Test nylon", "Test birch"])
    {
        assert_eq!(row["linked"], component, "{row}");
        assert_eq!(row["given_name"], name, "{row}");
        assert_eq!(row["given"], row["material"], "{row}");
        assert_eq!(row["override"], false, "{row}");
    }
    assert_eq!(answer["mixed"], true);

    // A material set on a linked body here overrides its source's.
    let bodies = uids(&answer);
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": bodies[0], "material": "aluminum"}),
    );
    let answer = targets(&doc, &component);
    assert_eq!(answer["overrides"], 1, "{answer}");
    assert_eq!(answer["bodies"][0]["override"], true);
    assert_eq!(answer["bodies"][0]["material"], "aluminum");
    assert_eq!(answer["bodies"][0]["given_name"], "Test nylon");

    // The source's first block is made of water now; Update Link: the
    // override stays and shows what the source gives, the other body
    // follows the source as it did.
    save_source(&dir, "test_water");
    doc.update_links(Some(&dir)).unwrap();
    let answer = targets(&doc, &component);
    assert_eq!(answer["bodies"][0]["material"], "aluminum", "{answer}");
    assert_eq!(answer["bodies"][0]["given_name"], "Test water");
    assert_eq!(answer["bodies"][0]["override"], true);
    assert_eq!(answer["bodies"][1]["given_name"], "Test birch");
    assert_eq!(answer["bodies"][1]["override"], false);

    // Clearing the override: the body takes what its source gives at the
    // next reading of the link.
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": bodies[0],
               "material": answer["bodies"][0]["given"]}),
    );
    let answer = targets(&doc, &component);
    assert_eq!(answer["overrides"], 0, "{answer}");
    assert_eq!(
        answer["bodies"][0]["material_name"], "Test water",
        "{answer}"
    );

    // Under the Assembly policy at the root, the source edits them.
    command(
        &mut doc,
        json!({"cmd": "set_policy", "component": "C0", "preset": "assembly"}),
    );
    assert_eq!(targets(&doc, &component)["source_edits"], true);
    // Saved and opened again, the answer is the same.
    let saved = dir.join("holder.mitcad");
    doc.save_file(&saved, FileFormat::Auto).unwrap();
    let text = std::fs::read_to_string(&saved).unwrap();
    let mut again = Document::from_json_at(&text, &saved, MockKernel::default()).unwrap();
    again.recompute();
    let reopened = targets(&again, &component);
    assert_eq!(reopened["source_edits"], true);
    assert_eq!(reopened["bodies"], targets(&doc, &component)["bodies"]);
}
