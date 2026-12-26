// SPDX-License-Identifier: MIT
//! A linked assembly, or skeleton, of which an older version is restored, or
//! opened and saved over the later one (mitcad#6880), with the mock kernel:
//! the numbers that a component, its occurrence and a sketch of the later
//! version had are given to no other ones, so that the design that links it
//! does not take the next ones for them. `core.vcs` restores through the
//! version history itself. A new design saved over the file is no version of
//! it and keeps the numbers of its own.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::file::SaveStamp;
use mitcad_model::file::parameter_numbers::{numbers_had, with_next_numbers};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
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
fn add_part(doc: &mut Document<MockKernel>, name: &str, x: f64) -> (ComponentUid, OccurrenceUid) {
    let placed = doc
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
    placed
}

/// A sketch on XY with a square of side `size` whose corner is at `at`.
fn add_square(doc: &mut Document<MockKernel>, at: [f64; 2], size: f64) -> FeatureUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    doc.add_rectangle(sketch, at, &num(size), &num(size))
        .unwrap();
    sketch
}

/// The component placed by the occurrence named `name` (`Lid:1`).
fn component_of(doc: &Document<MockKernel>, name: &str) -> Option<ComponentUid> {
    let a = doc.assembly();
    a.occurrences
        .iter()
        .find(|o| a.occurrence_name(o.uid) == name)
        .map(|o| o.component)
}

/// The color chosen for a component and its default material.
fn set_on(doc: &Document<MockKernel>, component: ComponentUid) -> (Option<u8>, Option<&str>) {
    (
        doc.assembly().component(component).unwrap().color,
        doc.component_material(component),
    )
}

/// Whether the evaluated sketch has a point at `at` (in its coordinates).
fn has_point(doc: &Document<MockKernel>, sketch: FeatureUid, at: [f64; 2]) -> bool {
    doc.sketch_output(sketch).is_some_and(|out| {
        out.solved
            .points
            .values()
            .any(|p| (p[0] - at[0]).abs() < 1e-6 && (p[1] - at[1]).abs() < 1e-6)
    })
}

/// A folder with the linked design's file.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        Self(mitcad_model::testing::unique_temp_dir(name))
    }

    fn file(&self) -> PathBuf {
        self.0.join(FILE)
    }

    /// Saves as the application does, the design then being that file's;
    /// the text written.
    fn save(&self, doc: &mut Document<MockKernel>) -> String {
        let text = doc.save_file(&self.file(), FileFormat::Single).unwrap();
        doc.mark_saved();
        text
    }

    /// A design that links the file, with the linked component and its
    /// occurrence.
    fn link(&self) -> (Document<MockKernel>, ComponentUid, OccurrenceUid) {
        let mut design = Document::new(MockKernel::default());
        let inserted = command(
            &mut design,
            json!({"cmd": "insert_component", "path": FILE, "base": self.0.to_string_lossy()}),
        );
        let component = inserted["component"].as_str().unwrap().parse().unwrap();
        let occurrence = inserted["occurrence"].as_str().unwrap().parse().unwrap();
        (design, component, occurrence)
    }

    /// Update Link; its lines.
    fn update(&self, design: &mut Document<MockKernel>, linked: ComponentUid) -> Vec<String> {
        design
            .update_link(Some(linked), Some(&self.0))
            .unwrap()
            .messages
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        mitcad_model::testing::remove_temp(&self.0);
    }
}

/// `earlier` in the place of the file's text, as a restore writes it
/// (`ProjectRepo::restore`), and opened.
fn restored(earlier: &str, file: &Path) -> Document<MockKernel> {
    let later = std::fs::read_to_string(file).unwrap();
    let text = with_next_numbers(earlier, numbers_had(&later)).unwrap();
    std::fs::write(file, &text).unwrap();
    let mut doc = Document::from_json_at(&text, file, MockKernel::default()).unwrap();
    doc.recompute();
    doc.mark_saved();
    doc
}

/// `earlier` opened from the history, a design without a file, and saved
/// over the design.
fn saved_over(earlier: &str, file: &Path) -> Document<MockKernel> {
    let mut doc = Document::from_json(earlier, MockKernel::default()).unwrap();
    doc.recompute();
    doc.save_file(file, FileFormat::Single).unwrap();
    doc.mark_saved();
    doc
}

/// The assembly saved with `Base` and then with `Lid` too, and a design that
/// links the later one and has a color and a material set on its `Lid`.
/// `replace` puts the earlier version in the file, `Box` is added and saved,
/// and Update Link: `Box` is a component of its own with nothing set on it.
fn box_comes_in_new(name: &str, replace: impl FnOnce(&str, &Path) -> Document<MockKernel>) {
    let folder = Folder::new(name);
    let mut source = Document::new(MockKernel::default());
    add_part(&mut source, "Base", 0.0);
    let earlier = folder.save(&mut source);
    let lid = add_part(&mut source, "Lid", 20.0);
    folder.save(&mut source);

    let (mut design, linked, _) = folder.link();
    let base_here = component_of(&design, "Base:1").unwrap();
    let lid_here = component_of(&design, "Lid:1").unwrap();
    design.set_component_color(lid_here, Some(6)).unwrap();
    design
        .set_component_material(lid_here, Some("steel"))
        .unwrap();
    assert_eq!(set_on(&design, lid_here), (Some(6), Some("steel")));

    let mut source = replace(&earlier, &folder.file());
    assert_eq!(component_of(&source, "Lid:1"), None);
    let added = add_part(&mut source, "Box", 40.0);
    assert_ne!(added.0, lid.0);
    assert_ne!(added.1, lid.1);
    folder.save(&mut source);

    folder.update(&mut design, linked);
    assert_eq!(component_of(&design, "Base:1"), Some(base_here));
    let box_here = component_of(&design, "Box:1").unwrap();
    assert_ne!(box_here, lid_here);
    assert_eq!(design.assembly().linked_in(box_here), Some(linked));
    assert_eq!(design.component_bodies(box_here).len(), 1);
    assert_eq!(set_on(&design, box_here), (None, None));
    // Nothing uses the Lid, so it is gone.
    assert!(!design.assembly().exists(lid_here));
    assert_eq!(component_of(&design, "Lid:1"), None);
}

