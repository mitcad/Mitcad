// SPDX-License-Identifier: MIT
//! A design without components linked in a row keeps its sketches
//! (mitcad#4271, follow-up of mitcad#4254) with the mock kernel. The source
//! is a bar as long as its option Length, with the presets Short (300 mm,
//! the default) and Long; its body is extruded from a sketch the extrude
//! uses (and so hidden), and with `guide` a second sketch Guide, a
//! rectangle as long as the bar that no feature uses (and so shown).
//!
//! - Linked in a row (a derived part, `link_options` in the `components`
//!   query) it brings its sketches as linked whole (mitcad#3800): the same
//!   linked features, names and light bulbs, Guide in the row's length.
//! - Update Link of the changed file, Edit Options to another row and a
//!   parameter of this design that a bound value uses read Guide again in
//!   place (the same feature), in the new length; undo gives the old one.
//! - A design whose sketches are all used and hidden brings its bodies
//!   only, as linked whole.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, ValueInput};
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    doc.command(&text)
        .map(|answer| serde_json::from_str(&answer).unwrap())
        .unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// The bar (see the module docs), its preset Long `long` mm long; with
/// `guide` its sketch Guide. Returns the design and Guide's uid in it.
fn bar(long: f64, guide: bool) -> (Document<MockKernel>, Option<FeatureUid>) {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Length", "expression": "300 mm",
               "min": "100 mm", "max": "1000 mm"}),
    );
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
    let guide = guide.then(|| {
        let uid = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        doc.add_rectangle(
            uid,
            [0.0, 30.0],
            &ValueInput::Name("Length".into()),
            &num(5.0),
        )
        .unwrap();
        run(
            &mut doc,
            json!({"cmd": "rename_feature", "uid": uid, "name": "Guide"}),
        );
        uid
    });
    run(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Length"], "closed": false, "default": "Short",
            "rows": [{"name": "Short", "values": {"Length": "300 mm"}},
                     {"name": "Long", "values": {"Length": format!("{long} mm")}}]}}),
    );
    (doc, guide)
}

