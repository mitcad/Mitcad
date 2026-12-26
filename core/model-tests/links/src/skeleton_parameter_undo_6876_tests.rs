// SPDX-License-Identifier: MIT
//! A linked skeleton's parameter whose addition is undone there after a
//! save (mitcad#6876), with the mock kernel: its number is given to no
//! other parameter, so that the design that links the skeleton does not
//! follow another one in its place. A parameter added and undone between
//! two saves leaves the design and its file as they were.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::ComponentUid;
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FileFormat};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn add(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "add_parameter", "name": name, "expression": expression}),
    );
}

/// A field of the `parameters` query's row of the parameter `name`.
fn field(doc: &Document<MockKernel>, name: &str, key: &str) -> Value {
    let rows: Value =
        serde_json::from_str(&doc.query(r#"{"query": "parameters"}"#).unwrap()).unwrap();
    rows.as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no parameter {name}"))[key]
        .clone()
}

fn number(doc: &Document<MockKernel>, name: &str) -> u32 {
    doc.parameters().find(name).unwrap().raw()
}

/// A design without bodies: Width = 400 mm and a construction plane.
fn skeleton() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, "Width", "400 mm");
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 7}}}),
    );
    doc
}

/// A folder of designs.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        Self(mitcad_model::testing::unique_temp_dir(name))
    }

    /// Saves as the application does, the design then being that file's.
    fn save(&self, doc: &mut Document<MockKernel>, name: &str) {
        doc.save_file(&self.0.join(name), FileFormat::Single)
            .unwrap();
        doc.mark_saved();
    }

    fn text(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap()
    }

    fn open(&self, name: &str) -> Document<MockKernel> {
        let path = self.0.join(name);
        let mut doc =
            Document::from_json_at(&self.text(name), &path, MockKernel::default()).unwrap();
        doc.recompute();
        doc.mark_saved();
        doc
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        mitcad_model::testing::remove_temp(&self.0);
    }
}

/// `Depth` added in the skeleton, saved and used by a design that links it;
/// the addition undone there, `then` done, `Gap` added and saved: the
/// design keeps `Depth`, says so, and has `Gap` beside it.
fn depth_stays_and_gap_comes(
    name: &str,
    then: impl FnOnce(&Folder, Document<MockKernel>) -> Document<MockKernel>,
) {
    let folder = Folder::new(name);
    let mut source = skeleton();
    add(&mut source, "Depth", "50 mm");
    folder.save(&mut source, "Common.mitcad");

    let mut part = Document::new(MockKernel::default());
    let inserted = command(
        &mut part,
        json!({"cmd": "insert_component", "path": "Common.mitcad",
               "base": folder.0.to_string_lossy()}),
    );
    let linked: ComponentUid = inserted["component"].as_str().unwrap().parse().unwrap();
    let sketch = part.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = part
        .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(20.0))
        .unwrap()
        .region;
    let block = part
        .add_feature(
            &def(
                json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                       "extent": {"type": "distance", "distance": "Depth"},
                       "operation": "new_body"}),
            ),
            None,
        )
        .unwrap();
    add(&mut part, "Half", "Depth / 2");

    let depth = number(&source, "Depth");
    source.undo().unwrap();
    assert!(source.parameters().find("Depth").is_none());
    let mut source = then(&folder, source);
    add(&mut source, "Gap", "8 mm");
    assert_ne!(number(&source, "Gap"), depth);
    folder.save(&mut source, "Common.mitcad");

    let lines = part
        .update_link(Some(linked), Some(&folder.0))
        .unwrap()
        .messages;
    const GONE: &str = "Common: its design no longer has the parameter Depth, which this design \
                        uses; it keeps its last value until nothing uses it";
    assert!(lines.iter().any(|l| l.contains(GONE)), "{lines:?}");
    assert_eq!(field(&part, "Depth", "text"), "50 mm");
    assert_eq!(field(&part, "Depth", "source_gone"), true);
    assert_eq!(field(&part, "Half", "expression"), "Depth / 2");
    assert_eq!(field(&part, "Half", "text"), "25 mm");
    assert_eq!(field(&part, "Gap", "kind"), "linked");
    assert_eq!(field(&part, "Gap", "text"), "8 mm");
    let status = part.status(block.uid);
    assert!(status.is_some_and(|s| s.is_ok()), "{status:?}");
}

