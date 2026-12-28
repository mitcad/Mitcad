// SPDX-License-Identifier: MIT
//! The faces of a linked design followed by their names in the design
//! (mitcad#3643) with the mock kernel, which neither lists faces' names nor
//! measures them: what a linked body records of where it comes from, a link
//! saved before that record getting it from its unchanged file when the
//! design opens (not from Update Link, which changes only what changed),
//! Re-attach's proposed face, and an Update Link asked to hold when it would
//! leave items broken. How faces are found by their names is
//! `linked_faces.rs`'s unit tests; the reported board with the kernel is
//! `cli.link_face_names_reported`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, LinkedSource, SketchPlane};
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FileFormat, InsertOptions};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = doc.command(&command.to_string()).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// A design of two blocks, the second `length` long.
fn source(length: f64) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (x, long) in [(0.0, 10.0), (20.0, length)] {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [x, 0.0], &num(long), &num(10.0))
            .unwrap()
            .region;
        doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
            .unwrap();
    }
    doc
}

/// A folder with the design saved as `parts/blocks.mitcad`.
fn saved_source(name: &str) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    save_source(&dir, 10.0);
    dir
}

fn save_source(dir: &Path, length: f64) {
    source(length)
        .save_file(&dir.join("parts").join("blocks.mitcad"), FileFormat::Auto)
        .unwrap();
}

fn linked(dir: &Path) -> (Document<MockKernel>, ComponentUid) {
    let mut doc = Document::new(MockKernel::default());
    let options = InsertOptions {
        link: true,
        base: Some(dir.to_path_buf()),
        ..InsertOptions::default()
    };
    let (component, _) = doc
        .insert_component("parts/blocks.mitcad", &options)
        .unwrap();
    (doc, component)
}

/// The linked component's base feature.
fn base_feature(doc: &Document<MockKernel>, component: ComponentUid) -> FeatureUid {
    doc.state()
        .assembly
        .component(component)
        .and_then(|c| c.link.as_ref())
        .map(|l| l.feature)
        .unwrap()
}

/// What each body of the base feature records of where it comes from.
fn sources(doc: &Document<MockKernel>, feature: FeatureUid) -> Vec<Option<LinkedSource>> {
    doc.state()
        .features
        .iter()
        .find(|f| f.uid == feature)
        .map(|f| match &f.def {
            FeatureDef::Base(base) => base.bodies.iter().map(|b| b.source.clone()).collect(),
            _ => Vec::new(),
        })
        .unwrap()
}

