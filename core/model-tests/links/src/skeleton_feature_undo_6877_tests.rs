// SPDX-License-Identifier: MIT
//! A linked skeleton's sketch, or the occurrence its construction plane is
//! in, whose addition is undone there after a save (mitcad#6877), with the
//! mock kernel: its number is given to no other feature or occurrence, so
//! that the design that links the skeleton does not follow another one in
//! its place. One added and undone between two saves leaves the design and
//! its file as they were.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Datum;
use mitcad_model::assembly::LinkedReference;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::num;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn uid_of(answer: &Value) -> FeatureUid {
    answer["uid"].as_str().unwrap().parse().unwrap()
}

/// A construction plane `offset` above XY in the active component.
fn add_plane(doc: &mut Document<MockKernel>, offset: f64) -> FeatureUid {
    uid_of(&command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": offset}}}),
    ))
}

/// A sketch on XY with a square of side `size` whose corner is at `at`.
fn add_square(doc: &mut Document<MockKernel>, at: [f64; 2], size: f64) -> FeatureUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    doc.add_rectangle(sketch, at, &num(size), &num(size))
        .unwrap();
    sketch
}

/// Undoes everything done after the first `depth` steps.
fn undo_to(doc: &mut Document<MockKernel>, depth: usize) {
    while doc.undo_depth() > depth {
        doc.undo().unwrap();
    }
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

    /// A design that links `Common.mitcad`, with the linked component and
    /// its occurrence.
    fn part(&self) -> (Document<MockKernel>, ComponentUid, OccurrenceUid) {
        let mut part = Document::new(MockKernel::default());
        let inserted = command(
            &mut part,
            json!({"cmd": "insert_component", "path": "Common.mitcad",
                   "base": self.0.to_string_lossy()}),
        );
        let linked: ComponentUid = inserted["component"].as_str().unwrap().parse().unwrap();
        let occurrence = part.assembly().occurrences_of(linked).next().unwrap().uid;
        (part, linked, occurrence)
    }

    /// Update Link; its lines.
    fn update(&self, part: &mut Document<MockKernel>, linked: ComponentUid) -> Vec<String> {
        part.update_link(Some(linked), Some(&self.0))
            .unwrap()
            .messages
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        mitcad_model::testing::remove_temp(&self.0);
    }
}

