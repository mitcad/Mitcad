// SPDX-License-Identifier: MIT
//! The link of a design that has no bodies yet, read again (mitcad#6191,
//! follow-up of mitcad#6002): an empty component linked from a file of its
//! own as New Component's In Its Own File links it, its design changed on
//! disk. A design that still shows no body is taken without a message about
//! missing bodies (Update Link, opening the assembly, Edit in Place), its
//! first body comes in, and a link that holds bodies keeps them when its
//! design has lost them all.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::expr::LengthUnit;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::ComponentUid;
use mitcad_model::policy::DesignPreset;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FileFormat};
use mitcad_model_api::DocumentApi;

const UPDATED: &str = "Component1 is updated from Component1.mitcad";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn open(path: &Path) -> Document<MockKernel> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc = Document::from_json_at(&text, path, MockKernel::default()).unwrap();
    doc.recompute();
    doc
}

/// An assembly with the empty component Component1 linked from
/// `Component1.mitcad` beside it, made with New Component's commands.
struct Linked {
    dir: PathBuf,
    path: PathBuf,
    doc: Document<MockKernel>,
    component: ComponentUid,
}

impl Linked {
    fn new(name: &str) -> Self {
        let dir = mitcad_model::testing::unique_temp_dir(name);
        let path = dir.join("Component1.mitcad");
        let mut doc = Document::new_design_from_preset(
            MockKernel::default(),
            LengthUnit::Millimetre,
            DesignPreset::Assembly,
        );
        let made = command(
            &mut doc,
            json!({"cmd": "create_component", "name": "Component1", "policy": "part",
                   "activate": false}),
        );
        let saved = command(
            &mut doc,
            json!({"cmd": "save_component_as_design", "component": "Component1",
                   "path": path, "base": dir, "replace": true}),
        );
        assert_eq!(saved["replaced"], true, "{saved}");
        let component = made["component"].as_str().unwrap().parse().unwrap();
        let linked = Self {
            dir,
            path,
            doc,
            component,
        };
        assert_eq!(linked.held(), 0);
        assert!(!linked.changed());
        linked
    }

    /// The linked design with a user parameter added, saved in its file.
    fn add_parameter(&self) {
        let mut part = open(&self.path);
        command(
            &mut part,
            json!({"cmd": "add_parameter", "name": "Width", "expression": "20 mm"}),
        );
        part.save_file(&self.path, FileFormat::Single).unwrap();
    }

    /// The linked design with a box added, saved in its file; the open
    /// design, whose undo takes the box back.
    fn add_box(&self) -> Document<MockKernel> {
        let mut part = open(&self.path);
        command(
            &mut part,
            json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
                   "corner": [0, 0], "length": 20, "width": 10, "height": 5,
                   "operation": "new_body"}}),
        );
        part.save_file(&self.path, FileFormat::Single).unwrap();
        part
    }

    fn update(&mut self) -> Value {
        command(
            &mut self.doc,
            json!({"cmd": "update_link", "component": self.component.to_string(),
                   "base": self.dir}),
        )
    }

    /// How many bodies the link's base feature holds.
    fn held(&self) -> usize {
        held(&self.doc, self.component)
    }

    /// Whether the `links` query says the file changed since it was taken.
    fn changed(&self) -> bool {
        let links: Value = serde_json::from_str(
            &self
                .doc
                .query(&json!({"query": "links", "base": self.dir}).to_string())
                .unwrap(),
        )
        .unwrap();
        links["links"][0]["changed"].as_bool().unwrap()
    }
}

/// How many bodies the base feature of the linked `component` holds, which
/// computes without an error.
fn held(doc: &Document<MockKernel>, component: ComponentUid) -> usize {
    let def = doc.assembly().component(component).unwrap();
    let feature = def.link.as_ref().unwrap().feature;
    assert!(
        doc.status(feature).is_some_and(|s| s.is_ok()),
        "{:?}",
        doc.status(feature)
    );
    let FeatureDef::Base(base) = &doc.feature(feature).unwrap().def else {
        panic!("the link's feature is a base feature");
    };
    assert_eq!(doc.component_bodies(component).len(), base.bodies.len());
    base.bodies.len()
}

#[test]
fn an_empty_link_takes_a_changed_design_that_still_has_no_bodies() {
    let mut linked = Linked::new("6191-still-empty");
    let holder = linked.dir.join("holder.mitcad");
    linked.doc.save_file(&holder, FileFormat::Single).unwrap();
    linked.add_parameter();
    assert!(linked.changed());

    // Update Link: no word of missing bodies, one undo step, the file's
    // new state recorded, the link still empty.
    let depth = linked.doc.undo_depth();
    let done = linked.update();
    assert_eq!(done["messages"], json!([UPDATED]), "{done}");
    assert_eq!(done["updated"], json!([linked.component]), "{done}");
    assert_eq!(linked.doc.undo_depth(), depth + 1);
    assert_eq!(linked.held(), 0);
    assert!(!linked.changed());

    // The next update has nothing to say but that.
    let done = linked.update();
    assert_eq!(
        done["messages"],
        json!(["Component1 is up to date with Component1.mitcad"]),
        "{done}"
    );
    assert_eq!(linked.doc.undo_depth(), depth + 1);

    // The assembly saved before the change takes it on opening.
    let mut opened = open(&holder);
    let messages = opened.update_links(Some(&linked.dir)).unwrap();
    assert_eq!(messages, [UPDATED]);
    assert_eq!(held(&opened, linked.component), 0);
    let messages = opened.update_links(Some(&linked.dir)).unwrap();
    assert!(messages.is_empty(), "{messages:?}");
    let _ = std::fs::remove_dir_all(&linked.dir);
}

/// Finish Edit in Place reads the design saved in the mode the same way.
#[test]
fn an_edit_in_place_that_makes_no_body_is_taken_by_an_empty_link() {
    let mut linked = Linked::new("6191-in-place");
    linked.add_parameter();
    let done = linked
        .doc
        .take_in_place_edit(linked.component, Some(&linked.dir))
        .unwrap();
    assert_eq!(done.messages, ["Component1 takes the edits made in place"]);
    assert_eq!(done.updated, [linked.component]);
    assert_eq!(linked.held(), 0);
    assert!(!linked.changed());
    let _ = std::fs::remove_dir_all(&linked.dir);
}

#[test]
fn the_first_body_comes_into_an_empty_link_and_stays_when_the_design_loses_it() {
    let mut linked = Linked::new("6191-first-body");
    let mut part = linked.add_box();
    let done = linked.update();
    assert_eq!(done["messages"], json!([UPDATED]), "{done}");
    assert_eq!(linked.held(), 1);
    assert!(!linked.changed());

    // The design loses its only body: the link keeps the one it holds,
    // says so, and the file stays changed.
    part.undo();
    part.save_file(&linked.path, FileFormat::Single).unwrap();
    let done = linked.update();
    assert_eq!(
        done["messages"],
        json!([
            "Component1: Component1.mitcad has no bodies to show; it keeps the bodies saved with \
             the project"
        ]),
        "{done}"
    );
    assert_eq!(linked.held(), 1);
    assert!(linked.changed());
    let _ = std::fs::remove_dir_all(&linked.dir);
}
