// SPDX-License-Identifier: MIT
//! The own parameters of features deleted in one step that use each other's
//! in expressions (mitcad#6722), with the mock kernel: they go with the
//! features whichever of the two uses the other's, and undo gives both
//! back; one that a user parameter uses stays with its value. As
//! dependents, as commands of their own made one undo step (the Delete of
//! several selected features), with their component, and with a joint that
//! goes after the component's features.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn parameters(doc: &Doc) -> Vec<Value> {
    let answer = doc.query(r#"{"query": "parameters"}"#).unwrap();
    serde_json::from_str(&answer).unwrap()
}

fn parameter(doc: &Doc, name: &str) -> Option<Value> {
    parameters(doc).into_iter().find(|p| p["name"] == name)
}

/// The parameter `name` is a user parameter of `value`.
#[track_caller]
fn assert_kept(doc: &Doc, name: &str, value: f64) {
    let row = parameter(doc, name).unwrap_or_else(|| panic!("{name} is gone"));
    assert_eq!(row["kind"], "user", "{row}");
    assert!(row["owner"].is_null(), "{row}");
    let now = row["value"].as_f64().unwrap();
    assert!((now - value).abs() < 1e-6, "{row}");
}

#[track_caller]
fn assert_gone(doc: &Doc, names: &[&str]) {
    for name in names {
        assert_eq!(parameter(doc, name), None);
    }
}

/// Which of the two extrusions' distances uses the other's.
#[derive(Debug, Clone, Copy)]
enum Uses {
    /// The later one's: `Low = Depth / 4`.
    Earlier,
    /// The earlier one's: `Depth = Low * 4`.
    Later,
}

/// In the active component a rectangle (F1), an Extrude of it (F2) with the
/// distance Depth, 20 mm, and a second one (F3), into the first's body or
/// `apart`, with the distance Low, 5 mm.
fn add_two(doc: &mut Doc, uses: Uses, apart: bool) {
    let extrude = |distance: &str, rest: Value| {
        let mut def = json!({"type": "extrude",
            "profiles": [{"sketch": "F1", "region": R}],
            "extent": {"type": "distance", "distance": distance},
            "operation": "new_body"});
        for (key, value) in rest.as_object().unwrap() {
            def[key] = value.clone();
        }
        json!({"cmd": "add_feature", "def": def})
    };
    run(doc, json!({"cmd": "sketch.create"}));
    run(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 20, "height": 20}),
    );
    run(doc, extrude("Depth = 20", json!({})));
    let low = match uses {
        Uses::Earlier => "Low = Depth / 4",
        Uses::Later => "Low = 5",
    };
    let into = if apart {
        json!({})
    } else {
        json!({"operation": "join", "participants": ["F2.b0"]})
    };
    run(doc, extrude(low, into));
    if let Uses::Later = uses {
        run(
            doc,
            json!({"cmd": "set_parameter", "name": "Depth", "expression": "Low * 4"}),
        );
    }
    for (name, owner, value) in [("Depth", "F2", 20.0), ("Low", "F3", 5.0)] {
        let row = parameter(doc, name).unwrap();
        assert_eq!(row["owner"], owner, "{row}");
        assert!((row["value"].as_f64().unwrap() - value).abs() < 1e-6);
    }
}

fn two(uses: Uses, apart: bool) -> Doc {
    let mut doc = Document::new(MockKernel::default());
    add_two(&mut doc, uses, apart);
    doc
}