fn references(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<LinkedReference> {
    doc.assembly()
        .component(component)
        .and_then(|c| c.link.as_ref())
        .and_then(|l| l.references.clone())
        .expect("linked for its sketches and construction geometry")
        .items
}

/// The linked features of type `kind`.
fn linked_of(doc: &Document<MockKernel>, component: ComponentUid, kind: &str) -> Vec<FeatureUid> {
    references(doc, component)
        .iter()
        .map(|r| r.feature)
        .filter(|uid| doc.feature(*uid).unwrap().def.type_name() == kind)
        .collect()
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

fn plane_height(doc: &Document<MockKernel>, plane: FeatureUid) -> f64 {
    match doc.datum(plane) {
        Some(Datum::Plane(p)) => p.origin[2],
        other => panic!("not a plane: {other:?}"),
    }
}

/// The line that a linked feature's design no longer has it.
fn says_gone(lines: &[String]) -> bool {
    lines.iter().any(|l| {
        l.starts_with("Common: ")
            && l.contains(" is not in ")
            && l.contains("Common.mitcad as this design uses it; it keeps its last geometry")
    })
}

/// A square sketched in the skeleton, saved and projected by a design that
/// links it; the sketch undone there, `then` done, `add` done and saved:
/// the design keeps the square and says so. The design, its linked
/// component and the linked square.
fn square_stays(
    folder: &Folder,
    then: impl FnOnce(&Folder, Document<MockKernel>) -> Document<MockKernel>,
    add: impl FnOnce(&mut Document<MockKernel>) -> FeatureUid,
) -> (Document<MockKernel>, ComponentUid, FeatureUid) {
    let mut source = Document::new(MockKernel::default());
    add_plane(&mut source, 7.0);
    let depth = source.undo_depth();
    let square = add_square(&mut source, [0.0, 0.0], 10.0);
    folder.save(&mut source, "Common.mitcad");

    let (mut part, linked, occurrence) = folder.part();
    let followed = linked_of(&part, linked, "sketch");
    assert_eq!(followed.len(), 1);
    let followed = followed[0];
    let target = part.add_sketch(SketchPlane::Xy).unwrap().uid;
    command(
        &mut part,
        json!({"cmd": "sketch.project", "sketch": target, "source": {"sketch": followed},
               "linked": true, "occurrence": occurrence.to_string()}),
    );
    assert!(has_point(&part, target, [10.0, 10.0]));

    undo_to(&mut source, depth);
    assert!(source.feature(square).is_none());
    let mut source = then(folder, source);
    assert_ne!(add(&mut source), square);
    folder.save(&mut source, "Common.mitcad");

    let lines = folder.update(&mut part, linked);
    assert!(says_gone(&lines), "{lines:?}");
    assert!(has_point(&part, followed, [10.0, 10.0]));
    assert!(has_point(&part, target, [10.0, 10.0]));
    let kept = references(&part, linked);
    assert!(kept.iter().any(|r| r.feature == followed && r.gone));
    assert!(part.status(target).is_some_and(|s| s.is_ok()));
    (part, linked, followed)
}

/// The next sketch comes in beside the one that stays.
fn next_sketch_comes_beside(
    name: &str,
    then: impl FnOnce(&Folder, Document<MockKernel>) -> Document<MockKernel>,
) {
    let folder = Folder::new(name);
    let (part, linked, followed) =
        square_stays(&folder, then, |doc| add_square(doc, [20.0, 0.0], 6.0));
    assert!(!has_point(&part, followed, [26.0, 6.0]));
    let sketches = linked_of(&part, linked, "sketch");
    assert_eq!(sketches.len(), 2);
    let new = sketches.into_iter().find(|uid| *uid != followed).unwrap();
    assert!(has_point(&part, new, [26.0, 6.0]));
}

#[test]
fn a_sketch_undone_in_the_skeleton_is_not_taken_for_the_next_one() {
    next_sketch_comes_beside("6877-undone", |_, source| source);
}

#[test]
fn nor_when_the_skeleton_is_saved_and_opened_after_the_undo() {
    next_sketch_comes_beside("6877-reopened", |folder, mut source| {
        // The saved file has the sketch, so the design is changed.
        assert!(source.is_modified());
        folder.save(&mut source, "Common.mitcad");
        assert!(folder.text("Common.mitcad").contains("next_feature"));
        folder.open("Common.mitcad")
    });
}

#[test]
fn a_construction_plane_does_not_take_the_undone_sketchs_place() {
    let folder = Folder::new("6877-kinds");
    let (part, linked, followed) =
        square_stays(&folder, |_, source| source, |doc| add_plane(doc, 12.0));
    assert_eq!(linked_of(&part, linked, "sketch"), [followed]);
    let planes = linked_of(&part, linked, "construction_plane");
    assert_eq!(planes.len(), 2);
    assert!((plane_height(&part, planes[1]) - 12.0).abs() < 1e-6);
}

#[test]
fn a_plane_in_an_undone_occurrence_is_not_taken_for_the_next_occurrences() {
    let folder = Folder::new("6877-occurrence");
    // A component with a plane 7 mm up, placed at the origin and, saved
    // with it, at z = 100.
    let up = |z: f64| Transform::translation([0.0, 0.0, z]);
    let mut source = Document::new(MockKernel::default());
    let (frame, first) = source
        .create_component(Some("Frame"), Transform::IDENTITY, true)
        .unwrap();
    add_plane(&mut source, 7.0);
    source.activate_component(ComponentUid::ROOT).unwrap();
    let depth = source.undo_depth();
    let second = source
        .add_occurrence(frame, ComponentUid::ROOT, up(100.0))
        .unwrap();
    folder.save(&mut source, "Common.mitcad");

    let (mut part, linked, occurrence) = folder.part();
    let of = |doc: &Document<MockKernel>, at: OccurrenceUid| {
        references(doc, linked)
            .into_iter()
            .find(|r| r.occurrences == [at])
            .unwrap_or_else(|| panic!("no plane of {at}"))
    };
    let followed = of(&part, second).feature;
    assert!((plane_height(&part, followed) - 107.0).abs() < 1e-6);
    let lowest = of(&part, first).feature;
    let on_plane = uid_of(&command(
        &mut part,
        json!({"cmd": "sketch.create", "plane": followed.to_string(),
               "occurrence": occurrence.to_string()}),
    ));

    undo_to(&mut source, depth);
    assert!(source.assembly().occurrence(second).is_none());
    let third = source
        .add_occurrence(frame, ComponentUid::ROOT, up(50.0))
        .unwrap();
    assert_ne!(third, second);
    folder.save(&mut source, "Common.mitcad");

    let lines = folder.update(&mut part, linked);
    assert!(says_gone(&lines), "{lines:?}");
    let kept = of(&part, second);
    assert!(kept.gone && kept.feature == followed);
    assert!((plane_height(&part, followed) - 107.0).abs() < 1e-6);
    let sketch = part.sketch_output(on_plane).unwrap();
    assert!((sketch.frame.origin[2] - 107.0).abs() < 1e-6);
    // The one that stayed is followed, the new one is beside them.
    assert_eq!(of(&part, first).feature, lowest);
    let new = of(&part, third);
    assert!(!new.gone);
    assert!((plane_height(&part, new.feature) - 57.0).abs() < 1e-6);
    assert_eq!(references(&part, linked).len(), 3);
}

#[test]
fn a_sketch_added_and_undone_leaves_the_design_and_its_file() {
    let folder = Folder::new("6877-unchanged");
    let mut doc = Document::new(MockKernel::default());
    let (frame, _) = doc
        .create_component(Some("Frame"), Transform::IDENTITY, false)
        .unwrap();
    add_plane(&mut doc, 7.0);
    folder.save(&mut doc, "Common.mitcad");
    let saved = folder.text("Common.mitcad");
    assert!(!saved.contains("next_feature") && !saved.contains("next_occurrence"));

    let depth = doc.undo_depth();
    let square = add_square(&mut doc, [0.0, 0.0], 10.0);
    let place = |doc: &mut Document<MockKernel>| {
        doc.add_occurrence(frame, ComponentUid::ROOT, Transform::IDENTITY)
            .unwrap()
    };
    let placed = place(&mut doc);
    assert!(doc.is_modified());
    undo_to(&mut doc, depth);
    assert!(!doc.is_modified());
    folder.save(&mut doc, "Common.mitcad");
    assert_eq!(folder.text("Common.mitcad"), saved);
    // No file has had their numbers, so the next ones may take them.
    assert_eq!(add_square(&mut doc, [0.0, 0.0], 8.0), square);
    assert_eq!(place(&mut doc), placed);

    // The same once saved ones were undone and that saved.
    folder.save(&mut doc, "Common.mitcad");
    undo_to(&mut doc, depth);
    assert!(doc.is_modified());
    folder.save(&mut doc, "Common.mitcad");
    let saved = folder.text("Common.mitcad");
    assert!(saved.contains("next_feature") && saved.contains("next_occurrence"));
    assert_ne!(add_square(&mut doc, [0.0, 0.0], 6.0), square);
    assert_ne!(place(&mut doc), placed);
    undo_to(&mut doc, depth);
    assert!(!doc.is_modified());
    folder.save(&mut doc, "Common.mitcad");
    assert_eq!(folder.text("Common.mitcad"), saved);
}

#[test]
fn a_redo_brings_the_saved_sketch_back_with_its_number() {
    let folder = Folder::new("6877-redo");
    let mut doc = Document::new(MockKernel::default());
    let square = add_square(&mut doc, [0.0, 0.0], 10.0);
    folder.save(&mut doc, "Common.mitcad");
    let saved = folder.text("Common.mitcad");
    undo_to(&mut doc, 0);
    while doc.redo().is_some() {}
    assert!(doc.feature(square).is_some());
    assert!(!doc.is_modified());
    folder.save(&mut doc, "Common.mitcad");
    assert_eq!(folder.text("Common.mitcad"), saved);
}

#[test]
fn a_script_still_gives_a_feature_the_number_it_asks_for() {
    let folder = Folder::new("6877-asked");
    let mut doc = Document::new(MockKernel::default());
    add_plane(&mut doc, 7.0);
    let depth = doc.undo_depth();
    let second = add_plane(&mut doc, 8.0);
    let third = add_plane(&mut doc, 9.0);
    folder.save(&mut doc, "Common.mitcad");
    undo_to(&mut doc, depth);
    let asked = uid_of(&command(
        &mut doc,
        json!({"cmd": "add_feature", "uid": second.to_string(),
               "def": {"type": "construction_plane",
                       "definition": {"type": "offset", "plane": "xy", "distance": 10}}}),
    ));
    assert_eq!(asked, second);
    // The next one counts on from the saved ones.
    let next = add_plane(&mut doc, 11.0);
    assert!(next > third, "{next}");
}
