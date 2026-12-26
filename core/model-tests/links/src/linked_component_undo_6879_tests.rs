// SPDX-License-Identifier: MIT
//! An assembly's component whose addition is undone there after a save
//! (mitcad#6879), with the mock kernel: its number is given to no other
//! component, so that a design that links the assembly with its components
//! does not take the next one for it, with what was set on it there. One
//! added and undone between two saves leaves the assembly and its file as
//! they were.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat};
use mitcad_model_api::DocumentApi;

const FILE: &str = "Assembly.mitcad";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// A component `name` with a block, placed in the root at `x`.
fn add_part(doc: &mut Document<MockKernel>, name: &str, x: f64) -> ComponentUid {
    let (component, _) = doc
        .create_component(Some(name), Transform::translation([x, 0.0, 0.0]), true)
        .unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    component
}

/// Undoes everything done after the first `depth` steps.
fn undo_to(doc: &mut Document<MockKernel>, depth: usize) {
    while doc.undo_depth() > depth {
        doc.undo().unwrap();
    }
}

/// The occurrence named `name` (`Lid:1`).
fn named(doc: &Document<MockKernel>, name: &str) -> Option<OccurrenceUid> {
    let a = doc.assembly();
    a.occurrences
        .iter()
        .find(|o| a.occurrence_name(o.uid) == name)
        .map(|o| o.uid)
}

/// The component placed by the occurrence named `name`.
fn component_of(doc: &Document<MockKernel>, name: &str) -> ComponentUid {
    let occurrence = named(doc, name).unwrap_or_else(|| panic!("no occurrence {name}"));
    doc.assembly().occurrence(occurrence).unwrap().component
}

/// The color chosen for a component and its default material.
fn set_on(doc: &Document<MockKernel>, component: ComponentUid) -> (Option<u8>, Option<&str>) {
    (
        doc.assembly().component(component).unwrap().color,
        doc.component_material(component),
    )
}