#[test]
fn a_linked_body_records_where_it_comes_from_and_an_older_link_gets_it_once() {
    let dir = saved_source("linked-face-names-record");
    let (doc, component) = linked(&dir);
    let feature = base_feature(&doc, component);
    let recorded = sources(&doc, feature);
    assert_eq!(recorded.len(), 2, "{recorded:?}");
    // Each its own body of the design (the mock kernel lists no names).
    let bodies: Vec<String> = recorded
        .iter()
        .map(|s| s.as_ref().expect("a record").body.clone())
        .collect();
    assert_eq!(bodies.len(), 2);
    assert_ne!(bodies[0], bodies[1], "{bodies:?}");
    assert!(bodies.iter().all(|b| b.contains(".b")), "{bodies:?}");

    // Saved and read again, the record stays.
    let saved = dir.join("holder.mitcad");
    doc.save_file(&saved, FileFormat::Auto).unwrap();
    let text = std::fs::read_to_string(&saved).unwrap();
    let again = Document::from_json_at(&text, &saved, MockKernel::default()).unwrap();
    assert_eq!(sources(&again, feature), recorded);

    // The same design as one saved before the record.
    let mut state = doc.state().clone();
    for f in &mut state.features {
        if let FeatureDef::Base(base) = &mut Arc::make_mut(f).def {
            for body in &mut base.bodies {
                body.source = None;
            }
        }
    }
    let mut old = Document::from_state(MockKernel::default(), state.clone());
    old.recompute();
    // Update Link changes only what changed: nothing here, no undo step.
    let done = old.update_link(Some(component), Some(&dir)).unwrap();
    assert!(done.updated.is_empty(), "{done:?}");
    assert!(sources(&old, feature).iter().all(Option::is_none));
    // Opened, its unchanged file gives the record, saying nothing.
    let mut opened = Document::from_state(MockKernel::default(), state);
    opened.recompute();
    let messages = opened.update_links(Some(&dir)).unwrap();
    assert_eq!(messages, Vec::<String>::new());
    assert_eq!(sources(&opened, feature), recorded);
    // Once: the next opening has nothing to do.
    let done = opened.update_links_done(Some(&dir)).unwrap();
    assert!(done.updated.is_empty(), "{done:?}");
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn update_link_asked_to_hold_changes_the_design_when_nothing_breaks() {
    let dir = saved_source("linked-face-names-hold");
    let (mut doc, component) = linked(&dir);
    save_source(&dir, 30.0);
    // The mock kernel cannot tell a face from another: nothing is broken,
    // so the update is made, as without the question.
    let depth = doc.undo_depth();
    let answer = command(
        &mut doc,
        json!({"cmd": "update_link", "component": component.to_string(),
               "base": dir.to_string_lossy(), "hold_if_breaking": true}),
    );
    assert_eq!(answer["held"], json!(false), "{answer}");
    assert_eq!(answer["broken"], json!([]), "{answer}");
    assert_eq!(answer["updated"], json!([component]), "{answer}");
    // Made in one undo step: the link has read the file as it is now.
    assert_eq!(doc.undo_depth(), depth + 1);
    let links = query(
        &doc,
        json!({"query": "links", "base": dir.to_string_lossy()}),
    );
    let link = links["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["component"] == json!(component))
        .unwrap_or_else(|| panic!("no link of {component}: {links}"));
    assert_eq!(link["changed"], json!(false), "{links}");
    assert_eq!(link["problem"], Value::Null, "{links}");
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn reattach_proposes_the_face_at_its_place_only_where_the_link_proposed_one() {
    let dir = saved_source("linked-face-names-proposal");
    let (doc, component) = linked(&dir);
    let feature = base_feature(&doc, component);
    let marker = |j: u32| format!("{feature}:replaced({feature}:import({j}))");
    let face = |j: u32| format!("{feature}:import({j})");
    // As a read of the changed file leaves it: face 3 proposed for the
    // face it could not find.
    let mut state = doc.state().clone();
    for f in &mut state.features {
        if f.uid != feature {
            continue;
        }
        if let FeatureDef::Base(base) = &mut Arc::make_mut(f).def {
            base.bodies[0].source.as_mut().unwrap().proposed.insert(3);
        }
    }
    let proposed = Document::from_state(MockKernel::default(), state);
    let pick = json!({"body": format!("{feature}.b0"), "face": marker(3)});
    let answer = query(
        &proposed,
        json!({"query": "reattach_proposal", "pick": pick}),
    );
    assert_eq!(
        answer["pick"],
        json!({"body": format!("{feature}.b0"), "face": face(3)}),
        "{answer}"
    );
    // Inside an edge's name too, the other face kept.
    let edge = format!("E{{{}|{}}}", face(1), marker(3));
    let answer = query(
        &proposed,
        json!({"query": "reattach_proposal", "pick": {"edge": edge}}),
    );
    let renamed = answer["pick"]["edge"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(
        renamed.contains(&face(3)) && renamed.contains(&face(1)) && !renamed.contains(":replaced("),
        "{answer}"
    );
    // A face not proposed, or a reference without a gone face: none.
    for pick in [json!({"face": marker(4)}), json!({"face": face(2)})] {
        let answer = query(
            &proposed,
            json!({"query": "reattach_proposal", "pick": pick}),
        );
        assert_eq!(answer["pick"], Value::Null, "{answer}");
    }
    // Use Proposed on a feature that names no face marked gone is refused
    // in words, nothing changed.
    let mut proposed = proposed;
    let refused = proposed
        .command(&json!({"cmd": "reattach_feature", "uid": feature.to_string()}).to_string())
        .unwrap_err()
        .to_string();
    assert!(refused.contains("pick it again"), "{refused}");
    mitcad_model::testing::remove_temp(&dir);
}
