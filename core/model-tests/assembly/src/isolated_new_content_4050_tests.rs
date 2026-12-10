// SPDX-License-Identifier: MIT
//! New content joins an active isolation (mitcad#4050, Cloud #1527) with
//! the mock kernel: a command that adds content (`create_component`,
//! `insert_component`, `import_file`, `paste_new`, `add_feature`) outside
//! the isolated occurrences and bodies adds its new occurrence or body to
//! the isolation in its own undo step and lists it in its reply
//! (`isolated_added`); without an isolation, or with the new content
//! inside it already, nothing changes. Beside `hidden_parents_tests.rs`
//! (mitcad#1995), the same fault through the light bulbs.

use serde_json::{Value, json};

use mitcad_model::exchange::ImportBody;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::test_support::num;
use mitcad_model::testing::{MockKernel, MockShape, remove_temp, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, Isolated};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

/// A new body from a 10 x 10 square extruded 5 in the active component:
/// the `add_feature` reply.
fn new_body(doc: &mut Document<MockKernel>) -> Value {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    command(
        doc,
        json!({"cmd": "add_feature", "name": "Block",
               "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                       "extent": {"type": "distance", "distance": 5},
                       "operation": "new_body"}}),
    )
}

/// Fairlead (O1) in the root with a body, Spare (O2) beside it, the root
/// active, and Fairlead:1 isolated (Browser › Isolate Component).
fn isolated() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("Fairlead"), Transform::IDENTITY, true)
        .unwrap();
    new_body(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("Spare"), Transform::IDENTITY, false)
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_isolation", "items": [{"occurrence": "O1"}]}),
    );
    assert_eq!(doc.active_component(), ComponentUid::ROOT);
    doc
}

fn occurrence(path: &str) -> Isolated {
    Isolated {
        body: None,
        occurrence: path.to_owned(),
    }
}

/// A one-body file the mock kernel reads.
fn step_file(doc: &Document<MockKernel>) {
    doc.kernel().files.borrow_mut().insert(
        "mount.step".to_owned(),
        vec![ImportBody {
            name: Some("Mount".to_owned()),
            color: None,
            shape: MockShape::imported("mount", 6),
            face_colors: Vec::new(),
        }],
    );
}

#[test]
fn a_new_component_outside_the_isolation_joins_it_in_its_undo_step() {
    let mut doc = isolated();
    let depth = doc.undo_depth();
    let reply = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bracket"}),
    );
    let o = reply["occurrence"].as_str().unwrap().to_owned();
    assert_eq!(
        reply["isolated_added"],
        json!([{"occurrence": o, "name": "Bracket:1", "path": "Bracket:1"}]),
        "{reply}"
    );
    assert!(reply.get("shown_parents").is_none(), "{reply}");
    assert_eq!(doc.isolation(), [occurrence("O1"), occurrence(&o)]);
    // One undo step, the command's: undo takes both back.
    assert_eq!(doc.undo_depth(), depth + 1);
    assert!(
        !doc.undo_label().unwrap_or_default().starts_with("Isolate"),
        "{:?}",
        doc.undo_label()
    );
    doc.undo();
    assert_eq!(doc.isolation(), [occurrence("O1")]);
    let bracket: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    assert!(doc.assembly().component(bracket).is_none());
}

#[test]
fn an_inserted_design_outside_the_isolation_joins_it() {
    let mut doc = isolated();
    // The design to insert: one block.
    let mut part = Document::new(MockKernel::default());
    new_body(&mut part);
    let dir = unique_temp_dir("4050-insert");
    let path = dir.join("part.mitcad");
    std::fs::write(&path, part.to_json()).unwrap();
    let depth = doc.undo_depth();
    let reply = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": path.to_string_lossy(), "link": false,
               "name": "Bracket"}),
    );
    // The new occurrence alone: the inserted body comes with it.
    let o = reply["occurrence"].as_str().unwrap().to_owned();
    let name = doc.assembly().occurrence_name(o.parse().unwrap());
    assert_eq!(
        reply["isolated_added"],
        json!([{"occurrence": o, "name": name, "path": name}]),
        "{reply}"
    );
    assert_eq!(doc.isolation(), [occurrence("O1"), occurrence(&o)]);
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    doc.undo();
    assert_eq!(doc.isolation(), [occurrence("O1")]);
    remove_temp(&dir);
}