/// A folder with the assembly's file.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        Self(mitcad_model::testing::unique_temp_dir(name))
    }

    /// Saves as the application does, the design then being that file's.
    fn save(&self, doc: &mut Document<MockKernel>) {
        doc.save_file(&self.0.join(FILE), FileFormat::Single)
            .unwrap();
        doc.mark_saved();
    }

    fn text(&self) -> String {
        std::fs::read_to_string(self.0.join(FILE)).unwrap()
    }

    fn open(&self) -> Document<MockKernel> {
        let mut doc =
            Document::from_json_at(&self.text(), &self.0.join(FILE), MockKernel::default())
                .unwrap();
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

/// `Base` and `Lid` saved, and a design that links the assembly with them
/// and has a color and a material set on its `Lid`, `also` done in it. The
/// `Lid` undone in the assembly, `then` done, `Box` added and saved, and
/// Update Link: `Box` is a component of its own with nothing set on it.
/// The design, the component made for the `Lid` and the update's lines.
fn box_comes_in_new(
    folder: &Folder,
    also: impl FnOnce(&mut Document<MockKernel>, OccurrenceUid),
    then: impl FnOnce(Document<MockKernel>) -> Document<MockKernel>,
) -> (Document<MockKernel>, ComponentUid, Vec<String>) {
    let mut source = Document::new(MockKernel::default());
    add_part(&mut source, "Base", 0.0);
    let depth = source.undo_depth();
    let lid = add_part(&mut source, "Lid", 20.0);
    folder.save(&mut source);

    let mut design = Document::new(MockKernel::default());
    let inserted = command(
        &mut design,
        json!({"cmd": "insert_component", "path": FILE, "base": folder.0.to_string_lossy()}),
    );
    let linked: ComponentUid = inserted["component"].as_str().unwrap().parse().unwrap();
    let occurrence: OccurrenceUid = inserted["occurrence"].as_str().unwrap().parse().unwrap();
    let base_here = component_of(&design, "Base:1");
    let lid_here = component_of(&design, "Lid:1");
    assert_eq!(design.assembly().linked_in(lid_here), Some(linked));
    design.set_component_color(lid_here, Some(6)).unwrap();
    design
        .set_component_material(lid_here, Some("steel"))
        .unwrap();
    assert_eq!(set_on(&design, lid_here), (Some(6), Some("steel")));
    also(&mut design, occurrence);

    undo_to(&mut source, depth);
    assert!(!source.assembly().exists(lid));
    let mut source = then(source);
    assert_ne!(add_part(&mut source, "Box", 40.0), lid);
    folder.save(&mut source);

    let lines = design
        .update_link(Some(linked), Some(&folder.0))
        .unwrap()
        .messages;
    assert_eq!(component_of(&design, "Base:1"), base_here);
    let box_here = component_of(&design, "Box:1");
    assert_ne!(box_here, lid_here);
    assert_eq!(design.assembly().linked_in(box_here), Some(linked));
    assert_eq!(design.component_bodies(box_here).len(), 1);
    assert_eq!(set_on(&design, box_here), (None, None));
    (design, lid_here, lines)
}

#[test]
fn a_component_undone_in_the_assembly_is_not_taken_for_the_next_one() {
    let folder = Folder::new("6879-undone");
    let (design, lid, _) = box_comes_in_new(&folder, |_, _| {}, |source| source);
    assert!(!design.assembly().exists(lid));
    assert_eq!(named(&design, "Lid:1"), None);
}

#[test]
fn nor_when_the_assembly_is_saved_and_opened_after_the_undo() {
    let folder = Folder::new("6879-reopened");
    let (design, lid, _) = box_comes_in_new(
        &folder,
        |_, _| {},
        |mut source| {
            // The saved file has the Lid, so the assembly is changed.
            assert!(source.is_modified());
            folder.save(&mut source);
            assert!(folder.text().contains("next_component"));
            folder.open()
        },
    );
    assert!(!design.assembly().exists(lid));
}

#[test]
fn one_that_a_joint_uses_stays_with_what_was_set_on_it() {
    let folder = Folder::new("6879-used");
    let (design, lid, lines) = box_comes_in_new(
        &folder,
        |design, occurrence| {
            let part = named(design, "Lid:1").unwrap();
            command(
                design,
                json!({"cmd": "add_joint", "kind": "rigid",
                       "a": {"occurrence": format!("{occurrence}/{part}"),
                             "geometry": {"point": [0, 0, 0]}},
                       "b": {"geometry": {"point": [20, 0, 0]}}}),
            );
        },
        |source| source,
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("Lid:1 is no longer in ") && l.contains("it stays where it was")),
        "{lines:?}"
    );
    assert_eq!(component_of(&design, "Lid:1"), lid);
    assert_eq!(set_on(&design, lid), (Some(6), Some("steel")));
}

#[test]
fn a_component_added_and_undone_leaves_the_assembly_and_its_file() {
    let folder = Folder::new("6879-unchanged");
    let mut doc = Document::new(MockKernel::default());
    add_part(&mut doc, "Base", 0.0);
    folder.save(&mut doc);
    let saved = folder.text();
    assert!(!saved.contains("next_component"));

    let depth = doc.undo_depth();
    let lid = add_part(&mut doc, "Lid", 20.0);
    assert!(doc.is_modified());
    undo_to(&mut doc, depth);
    assert!(!doc.is_modified());
    folder.save(&mut doc);
    assert_eq!(folder.text(), saved);
    // No file has had its number, so the next one may take it.
    assert_eq!(add_part(&mut doc, "Lid", 20.0), lid);

    // The same once a saved one was undone and that saved.
    folder.save(&mut doc);
    undo_to(&mut doc, depth);
    assert!(doc.is_modified());
    folder.save(&mut doc);
    let saved = folder.text();
    assert!(saved.contains("next_component"));
    assert_ne!(add_part(&mut doc, "Box", 40.0), lid);
    undo_to(&mut doc, depth);
    assert!(!doc.is_modified());
    folder.save(&mut doc);
    assert_eq!(folder.text(), saved);
}