#[test]
fn a_parameter_undone_in_the_skeleton_is_not_taken_for_the_next_one() {
    depth_stays_and_gap_comes("6876-undone", |_, source| source);
}

#[test]
fn nor_when_the_skeleton_is_saved_and_opened_after_the_undo() {
    depth_stays_and_gap_comes("6876-reopened", |folder, mut source| {
        // The saved file has Depth, so the design is changed.
        assert!(source.is_modified());
        folder.save(&mut source, "Common.mitcad");
        folder.open("Common.mitcad")
    });
}

#[test]
fn a_parameter_added_and_undone_leaves_the_design_and_its_file() {
    let folder = Folder::new("6876-unchanged");
    let mut doc = skeleton();
    folder.save(&mut doc, "Common.mitcad");
    let saved = folder.text("Common.mitcad");
    assert!(!saved.contains("next_parameter"), "{saved}");

    add(&mut doc, "Depth", "50 mm");
    assert!(doc.is_modified());
    let depth = number(&doc, "Depth");
    doc.undo().unwrap();
    assert!(!doc.is_modified());
    folder.save(&mut doc, "Common.mitcad");
    assert_eq!(folder.text("Common.mitcad"), saved);
    // No file has had its number, so the next one may take it.
    add(&mut doc, "Gap", "8 mm");
    assert_eq!(number(&doc, "Gap"), depth);

    // The same once a saved one was undone and that saved.
    folder.save(&mut doc, "Common.mitcad");
    doc.undo().unwrap();
    folder.save(&mut doc, "Common.mitcad");
    let saved = folder.text("Common.mitcad");
    add(&mut doc, "Rise", "9 mm");
    assert_ne!(number(&doc, "Rise"), depth);
    doc.undo().unwrap();
    assert!(!doc.is_modified());
    folder.save(&mut doc, "Common.mitcad");
    assert_eq!(folder.text("Common.mitcad"), saved);
}

#[test]
fn a_redo_brings_the_saved_parameter_back_with_its_number() {
    let folder = Folder::new("6876-redo");
    let mut doc = skeleton();
    add(&mut doc, "Depth", "50 mm");
    folder.save(&mut doc, "Common.mitcad");
    let saved = folder.text("Common.mitcad");
    let depth = number(&doc, "Depth");
    doc.undo().unwrap();
    doc.redo().unwrap();
    assert_eq!(number(&doc, "Depth"), depth);
    assert!(!doc.is_modified());
    folder.save(&mut doc, "Common.mitcad");
    assert_eq!(folder.text("Common.mitcad"), saved);
}

#[test]
fn a_copy_and_a_cancelled_command_count_too() {
    // Saved as another file, the design's own file being as it was.
    let folder = Folder::new("6876-copy");
    let mut doc = skeleton();
    folder.save(&mut doc, "Common.mitcad");
    let saved = folder.text("Common.mitcad");
    add(&mut doc, "Depth", "50 mm");
    let depth = number(&doc, "Depth");
    doc.save_file(&folder.0.join("Copy.mitcad"), FileFormat::Single)
        .unwrap();
    doc.undo().unwrap();
    assert!(!doc.is_modified());
    folder.save(&mut doc, "Common.mitcad");
    assert_eq!(folder.text("Common.mitcad"), saved);
    add(&mut doc, "Gap", "8 mm");
    assert_ne!(number(&doc, "Gap"), depth);

    // Saved while a command of the window was open, which is then
    // cancelled.
    let mut doc = skeleton();
    let token = doc.begin_command().unwrap();
    add(&mut doc, "Depth", "50 mm");
    let depth = number(&doc, "Depth");
    folder.save(&mut doc, "Common.mitcad");
    doc.restore_command(&token).unwrap();
    doc.discard_command(&token).unwrap();
    add(&mut doc, "Gap", "8 mm");
    assert_ne!(number(&doc, "Gap"), depth);
}
