// SPDX-License-Identifier: MIT
//! A linked skeleton of which an older version, without one of its
//! parameters, is restored, or opened and saved over the later one
//! (mitcad#6878), with the mock kernel: the parameter's number is given to
//! no other one, so that the design that links the skeleton keeps its last
//! value and says that it is gone. `core.vcs` restores through the version
//! history itself.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::file::parameter_numbers;
use mitcad_model::ids::ComponentUid;
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FileFormat};
use mitcad_model_api::DocumentApi;

const SKELETON: &str = "Common.mitcad";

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

/// A folder of designs, removed afterwards.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        mitcad_model::testing::remove_temp(&self.0);
    }
}

fn save(doc: &mut Document<MockKernel>, path: &Path) {
    doc.save_file(path, FileFormat::Single).unwrap();
    doc.mark_saved();
}

fn open(path: &Path) -> Document<MockKernel> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc = Document::from_json_at(&text, path, MockKernel::default()).unwrap();
    doc.recompute();
    doc.mark_saved();
    doc
}

/// The skeleton saved without `Depth` and then with it, and a design that
/// links the later one and uses `Depth`; `replace` puts the earlier version
/// (its text) in the skeleton's file and gives it as the open design, where
/// `Gap` is added and saved. The design that links it keeps `Depth`, says
/// so, and has `Gap` beside it.
fn depth_stays_and_gap_comes(
    name: &str,
    replace: impl FnOnce(&str, &Path) -> Document<MockKernel>,
) {
    let folder = Folder(mitcad_model::testing::unique_temp_dir(name));
    let file = folder.0.join(SKELETON);
    let mut source = Document::new(MockKernel::default());
    add(&mut source, "Width", "400 mm");
    command(
        &mut source,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 7}}}),
    );
    save(&mut source, &file);
    let earlier = std::fs::read_to_string(&file).unwrap();
    add(&mut source, "Depth", "50 mm");
    save(&mut source, &file);
    let depth = source.parameters().find("Depth").unwrap();

    let mut part = Document::new(MockKernel::default());
    let inserted = command(
        &mut part,
        json!({"cmd": "insert_component", "path": SKELETON,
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

    let mut source = replace(&earlier, &file);
    assert!(source.parameters().find("Depth").is_none());
    add(&mut source, "Gap", "8 mm");
    assert_ne!(source.parameters().find("Gap"), Some(depth));
    save(&mut source, &file);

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
fn a_restored_skeleton_gives_no_number_of_a_later_parameter() {
    // As a restore writes it (`ProjectRepo::restore`).
    depth_stays_and_gap_comes("6878-restored", |earlier, file| {
        let later = std::fs::read_to_string(file).unwrap();
        let next = parameter_numbers::numbers_had(&later);
        let restored = parameter_numbers::with_next_numbers(earlier, next).unwrap();
        std::fs::write(file, restored).unwrap();
        open(file)
    });
}

#[test]
fn nor_does_an_older_version_saved_over_the_skeleton() {
    // Opened from the history: a design without a file.
    depth_stays_and_gap_comes("6878-saved-over", |earlier, file| {
        let mut doc = Document::from_json(earlier, MockKernel::default()).unwrap();
        doc.recompute();
        save(&mut doc, file);
        doc
    });
}

#[test]
fn nor_one_whose_text_a_program_writes_over_it() {
    // As the headless MCP server saves; opened again afterwards.
    depth_stays_and_gap_comes("6878-text", |earlier, file| {
        let doc = Document::from_json(earlier, MockKernel::default()).unwrap();
        std::fs::write(file, doc.to_json_over(file)).unwrap();
        open(file)
    });
}