/// The bar written to `file`: Guide's uid in it.
fn write_bar(file: &Path, long: f64, guide: bool) -> Option<FeatureUid> {
    let (doc, uid) = bar(long, guide);
    std::fs::write(file, doc.to_json()).unwrap();
    uid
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

/// The linked features after the component's base or derived part: kind,
/// name and light bulb each, from its link's record.
fn linked_features(
    doc: &Document<MockKernel>,
    linked: ComponentUid,
) -> Vec<(String, String, Option<bool>)> {
    let link = doc
        .assembly()
        .component(linked)
        .unwrap()
        .link
        .clone()
        .unwrap();
    link.references
        .map(|r| r.items)
        .unwrap_or_default()
        .iter()
        .map(|r| {
            let f = doc.feature(r.feature).expect("a linked feature");
            (
                f.def.type_name().to_owned(),
                f.name.clone(),
                doc.feature_shown(f.uid),
            )
        })
        .collect()
}

/// The linked feature standing for the design's feature `source`.
fn linked_of(doc: &Document<MockKernel>, linked: ComponentUid, source: FeatureUid) -> FeatureUid {
    let link = doc
        .assembly()
        .component(linked)
        .unwrap()
        .link
        .clone()
        .unwrap();
    link.references
        .expect("linked with its sketches")
        .items
        .iter()
        .find(|r| r.source == source)
        .map(|r| r.feature)
        .expect("the design's sketch linked")
}

/// How far the linked sketch `sketch` reaches along its x axis: the
/// length of Guide's rectangle where the design solved it.
fn reach(doc: &Document<MockKernel>, sketch: FeatureUid) -> f64 {
    let Some(FeatureDef::Sketch(def)) = doc.feature(sketch).map(|f| &f.def) else {
        panic!("{sketch} is not a sketch");
    };
    def.entities
        .iter()
        .filter_map(|e| match &e.kind {
            mitcad_model::sketch::EntityKind::Point { at } => Some(at[0]),
            _ => None,
        })
        .fold(f64::MIN, f64::max)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn a_design_without_components_keeps_its_sketches_linked_in_a_row() {
    let dir = mitcad_model::testing::unique_temp_dir("4271-row");
    let guide = write_bar(&dir.join("bar.mitcad"), 450.0, true).unwrap();

    // Linked whole (mitcad#3800): what the row's link is to match.
    let mut whole = Document::new(MockKernel::default());
    let reply = run(
        &mut whole,
        json!({"cmd": "insert_component", "path": "bar.mitcad", "base": base(&dir),
               "link": true}),
    );
    let expected = linked_features(&whole, component(&reply));
    assert_eq!(expected.len(), 2, "{expected:?}");
    assert!(
        expected.contains(&("sketch".to_owned(), "Guide".to_owned(), Some(true))),
        "{expected:?}"
    );

    // Linked in the row Long: a derived part with the same sketches.
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "bar.mitcad", "base": base(&dir),
               "link": true, "config": "Long"}),
    );
    let linked = component(&reply);
    assert!(!doc.component_bodies(linked).is_empty(), "{reply}");
    let entry = listed(&doc, linked);
    assert_eq!(entry["link_tree"], Value::Null, "{entry}");
    assert_eq!(entry["link_options"]["config"], "Long", "{entry}");
    assert_eq!(entry["link_options"]["row"], "Long", "{entry}");
    let link = doc
        .assembly()
        .component(linked)
        .unwrap()
        .link
        .clone()
        .unwrap();
    assert!(matches!(
        doc.feature(link.feature).unwrap().def,
        FeatureDef::DerivedPart(_)
    ));
    assert_eq!(linked_features(&doc, linked), expected);
    let sketch = linked_of(&doc, linked, guide);
    assert!(near(reach(&doc, sketch), 450.0), "{}", reach(&doc, sketch));
    assert!(doc.status(sketch).is_some_and(|s| s.is_ok()));

    // The file changed: Update Link reads Guide again, in place.
    write_bar(&dir.join("bar.mitcad"), 600.0, true);
    let updated = run(
        &mut doc,
        json!({"cmd": "update_link", "component": linked.to_string(), "base": base(&dir)}),
    );
    assert_eq!(updated["updated"], json!([linked.to_string()]), "{updated}");
    assert_eq!(linked_of(&doc, linked, guide), sketch);
    assert!(near(reach(&doc, sketch), 600.0), "{}", reach(&doc, sketch));

    // Edit Options to Short: Guide follows the row.
    let changed = run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": linked.to_string(),
               "config": "Short"}),
    );
    assert_eq!(component(&changed), linked, "{changed}");
    let entry = listed(&doc, linked);
    assert_eq!(entry["link_options"]["config"], "Short", "{entry}");
    assert_eq!(entry["link_options"]["row"], "Short", "{entry}");
    assert_eq!(linked_of(&doc, linked, guide), sketch);
    assert_eq!(linked_features(&doc, linked), expected);
    assert!(near(reach(&doc, sketch), 300.0), "{}", reach(&doc, sketch));

    // Undo: the row and Guide as they were.
    run(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(listed(&doc, linked)["link_options"]["config"], "Long");
    assert!(near(reach(&doc, sketch), 600.0), "{}", reach(&doc, sketch));
}

#[test]
fn a_bound_value_reads_the_sketches_again_when_the_parameter_changes() {
    let dir = mitcad_model::testing::unique_temp_dir("4271-bound");
    let guide = write_bar(&dir.join("bar.mitcad"), 450.0, true).unwrap();
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Rail", "expression": "400 mm"}),
    );
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "bar.mitcad", "base": base(&dir),
               "link": true, "config": "Long", "parameters": {"Length": "Rail"}}),
    );
    let linked = component(&reply);
    let sketch = linked_of(&doc, linked, guide);
    assert!(near(reach(&doc, sketch), 400.0), "{}", reach(&doc, sketch));
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Rail", "expression": "500 mm"}),
    );
    assert_eq!(linked_of(&doc, linked, guide), sketch);
    assert!(near(reach(&doc, sketch), 500.0), "{}", reach(&doc, sketch));
}

#[test]
fn a_design_whose_sketches_are_all_used_brings_its_bodies_only_in_a_row() {
    let dir = mitcad_model::testing::unique_temp_dir("4271-hidden");
    write_bar(&dir.join("bar.mitcad"), 450.0, false);
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "bar.mitcad", "base": base(&dir),
               "link": true, "config": "Long"}),
    );
    let linked = component(&reply);
    assert!(!doc.component_bodies(linked).is_empty(), "{reply}");
    let link = doc
        .assembly()
        .component(linked)
        .unwrap()
        .link
        .clone()
        .unwrap();
    assert_eq!(link.references, None);
    // Another row changes nothing of that.
    run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": linked.to_string(),
               "config": "Short"}),
    );
    let link = doc
        .assembly()
        .component(linked)
        .unwrap()
        .link
        .clone()
        .unwrap();
    assert_eq!(link.references, None);
}
