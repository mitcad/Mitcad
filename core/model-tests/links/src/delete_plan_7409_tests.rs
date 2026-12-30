// SPDX-License-Identifier: MIT
//! Deleting a selection that this design can change only in part
//! (mitcad#7409, cloud report #2523), with the mock kernel: two sketches of
//! a linked design selected with two of the design's own. The `delete_plan`
//! query tells before anything changes which go, which stay and why: the
//! linked ones, one inside a linked subassembly, and an own sketch that a
//! linked component's feature uses. The features that go with the others are
//! listed once, and one needed only by a sketch that stays is not.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{ComponentUid, Document, FeatureUid, FileFormat};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn command(doc: &mut Doc, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// A sketch of a square at `x` in the active component, with its region.
fn sketch(doc: &mut Doc, x: f64, name: &str) -> (FeatureUid, String) {
    let uid = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(uid, [x, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    command(
        doc,
        json!({"cmd": "rename_feature", "uid": uid, "name": name}),
    );
    (uid, region.to_string())
}

fn block(doc: &mut Doc, x: f64) {
    let uid = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(uid, [x, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(uid, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

/// `common.mitcad`, two sketches and no body, and `sub.mitcad`, whose
/// components Bracket and Pin have a block each.
fn write_sources(dir: &Path) {
    let mut common = Document::new(MockKernel::default());
    sketch(&mut common, 0.0, "Outline");
    sketch(&mut common, 20.0, "Holes");
    common
        .save_file(&dir.join("common.mitcad"), FileFormat::Single)
        .unwrap();
    let mut sub = Document::new(MockKernel::default());
    for (name, x) in [("Bracket", 0.0), ("Pin", 30.0)] {
        sub.create_component(Some(name), Transform::IDENTITY, true)
            .unwrap();
        block(&mut sub, x);
        sub.activate_component(ComponentUid::ROOT).unwrap();
    }
    sub.save_file(&dir.join("sub.mitcad"), FileFormat::Single)
        .unwrap();
}

/// The one feature of this name.
fn feature(doc: &Doc, name: &str) -> FeatureUid {
    let found: Vec<FeatureUid> = doc
        .features()
        .filter(|f| f.name == name)
        .map(|f| f.uid)
        .collect();
    assert_eq!(found.len(), 1, "{name}: {found:?}");
    found[0]
}

fn names(list: &Value) -> Vec<&str> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect()
}

#[test]
fn a_mixed_delete_tells_what_goes_and_what_stays_before_it_runs() {
    let dir = mitcad_model::testing::unique_temp_dir("7409-plan");
    write_sources(&dir);
    let mut doc = Document::new(MockKernel::default());
    for file in ["common.mitcad", "sub.mitcad"] {
        command(
            &mut doc,
            json!({"cmd": "insert_component", "path": file, "base": dir.to_string_lossy()}),
        );
    }
    // The design's own: two sketches and one projecting both; a sketch of
    // the component Source that a feature of the component User extrudes.
    let (first, _) = sketch(&mut doc, 0.0, "First");
    let (second, _) = sketch(&mut doc, 20.0, "Second");
    let (both, _) = sketch(&mut doc, 40.0, "Both");
    for source in [first, second] {
        command(
            &mut doc,
            json!({"cmd": "sketch.project", "sketch": both, "source": {"sketch": source},
                   "linked": true}),
        );
    }
    let (_, source) = doc
        .create_component(Some("Source"), Transform::IDENTITY, true)
        .unwrap();
    let (used, region) = sketch(&mut doc, 60.0, "Used");
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, user) = doc
        .create_component(Some("User"), Transform::IDENTITY, true)
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "name": "Taken", "def": {"type": "extrude",
               "profiles": [{"sketch": used, "region": region,
                             "link": {"source": source, "target": user}}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let taken = feature(&doc, "Taken");

    // User is linked from a file: a feature this design cannot change then
    // uses the design's own sketch.
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let component = file["components"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|c| c["name"] == "User")
        .unwrap();
    component["link"] = json!({"path": "user.mitcad", "digest": "", "feature": taken});
    let mut doc = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    doc.recompute();

    // A feature inside the linked subassembly.
    let bracket = doc
        .assembly()
        .components
        .iter()
        .find(|c| c.name == "Bracket")
        .unwrap()
        .uid;
    let inner = doc.features().find(|f| f.component == bracket).unwrap().uid;
    let selected = [
        used,
        second,
        first,
        inner,
        feature(&doc, "Holes"),
        feature(&doc, "Outline"),
    ];
    let depth = doc.undo_depth();
    let plan = query(&doc, json!({"query": "delete_plan", "uids": selected}));
    assert_eq!(names(&plan["delete"]), ["First", "Second"], "{plan}");
    assert_eq!(names(&plan["dependents"]), ["Both"], "{plan}");
    let keep = plan["keep"].as_array().unwrap();
    let kept = |uid: FeatureUid| -> &Value {
        keep.iter()
            .find(|k| k["uid"] == json!(uid))
            .unwrap_or_else(|| panic!("{uid} is not kept: {plan}"))
    };
    assert_eq!(keep.len(), 4, "{plan}");
    for name in ["Outline", "Holes"] {
        let uid = feature(&doc, name);
        assert_eq!(kept(uid)["blocked_by"]["uid"], json!(uid), "{plan}");
        assert_eq!(kept(uid)["reason"], "linked", "{plan}");
        assert_eq!(kept(uid)["component_name"], "common", "{plan}");
    }
    assert_eq!(kept(inner)["reason"], "part_of_linked", "{plan}");
    assert_eq!(kept(inner)["component_name"], "Bracket", "{plan}");
    assert_eq!(kept(inner)["owner_name"], "sub", "{plan}");
    // The own sketch stays for the feature that uses it, which is listed
    // nowhere among what goes.
    assert_eq!(kept(used)["blocked_by"]["name"], "Taken", "{plan}");
    assert_eq!(kept(used)["component_name"], "User", "{plan}");
    assert_eq!(doc.undo_depth(), depth);

    // The set of a Delete (mitcad#7845) says the same of the features, and
    // keeps a component inside the linked one beside them; the command
    // deletes nothing of a set with something that stays.
    let inside = doc.assembly().occurrences_of(bracket).next().unwrap().uid;
    let set = query(
        &doc,
        json!({"query": "delete_set_plan", "features": selected, "components": [inside]}),
    );
    assert_eq!(names(&set["delete"]), ["First", "Second"], "{set}");
    assert_eq!(names(&set["along"]), ["Both"], "{set}");
    assert_eq!(set["along"][0]["why"], "dependent", "{set}");
    let stays = set["keep"].as_array().unwrap();
    assert_eq!(stays.len(), 5, "{set}");
    let kept_component = stays.iter().find(|k| k["occurrence"].is_string()).unwrap();
    assert_eq!(kept_component["reason"], "linked", "{set}");
    assert_eq!(kept_component["component_name"], "sub", "{set}");
    let was = doc.to_json();
    let refused = doc.command(
        &json!({"cmd": "delete_set", "features": [first], "components": [inside]}).to_string(),
    );
    assert!(refused.is_err());
    assert_eq!(doc.to_json(), was);

    // What the plan lets go is what the model deletes, and the model still
    // refuses what stays.
    for uid in [both, second, first] {
        command(&mut doc, json!({"cmd": "delete_feature", "uid": uid}));
    }
    for uid in [inner, feature(&doc, "Holes")] {
        assert!(
            doc.command(&json!({"cmd": "delete_feature", "uid": uid}).to_string())
                .is_err()
        );
    }
}
