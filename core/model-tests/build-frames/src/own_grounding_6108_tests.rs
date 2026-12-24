// SPDX-License-Identifier: MIT
//! The Build tab's own grounding while Ground first component is on
//! (mitcad#6108, the preference of mitcad#6033): its first part in an empty
//! root is grounded when it is placed without a pick, as with the
//! preference off, and one placed on a plane is held by its joint alone and
//! follows the plane; a timber frame, a casework and a gear drive placed
//! first are not grounded either. New Component after them follows the
//! preference again, also after a refused Build command.

use serde_json::{Value, json};

use mitcad_model::expr::LengthUnit;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::policy::DesignPreset;
use mitcad_model::project_policy::StartPreset;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, SketchDisplay};
use mitcad_model_tests_support::test_library::*;

/// The occurrences placed in the root, with whether each is grounded.
fn in_root(doc: &Document<MockKernel>) -> Vec<(OccurrenceUid, bool)> {
    doc.assembly()
        .occurrences
        .iter()
        .filter(|o| o.parent == ComponentUid::ROOT)
        .map(|o| (o.uid, o.grounded))
        .collect()
}

/// A design with an empty root and the preference on.
fn empty_root() -> Document<MockKernel> {
    let mut doc = design();
    doc.set_ground_first_component(true);
    assert!(in_root(&doc).is_empty());
    doc
}

fn run(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let text = value.to_string();
    command(doc, value).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// The one occurrence of the root is not grounded.
fn first_is_free(doc: &Document<MockKernel>, what: &str) {
    let placed = in_root(doc);
    assert_eq!(placed.len(), 1, "{what}: {placed:?}");
    assert!(!placed[0].1, "{what} is grounded");
    assert!(doc.ground_first_component(), "{what}: the preference stays");
}

#[test]
fn a_first_profile_on_a_plane_of_an_assembly_design_is_held_by_its_joint() {
    let mut doc = Document::new_design_start(
        MockKernel::default(),
        LengthUnit::Millimetre,
        StartPreset::BuiltIn(DesignPreset::Assembly),
        &SketchDisplay::default(),
        true,
    );
    doc.set_link_resolver(Some(TestLibrary::new()));
    doc.set_ground_first_component(true);
    assert!(in_root(&doc).is_empty());
    let placed = place(
        &mut doc,
        json!({"part": part("p30"), "at": {"geometry": "xy", "point": [100.0, 50.0, 0.0]},
               "length": 500}),
    );
    all_ok(&doc);
    assert_eq!(placed["place"], "geometry", "{placed}");
    assert!(placed["joint"].is_string(), "{placed}");
    first_is_free(&doc, "a profile on a plane");
}

#[test]
fn a_first_profile_on_a_construction_plane_follows_the_plane() {
    let mut doc = empty_root();
    let plane = run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 200}}}),
    )["uid"]
        .clone();
    let part = place(
        &mut doc,
        json!({"part": part("p30"), "at": {"geometry": plane, "point": [0.0, 0.0, 200.0]},
               "length": 500}),
    );
    all_ok(&doc);
    first_is_free(&doc, "a profile on a construction plane");
    let at = |doc: &Document<MockKernel>| placed(doc, occurrence(&part)).translation;
    assert!(close(at(&doc), [0.0, 0.0, 200.0]), "{:?}", at(&doc));
    run(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": plane, "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 350}}}),
    );
    all_ok(&doc);
    assert!(close(at(&doc), [0.0, 0.0, 350.0]), "{:?}", at(&doc));
}

#[test]
fn a_first_profile_without_a_pick_is_grounded_by_the_build_tab() {
    // The same with the preference off and on: the Build tab's own rule.
    for on in [false, true] {
        let mut doc = design();
        doc.set_ground_first_component(on);
        let placed = first(&mut doc, "p30", [10.0, 20.0, 0.0], 500.0);
        assert_eq!(placed["place"], "grounded", "{placed}");
        assert_eq!(in_root(&doc), vec![(occurrence(&placed), true)]);
        assert_eq!(doc.ground_first_component(), on);
    }
}

#[test]
fn a_first_frame_casework_or_gear_drive_is_not_grounded() {
    let mut doc = empty_root();
    run(
        &mut doc,
        json!({"cmd": "build_frame", "kind": "wall", "part": part("rows98"),
               "start": [0.0, 0.0, 0.0], "end": [2400.0, 0.0, 0.0], "height": 2400,
               "spacing": 600}),
    );
    first_is_free(&doc, "a timber frame");

    let mut doc = empty_root();
    // Boxes with their faces and outlines, for the box's joints.
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    run(
        &mut doc,
        json!({"cmd": "add_casework", "type": "box", "width": 200, "depth": 120, "height": 80,
               "corner": "butt", "material": "plywood_birch"}),
    );
    first_is_free(&doc, "a casework");

    let mut doc = empty_root();
    run(
        &mut doc,
        json!({"cmd": "add_gear_drive", "drive": {"type": "planetary", "module": 1,
               "face_width": 8, "sun_teeth": 18, "planet_teeth": 30, "planets": 3,
               "fixed": "ring", "planet_bore": 6}}),
    );
    first_is_free(&doc, "a gear drive");
}

#[test]
fn new_component_follows_the_preference_after_a_refused_build_command() {
    let mut doc = empty_root();
    command(
        &mut doc,
        json!({"cmd": "build_place", "part": part("no_such_part"), "length": 500}),
    )
    .expect_err("the library has no such part");
    assert!(in_root(&doc).is_empty());
    run(
        &mut doc,
        json!({"cmd": "create_component", "name": "Base", "activate": false}),
    );
    let placed = in_root(&doc);
    assert_eq!(placed.len(), 1);
    assert!(placed[0].1, "New Component grounds the first component");
}