#[test]
fn a_component_of_a_later_version_is_not_taken_for_the_next_one() {
    box_comes_in_new("6880-restored", restored);
}

#[test]
fn nor_when_the_older_version_is_saved_over_the_assembly() {
    box_comes_in_new("6880-saved-over", saved_over);
}

#[test]
fn a_sketch_of_a_later_version_is_not_taken_for_the_next_one() {
    let folder = Folder::new("6880-sketch");
    let mut source = Document::new(MockKernel::default());
    command(
        &mut source,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 7}}}),
    );
    let earlier = folder.save(&mut source);
    let square = add_square(&mut source, [0.0, 0.0], 10.0);
    folder.save(&mut source);

    let (mut design, linked, occurrence) = folder.link();
    let sketches = |design: &Document<MockKernel>| -> Vec<FeatureUid> {
        let component = design.assembly().component(linked).unwrap();
        let references = component.link.as_ref().unwrap().references.as_ref();
        references
            .unwrap()
            .items
            .iter()
            .map(|r| r.feature)
            .filter(|uid| design.feature(*uid).unwrap().def.type_name() == "sketch")
            .collect()
    };
    let followed = sketches(&design)[0];
    let target = design.add_sketch(SketchPlane::Xy).unwrap().uid;
    command(
        &mut design,
        json!({"cmd": "sketch.project", "sketch": target, "source": {"sketch": followed},
               "linked": true, "occurrence": occurrence.to_string()}),
    );
    assert!(has_point(&design, target, [10.0, 10.0]));

    let mut source = restored(&earlier, &folder.file());
    assert_ne!(add_square(&mut source, [20.0, 0.0], 6.0), square);
    folder.save(&mut source);

    // The one the design uses stays as it was; the new one is beside it.
    let lines = folder.update(&mut design, linked);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("as this design uses it; it keeps its last geometry")),
        "{lines:?}"
    );
    assert!(has_point(&design, followed, [10.0, 10.0]));
    assert!(has_point(&design, target, [10.0, 10.0]));
    assert!(!has_point(&design, followed, [26.0, 6.0]));
    let now = sketches(&design);
    assert_eq!(now.len(), 2);
    let new = now.into_iter().find(|uid| *uid != followed).unwrap();
    assert!(has_point(&design, new, [26.0, 6.0]));
}

/// A design made again by the same steps over the file of one with more in it
/// (a script run twice, the first one's design worked on in between) is the
/// same file as in an empty folder, and its next ones the same.
#[test]
fn a_new_design_saved_over_the_assembly_is_numbered_as_anywhere_else() {
    let made = || {
        let mut doc = Document::new(MockKernel::default());
        add_part(&mut doc, "Base", 0.0);
        doc
    };
    let next_ones = |mut doc: Document<MockKernel>| {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        (sketch, add_part(&mut doc, "Box", 40.0))
    };
    let folder = Folder::new("6880-made-again");
    let mut first = made();
    let alone = folder.save(&mut first);
    let expected = next_ones(made());

    let ways: [fn(&Document<MockKernel>, &Path); 3] = [
        |doc, file| {
            doc.save_file(file, FileFormat::Single).unwrap();
        },
        |doc, file| std::fs::write(file, doc.to_json_over(file)).unwrap(),
        |doc, file| {
            let stamp = SaveStamp {
                time: "2026-12-01T10:00:00Z".to_owned(),
                by: String::new(),
                with: "MitCad".to_owned(),
            };
            doc.save_file_stamped(file, FileFormat::Single, &stamp)
                .unwrap();
        },
    ];
    for save in ways {
        // The design of the file worked on: a Lid more.
        let mut worked_on =
            Document::from_json_at(&alone, &folder.file(), MockKernel::default()).unwrap();
        worked_on.recompute();
        add_part(&mut worked_on, "Lid", 20.0);
        folder.save(&mut worked_on);

        let again = made();
        save(&again, &folder.file());
        let mut text: Value =
            serde_json::from_str(&std::fs::read_to_string(folder.file()).unwrap()).unwrap();
        // When it was saved is no part of the design.
        text.as_object_mut().unwrap().remove("statistics");
        assert_eq!(text, serde_json::from_str::<Value>(&alone).unwrap());
        assert_eq!(next_ones(again), expected);
        let reopened = Document::load_design(&folder.file(), MockKernel::default()).unwrap();
        assert_eq!(next_ones(reopened), expected);
    }
}