#[test]
fn imported_bodies_outside_the_isolation_join_it() {
    let mut doc = isolated();
    step_file(&doc);
    let depth = doc.undo_depth();
    // Straight into the root: the new body joins, in the root.
    let reply = command(
        &mut doc,
        json!({"cmd": "import_file", "path": "mount.step", "wrap": false}),
    );
    let body: BodyUid = reply["bodies"][0]["uid"].as_str().unwrap().parse().unwrap();
    let name = doc.body_name(body);
    assert_eq!(
        reply["isolated_added"],
        json!([{"occurrence": "", "body": body, "name": name, "path": name}]),
        "{reply}"
    );
    assert!(doc.isolation().contains(&Isolated {
        body: Some(body),
        occurrence: String::new()
    }));
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    doc.undo();
    assert_eq!(doc.isolation(), [occurrence("O1")]);
}

#[test]
fn component_from_web_joins_with_its_new_component_and_its_import_comes_with_it() {
    // Component from Web's model commands (Cloud #1527): a new component
    // of the root, the file imported straight into it.
    let mut doc = isolated();
    step_file(&doc);
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Mount"}),
    );
    let o = made["occurrence"].as_str().unwrap().to_owned();
    assert_eq!(made["isolated_added"][0]["name"], "Mount:1", "{made}");
    let imported = command(
        &mut doc,
        json!({"cmd": "import_file", "path": "mount.step", "wrap": false}),
    );
    // Its bodies are in the isolated new occurrence already.
    assert!(imported.get("isolated_added").is_none(), "{imported}");
    assert_eq!(doc.isolation(), [occurrence("O1"), occurrence(&o)]);
}

#[test]
fn a_pasted_occurrence_outside_the_isolation_joins_it() {
    let mut doc = isolated();
    let depth = doc.undo_depth();
    // A copy of Fairlead as a new component of the root, its bodies with
    // it in the new occurrence.
    let reply = command(&mut doc, json!({"cmd": "paste_new", "occurrence": "O1"}));
    let o = reply["occurrence"].as_str().unwrap().to_owned();
    let name = doc.assembly().occurrence_name(o.parse().unwrap());
    assert_eq!(
        reply["isolated_added"],
        json!([{"occurrence": o, "name": name, "path": name}]),
        "{reply}"
    );
    assert_eq!(doc.isolation(), [occurrence("O1"), occurrence(&o)]);
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    doc.undo();
    assert_eq!(doc.isolation(), [occurrence("O1")]);
}

#[test]
fn a_new_body_outside_the_isolation_joins_it() {
    let mut doc = isolated();
    let before = doc.body_uids();
    let reply = new_body(&mut doc);
    let added: Vec<BodyUid> = doc.body_uids().difference(&before).copied().collect();
    assert_eq!(added.len(), 1, "{reply}");
    let body = added[0];
    let name = doc.body_name(body);
    assert_eq!(
        reply["isolated_added"],
        json!([{"occurrence": "", "body": body, "name": name, "path": name}]),
        "{reply}"
    );
    assert_eq!(doc.undo_label(), Some("Add Block"));
    doc.undo();
    assert_eq!(doc.isolation(), [occurrence("O1")]);
}

#[test]
fn content_inside_the_isolation_leaves_it_as_it_is() {
    let mut doc = isolated();
    let fairlead = doc
        .assembly()
        .occurrence("O1".parse().unwrap())
        .unwrap()
        .component;
    doc.activate_component(fairlead).unwrap();
    // A new body and a new component in Fairlead:1, which is isolated.
    let reply = new_body(&mut doc);
    assert!(reply.get("isolated_added").is_none(), "{reply}");
    let reply = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bracket"}),
    );
    assert!(reply.get("isolated_added").is_none(), "{reply}");
    assert_eq!(doc.isolation(), [occurrence("O1")]);
}

#[test]
fn without_an_isolation_nothing_changes() {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("Fairlead"), Transform::IDENTITY, false)
        .unwrap();
    let depth = doc.undo_depth();
    let reply = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bracket"}),
    );
    assert!(reply.get("isolated_added").is_none(), "{reply}");
    let reply = new_body(&mut doc);
    assert!(reply.get("isolated_added").is_none(), "{reply}");
    assert!(doc.isolation().is_empty());
    assert!(doc.display().isolated.is_empty());
    // The component's step and the body's (with the sketch's own steps
    // between): none added for an isolation.
    assert!(doc.undo_depth() > depth);
    assert_eq!(doc.undo_label(), Some("Add Block"));
}
