// SPDX-License-Identifier: MIT
//! Insert Component's configuration row in every linked route
//! (mitcad#4254) with the mock kernel. The source is a bar as long as its
//! option Length, with the presets Short (300 mm, the default) and Long;
//! its body is in the root (no components) or in a component Rail.
//!
//! - A design without components offers its rows (`link_parts`), is
//!   linked with options in the row chosen, and the `components` query
//!   says that row in `link_options` as for a design with components;
//!   Update Link reads the changed file in the same row.
//! - Copy into the Project and Link in a row, with and without
//!   components: the copy is linked in that row and later updates come
//!   from the copy, not from the file outside.
//! - The rows alone (`rows_only`, mitcad#6373): a design without rows or
//!   with components is not evaluated, one with rows and no components is.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ValueInput};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// The bar (see the module docs), its preset Long `long` mm long; its body
/// in a component Rail when `rail`.
fn bar(long: f64, rail: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Length", "expression": "300 mm",
               "min": "100 mm", "max": "1000 mm"}),
    );
    let made: Option<OccurrenceUid> = rail.then(|| {
        doc.create_component(Some("Rail"), Transform::translation([0.0, 0.0, 0.0]), true)
            .unwrap()
            .1
    });
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &ValueInput::Name("Length".into()),
            &num(20.0),
        )
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 10.0, "new_body", &[]), None)
        .unwrap();
    if made.is_some() {
        doc.activate_component(ComponentUid::ROOT).unwrap();
    }
    run(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Length"], "closed": false, "default": "Short",
            "rows": [{"name": "Short", "values": {"Length": "300 mm"}},
                     {"name": "Long", "values": {"Length": format!("{long} mm")}}]}}),
    );
    doc
}

/// The bar written to `file`.
fn write_bar(file: &Path, long: f64, rail: bool) {
    std::fs::write(file, bar(long, rail).to_json()).unwrap();
}

fn component(reply: &Value) -> ComponentUid {
    reply["component"].as_str().unwrap().parse().unwrap()
}

/// The `components` query's entry of `uid`.
fn listed(doc: &Document<MockKernel>, uid: ComponentUid) -> Value {
    query(doc, json!({"query": "components"}))["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["uid"] == json!(uid.to_string()))
        .cloned()
        .unwrap()
}

/// Update Link of `linked`: the components it read again.
fn update(doc: &mut Document<MockKernel>, linked: ComponentUid, dir: &Path) -> Vec<String> {
    let reply = run(
        doc,
        json!({"cmd": "update_link", "component": linked.to_string(), "base": base(dir)}),
    );
    reply["updated"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// A project with a designs folder (the holder's folder): the project's
/// folder and the designs folder.
fn project(name: &str) -> (PathBuf, PathBuf) {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let project = dir.join("project");
    mitcad_model::Project::init(&project).unwrap();
    let designs = project.join("designs");
    std::fs::create_dir_all(&designs).unwrap();
    (project, designs)
}

#[test]
fn a_design_without_components_is_linked_in_the_row_chosen_and_follows_its_file() {
    let dir = mitcad_model::testing::unique_temp_dir("4254-plain");
    write_bar(&dir.join("bar.mitcad"), 450.0, false);
    let mut doc = Document::new(MockKernel::default());
    // What Insert Component offers: the rows of a design with bodies and
    // no components.
    let offered = query(
        &doc,
        json!({"query": "link_parts", "path": "bar.mitcad", "base": base(&dir)}),
    );
    assert_eq!(offered["occurrences"], json!([]), "{offered}");
    assert_eq!(
        offered["bodies"].as_array().map(Vec::len),
        Some(1),
        "{offered}"
    );
    assert_eq!(offered["rows"], json!(["Short", "Long"]), "{offered}");
    assert_eq!(offered["default_row"], "Short", "{offered}");
    assert_eq!(offered["closed"], false, "{offered}");
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "bar.mitcad", "base": base(&dir),
               "link": true, "config": "Long"}),
    );
    let linked = component(&reply);
    assert!(!doc.component_bodies(linked).is_empty(), "{reply}");
    let entry = listed(&doc, linked);
    assert!(
        entry["link"]
            .as_str()
            .is_some_and(|l| l.ends_with("bar.mitcad")),
        "{entry}"
    );
    // A derived part of the file, not a tree; its row said as a tree's.
    assert_eq!(entry["link_tree"], Value::Null, "{entry}");
    let options = entry["link_options"].clone();
    assert_eq!(options["config"], "Long", "{entry}");
    assert_eq!(options["row"], "Long", "{entry}");
    assert_eq!(options["closed"], false, "{entry}");
    assert_eq!(options["error"], Value::Null, "{entry}");

    // Unchanged: nothing read again. The file changed: Update Link reads
    // it, in the same row.
    assert!(update(&mut doc, linked, &dir).is_empty());
    write_bar(&dir.join("bar.mitcad"), 600.0, false);
    assert_eq!(update(&mut doc, linked, &dir), [linked.to_string()]);
    let options = listed(&doc, linked)["link_options"].clone();
    assert_eq!(options["config"], "Long", "{options}");
    assert_eq!(options["row"], "Long", "{options}");
}