/// Deletes the two extrusions as the application deletes selected features:
/// the later first, a command each, made one undo step.
fn delete_selected(doc: &mut Doc) {
    let depth = doc.undo_depth();
    for uid in ["F3", "F2"] {
        run(doc, json!({"cmd": "delete_feature", "uid": uid}));
    }
    run(
        doc,
        json!({"cmd": "merge_undo", "depth": depth, "label": "Delete Extrude1, Extrude2"}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
}

#[test]
fn a_feature_and_its_dependent_take_both_parameters() {
    for uses in [Uses::Earlier, Uses::Later] {
        let mut doc = two(uses, false);
        let before = doc.to_json();
        let count = parameters(&doc).len();
        let answer = run(
            &mut doc,
            json!({"cmd": "delete_feature", "uid": "F2", "dependents": true}),
        );
        assert_eq!(answer["deleted"], json!(["F2", "F3"]), "{uses:?}");
        assert_gone(&doc, &["Depth", "Low"]);
        assert_eq!(parameters(&doc).len(), count - 2, "{uses:?}");
        run(&mut doc, json!({"cmd": "undo"}));
        assert_eq!(doc.to_json(), before, "{uses:?}");
    }
}

#[test]
fn a_parameter_that_a_user_parameter_uses_stays_with_its_value() {
    let mut doc = two(Uses::Earlier, false);
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Twice", "expression": "Depth * 2"}),
    );
    run(
        &mut doc,
        json!({"cmd": "delete_feature", "uid": "F2", "dependents": true}),
    );
    assert_gone(&doc, &["Low"]);
    assert_kept(&doc, "Depth", 20.0);
    assert_kept(&doc, "Twice", 40.0);
}

#[test]
fn selected_features_deleted_in_one_undo_step_take_both_parameters() {
    for uses in [Uses::Earlier, Uses::Later] {
        let mut doc = two(uses, true);
        let before = doc.to_json();
        let count = parameters(&doc).len();
        delete_selected(&mut doc);
        assert_gone(&doc, &["Depth", "Low"]);
        assert_eq!(parameters(&doc).len(), count - 2, "{uses:?}");
        run(&mut doc, json!({"cmd": "undo"}));
        assert_eq!(doc.to_json(), before, "{uses:?}");
        run(&mut doc, json!({"cmd": "redo"}));
        assert_gone(&doc, &["Depth", "Low"]);
    }
    // One that a user parameter uses stays.
    let mut doc = two(Uses::Later, true);
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Twice", "expression": "Low * 2"}),
    );
    delete_selected(&mut doc);
    assert_gone(&doc, &["Depth"]);
    assert_kept(&doc, "Low", 5.0);
    assert_kept(&doc, "Twice", 10.0);
}

#[test]
fn a_feature_deleted_in_a_step_of_its_own_leaves_what_the_other_uses() {
    let mut doc = two(Uses::Later, true);
    run(&mut doc, json!({"cmd": "delete_feature", "uid": "F3"}));
    // The other extrusion's distance still uses it.
    assert_kept(&doc, "Low", 5.0);
    let row = parameter(&doc, "Depth").unwrap();
    assert_eq!(row["owner"], "F2", "{row}");
}

#[test]
fn a_deleted_component_takes_both_parameters() {
    for uses in [Uses::Earlier, Uses::Later] {
        let mut doc = Document::new(MockKernel::default());
        let (_, placed) = doc
            .create_component(Some("Unit"), Transform::IDENTITY, true)
            .unwrap();
        add_two(&mut doc, uses, true);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let before = doc.to_json();
        run(
            &mut doc,
            json!({"cmd": "delete_occurrence", "occurrence": placed.to_string()}),
        );
        assert_eq!(parameters(&doc), Vec::<Value>::new(), "{uses:?}");
        run(&mut doc, json!({"cmd": "undo"}));
        assert_eq!(doc.to_json(), before, "{uses:?}");
    }
}

#[test]
fn a_deleted_component_and_its_joint_take_what_they_use_of_each_other() {
    // The joint is on the components' origins, not on a feature: it goes
    // after the component's features, for want of its occurrence.
    for (gap, depth) in [("Gap = Depth / 4", None), ("Gap = 5", Some("Gap * 4"))] {
        let mut doc = Document::new(MockKernel::default());
        doc.create_component(Some("Plate"), Transform::IDENTITY, false)
            .unwrap();
        let (_, pin) = doc
            .create_component(Some("Pin"), Transform::IDENTITY, true)
            .unwrap();
        add_two(&mut doc, Uses::Earlier, true);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let joint = run(
            &mut doc,
            json!({"cmd": "add_joint", "kind": "rigid", "offset": gap,
                   "a": {"occurrence": "Pin:1", "geometry": "origin"},
                   "b": {"occurrence": "Plate:1", "geometry": "origin"}}),
        );
        assert_eq!(joint["error"], Value::Null, "{joint}");
        if let Some(expression) = depth {
            run(
                &mut doc,
                json!({"cmd": "set_parameter", "name": "Depth", "expression": expression}),
            );
        }
        let before = doc.to_json();
        let answer = run(
            &mut doc,
            json!({"cmd": "delete_occurrence", "occurrence": pin.to_string()}),
        );
        let deleted = answer["deleted"].as_array().unwrap();
        assert!(deleted.contains(&joint["uid"]), "{answer}");
        assert_eq!(parameters(&doc), Vec::<Value>::new(), "{gap}");
        run(&mut doc, json!({"cmd": "undo"}));
        assert_eq!(doc.to_json(), before, "{gap}");
    }
}