#[test]
fn a_design_without_components_or_rows_is_linked_plainly_as_before() {
    let dir = mitcad_model::testing::unique_temp_dir("4254-no-rows");
    let mut source = Document::new(MockKernel::default());
    let sketch = source.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = source
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    source
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    std::fs::write(dir.join("plain.mitcad"), source.to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let offered = query(
        &doc,
        json!({"query": "link_parts", "path": "plain.mitcad", "base": base(&dir)}),
    );
    assert_eq!(offered["rows"], json!([]), "{offered}");
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "plain.mitcad", "base": base(&dir),
               "link": true}),
    );
    let entry = listed(&doc, component(&reply));
    assert_eq!(entry["link_options"], Value::Null, "{entry}");
}

/// What Insert Component asks before its dialog (mitcad#6373): the rows
/// are the same as with the whole read, and the design is evaluated only
/// when they depend on its bodies.
#[test]
fn the_rows_alone_are_read_without_evaluating_the_design() {
    let dir = mitcad_model::testing::unique_temp_dir("6373-rows-only");
    // The reported design: a parameter and two sketches in a component, no
    // bodies and no rows.
    let mut sketches = Document::new(MockKernel::default());
    run(
        &mut sketches,
        json!({"cmd": "add_parameter", "name": "Pipe", "expression": "25.7 mm"}),
    );
    sketches
        .create_component(
            Some("Common"),
            Transform::translation([0.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
    for plane in [SketchPlane::Xz, SketchPlane::Xy] {
        let sketch = sketches.add_sketch(plane).unwrap().uid;
        sketches
            .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
            .unwrap();
    }
    std::fs::write(dir.join("sketches.mitcad"), sketches.to_json()).unwrap();
    write_bar(&dir.join("rail.mitcad"), 450.0, true);
    write_bar(&dir.join("bar.mitcad"), 450.0, false);

    let doc = Document::new(MockKernel::default());
    for (file, evaluated) in [
        ("sketches.mitcad", false),
        ("rail.mitcad", false),
        ("bar.mitcad", true),
    ] {
        let ask = |rows_only: bool| {
            query(
                &doc,
                json!({"query": "link_parts", "path": file, "base": base(&dir),
                       "rows_only": rows_only}),
            )
        };
        let whole = ask(false);
        let rows = ask(true);
        assert!(whole["bodies"].is_array(), "{file}: {whole}");
        if evaluated {
            assert_eq!(rows["bodies"], whole["bodies"], "{file}");
        } else {
            assert_eq!(rows["bodies"], Value::Null, "{file}");
        }
        for key in ["file", "occurrences", "rows", "default_row", "closed"] {
            assert_eq!(rows[key], whole[key], "{file}: {key}");
        }
    }
}

#[test]
fn the_copy_into_the_project_is_linked_in_the_row_chosen_and_updates_come_from_it() {
    for rail in [false, true] {
        let outside = mitcad_model::testing::unique_temp_dir("4254-outside");
        let file = outside.join("bar.mitcad");
        write_bar(&file, 450.0, rail);
        let (project, designs) = project("4254-project");
        let mut doc = Document::new(MockKernel::default());
        // The rows the dialog offers: from the file outside, nothing
        // copied yet.
        let offered = query(
            &doc,
            json!({"query": "link_parts", "path": file.to_string_lossy(), "base": base(&designs)}),
        );
        assert_eq!(offered["rows"], json!(["Short", "Long"]), "{offered}");
        assert!(!project.join("parts").exists());
        let reply = run(
            &mut doc,
            json!({"cmd": "insert_component", "path": file.to_string_lossy(),
                   "base": base(&designs), "link": true, "copy_into_project": true,
                   "config": "Long"}),
        );
        let copy = project.join("parts").join("bar.mitcad");
        assert_eq!(
            reply["copied"],
            json!([{"from": file.to_string_lossy(), "to": copy.to_string_lossy()}]),
            "{reply}"
        );
        let linked = component(&reply);
        let entry = listed(&doc, linked);
        assert_eq!(entry["link"], "../parts/bar.mitcad", "{entry}");
        // With components a tree; without, a derived part of the copy.
        let tree = if rail { json!(true) } else { Value::Null };
        assert_eq!(entry["link_tree"], tree, "{entry}");
        assert_eq!(entry["link_options"]["config"], "Long", "{entry}");
        assert_eq!(entry["link_options"]["row"], "Long", "{entry}");

        // The file outside changed: not where updates come from.
        write_bar(&file, 600.0, rail);
        assert!(update(&mut doc, linked, &designs).is_empty(), "rail {rail}");
        // The copy changed: Update Link reads it, in the same row.
        write_bar(&copy, 600.0, rail);
        assert_eq!(
            update(&mut doc, linked, &designs),
            [linked.to_string()],
            "rail {rail}"
        );
        let entry = listed(&doc, linked);
        assert_eq!(entry["link"], "../parts/bar.mitcad", "{entry}");
        assert_eq!(entry["link_options"]["row"], "Long", "{entry}");
    }
}
