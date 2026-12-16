// SPDX-License-Identifier: MIT
//! An assembly's own construction geometry and patterns (mitcad#3657) with
//! the mock kernel, in a root with the Assembly policy:
//!
//! - a design whose root and sub-assembly have the Assembly policy is
//!   linked with its components and with chosen parts only (the flat
//!   form), and a sub-assembly inside it is edited in place from the outer
//!   assembly: the outer design's file is opened with the sub-assembly
//!   active, and the holder takes the edit as a whole;
//! - construction planes and axes are made in the root, referencing another
//!   component, frozen in place and kept when that component is deleted; a
//!   Circular Pattern of components turns about that axis; modelling
//!   features are still refused;
//! - one copy of a 2 x 3 pattern of components is released, jointed
//!   elsewhere, and stays released and in place when the quantities change
//!   and after save and reopen; undo gives it back to the pattern; a
//!   Mirror's and a Pattern at Points' copies are released the same way.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::policy::Policy;
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus, FileFormat};
use mitcad_model_api::{DocumentApi, begin_edit_in_place, finish_edit_in_place};

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn added(answer: &Value) -> FeatureUid {
    answer["uid"].as_str().unwrap().parse().unwrap()
}

fn near(found: [f64; 3], wanted: [f64; 3]) -> bool {
    found.iter().zip(&wanted).all(|(a, b)| (a - b).abs() < 1e-6)
}

/// A block of 10 × 10 × 5 at the origin in the active component.
fn block(doc: &mut Document<MockKernel>) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

/// A component with a block, placed at `at` in the active component; the
/// active component again after.
fn part(doc: &mut Document<MockKernel>, name: &str, at: [f64; 3]) -> (ComponentUid, OccurrenceUid) {
    let parent = doc.active_component();
    let made = doc
        .create_component(Some(name), Transform::translation(at), true)
        .unwrap();
    block(doc);
    doc.activate_component(parent).unwrap();
    made
}

/// A new document whose root has the Assembly policy.
fn assembly() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_policy(ComponentUid::ROOT, Policy::ASSEMBLY)
        .unwrap();
    doc
}

/// Where an occurrence's instance is.
fn at(doc: &Document<MockKernel>, occurrence: OccurrenceUid) -> [f64; 3] {
    doc.instances()
        .into_iter()
        .find(|i| i.path.last() == Some(&occurrence))
        .map(|i| i.transform.translation)
        .unwrap_or_else(|| panic!("{occurrence} has no instance"))
}

/// The occurrences of a component whose instances are at `place`.
fn found_at(doc: &Document<MockKernel>, component: ComponentUid, place: [f64; 3]) -> usize {
    doc.instances()
        .into_iter()
        .filter(|i| i.component == component && near(i.transform.translation, place))
        .count()
}

fn occurrence_at(
    doc: &Document<MockKernel>,
    component: ComponentUid,
    place: [f64; 3],
) -> OccurrenceUid {
    doc.instances()
        .into_iter()
        .find(|i| i.component == component && near(i.transform.translation, place))
        .and_then(|i| i.path.last().copied())
        .unwrap_or_else(|| panic!("no instance at {place:?}"))
}

fn count(doc: &Document<MockKernel>, component: ComponentUid) -> usize {
    doc.instances()
        .into_iter()
        .filter(|i| i.component == component)
        .count()
}

fn owned(doc: &Document<MockKernel>, occurrence: OccurrenceUid) -> bool {
    doc.assembly()
        .occurrence(occurrence)
        .is_some_and(|o| o.pattern.is_some())
}

// --- Linking an assembly design and editing its sub-assembly in place ---

/// `outer.mitcad`: a root with the Assembly policy holding Plate (a block
/// at the origin) and Sub, a sub-assembly with the Assembly policy at
/// (0, 30, 0) that holds Leaf (a block). Returns the folder, Sub's uid and
/// Plate's occurrence in the design.
fn outer(name: &str) -> (PathBuf, ComponentUid, OccurrenceUid) {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let mut doc = assembly();
    let (_, plate) = part(&mut doc, "Plate", [0.0; 3]);
    let (sub, _) = doc
        .create_component_with(
            Some("Sub"),
            Transform::translation([0.0, 30.0, 0.0]),
            true,
            Policy::ASSEMBLY,
        )
        .unwrap();
    part(&mut doc, "Leaf", [0.0; 3]);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.save_file(&dir.join("outer.mitcad"), FileFormat::Single)
        .unwrap();
    (dir, sub, plate)
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// A design file opened as the application opens it.
fn open(path: &Path) -> Document<MockKernel> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc = Document::from_json_at(&text, path, MockKernel::default()).unwrap();
    doc.update_links(path.parent()).unwrap();
    doc.recompute();
    doc.mark_saved();
    doc
}

/// The component made for the design's `source` in a linked tree.
fn tree_component(
    doc: &Document<MockKernel>,
    linked: ComponentUid,
    source: ComponentUid,
) -> ComponentUid {
    let link = doc
        .assembly()
        .component(linked)
        .unwrap()
        .link
        .clone()
        .unwrap();
    link.tree
        .expect("linked with its components")
        .components
        .iter()
        .find(|c| c.source == source && !c.gone)
        .map(|c| c.component)
        .unwrap_or_else(|| panic!("no component for {source}"))
}

#[test]
fn a_design_with_assembly_policies_is_linked_with_and_without_its_components() {
    let (dir, sub, plate) = outer("3657-link");
    let mut holder = assembly();
    // With its components: the linked root and Sub keep the Assembly
    // policy, and their base features, the link's, are no violation.
    let reply = run(
        &mut holder,
        json!({"cmd": "insert_component", "path": "outer.mitcad", "base": base(&dir),
               "name": "Outer"}),
    );
    let linked: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    assert_eq!(holder.policy(linked), Policy::ASSEMBLY);
    let inner = tree_component(&holder, linked, sub);
    assert_eq!(holder.policy(inner), Policy::ASSEMBLY);
    assert_eq!(holder.instances().len(), 2, "Plate's and Leaf's blocks");
    let report = query(&holder, json!({"query": "policies"}));
    for owner in report.as_array().unwrap() {
        assert_eq!(owner["violations"], json!(0), "{report}");
    }
    // Read again: still no refusal.
    holder.update_links(Some(&dir)).unwrap();
    assert_eq!(holder.instances().len(), 2);

    // Without its components: Plate alone, as one base feature in a
    // linked component with the design's root policy.
    let reply = run(
        &mut holder,
        json!({"cmd": "insert_component", "path": "outer.mitcad", "base": base(&dir),
               "name": "Flat", "parts": {"occurrences": [plate.to_string()]}}),
    );
    let flat: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    assert_eq!(holder.policy(flat), Policy::ASSEMBLY);
    assert_eq!(holder.component_bodies(flat).len(), 1, "{reply}");

    // Reopened, the same.
    let path = dir.join("holder.mitcad");
    holder.save_file(&path, FileFormat::Single).unwrap();
    let mut reopened = open(&path);
    assert_eq!(reopened.instances().len(), 3);
    // A modelling feature of the holder's own is still refused.
    reopened.activate_component(ComponentUid::ROOT).unwrap();
    let refused = command(
        &mut reopened,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 5, "width": 5, "height": 5, "operation": "new_body"}}),
    );
    assert!(refused.is_err(), "{refused:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_sub_assembly_of_a_linked_design_is_edited_in_place_from_the_outer_assembly() {
    let (dir, sub, _) = outer("3657-nested");
    let mut holder = assembly();
    let reply = run(
        &mut holder,
        json!({"cmd": "insert_component", "path": "outer.mitcad", "base": base(&dir),
               "name": "Outer"}),
    );
    let linked: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let inner = tree_component(&holder, linked, sub);
    assert_eq!(holder.instances().len(), 2);

    // Edit in Place of Sub: the outer design's file, Sub active in it.
    let path = dir.join("outer.mitcad");
    let mut design = open(&path);
    let request = json!({"component": inner.to_string(), "holder": "holder.mitcad"});
    let begun: Value = serde_json::from_str(
        &begin_edit_in_place(&mut design, &holder, &request.to_string())
            .unwrap_or_else(|e| panic!("begin: {e}")),
    )
    .unwrap();
    assert_eq!(begun["name"], json!("Sub"), "{begun}");
    assert_eq!(begun["active"], json!(sub.to_string()), "{begun}");
    assert_eq!(design.active_component(), sub);
    assert!(design.in_place_mode().is_some());

    // A new part in Sub, which takes components only.
    part(&mut design, "Leaf2", [20.0, 0.0, 0.0]);
    let sub_children = design
        .assembly()
        .occurrences
        .iter()
        .filter(|o| o.parent == sub)
        .count();
    assert_eq!(sub_children, 2);
    design.save_file(&path, FileFormat::Single).unwrap();
    design.mark_saved();

    let depth = holder.undo_depth();
    let request = json!({"component": inner.to_string(), "base": base(&dir)});
    let done: Value = serde_json::from_str(
        &finish_edit_in_place(&mut holder, &mut design, &request.to_string())
            .unwrap_or_else(|e| panic!("finish: {e}")),
    )
    .unwrap();
    assert_eq!(done["changed"], json!(true), "{done}");
    // The holder takes the outer design whole: Leaf2's block too, one undo
    // step.
    assert_eq!(holder.instances().len(), 3);
    assert_eq!(holder.undo_depth(), depth + 1, "{done}");
    assert!(design.in_place_mode().is_none());
    holder.undo();
    assert_eq!(holder.instances().len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_part_of_a_linked_design_is_edited_in_the_linked_designs_context() {
    let (dir, sub, _) = outer("3657-gone");
    let mut holder = assembly();
    let reply = run(
        &mut holder,
        json!({"cmd": "insert_component", "path": "outer.mitcad", "base": base(&dir),
               "name": "Outer"}),
    );
    let linked: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let inner = tree_component(&holder, linked, sub);
    // A library part or a plain component is refused as before; a part of
    // the tree is accepted: its context is the linked design's.
    assert!(holder.in_place_context(inner).is_ok());
    assert!(holder.in_place_context(ComponentUid::ROOT).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

// --- An assembly's datums, frozen in place, and patterns about them ---

#[test]
fn assembly_datums_reference_a_component_are_frozen_and_survive_its_deletion() {
    let mut doc = assembly();
    // Hub at (100, 0, 0) with planes of its own: its YZ and XZ planes.
    let (_, hub) = doc
        .create_component(Some("Hub"), Transform::translation([100.0, 0.0, 0.0]), true)
        .unwrap();
    let yz = added(&run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "yz", "distance": 0}}}),
    ));
    let xz = added(&run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xz", "distance": 0}}}),
    ));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (bolt_component, _) = part(&mut doc, "Bolt", [150.0, 0.0, 0.0]);

    // In the root, with the Assembly policy: an axis where Hub's two planes
    // meet and a plane 10 mm beyond its YZ plane.
    let links = |planes: &[FeatureUid]| {
        let mut map = serde_json::Map::new();
        for p in planes {
            map.insert(p.to_string(), json!({"source": hub.to_string()}));
        }
        Value::Object(map)
    };
    let axis = added(&run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_axis",
               "definition": {"type": "two_planes", "plane1": yz, "plane2": xz},
               "datum_links": links(&[yz, xz])}}),
    ));
    let plane = added(&run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": yz, "distance": 10},
               "datum_links": links(&[yz])}}),
    ));
    assert_eq!(doc.feature(axis).unwrap().component, ComponentUid::ROOT);
    assert_eq!(doc.status(axis), Some(&FeatureStatus::Ok));
    assert_eq!(doc.status(plane), Some(&FeatureStatus::Ok));

    // A Circular Pattern of Bolt about the assembly's axis: four copies 50
    // mm round it.
    let bolt = occurrence_at(&doc, bolt_component, [150.0, 0.0, 0.0]).to_string();
    let pattern = added(&run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "circular_pattern",
               "objects": {"type": "components", "occurrences": [bolt]},
               "axis": axis, "quantity": 4, "angle": std::f64::consts::TAU}}),
    ));
    assert_eq!(doc.status(pattern), Some(&FeatureStatus::Ok));
    let places = [
        [150.0, 0.0, 0.0],
        [100.0, 50.0, 0.0],
        [50.0, 0.0, 0.0],
        [100.0, -50.0, 0.0],
    ];
    for place in places {
        assert_eq!(found_at(&doc, bolt_component, place), 1, "{place:?}");
    }

    // Freeze in Place: one undo step each, the links gone.
    let depth = doc.undo_depth();
    let frozen = run(&mut doc, json!({"cmd": "freeze_datum", "feature": axis}));
    assert_eq!(frozen["feature"], json!(axis.to_string()), "{frozen}");
    run(&mut doc, json!({"cmd": "freeze_datum", "feature": plane}));
    assert_eq!(doc.undo_depth(), depth + 2);
    assert!(doc.undo_label().unwrap().starts_with("Freeze "));
    for uid in [axis, plane] {
        let feature = query(&doc, json!({"query": "feature", "uid": uid.to_string()}));
        assert_eq!(
            feature["def"]["definition"]["type"],
            json!("fixed"),
            "{feature}"
        );
        assert!(feature["def"].get("datum_links").is_none(), "{feature}");
        assert_eq!(feature["status"], json!("ok"), "{feature}");
    }
    let datum = query(&doc, json!({"query": "datum", "uid": plane.to_string()}));
    assert!(
        (datum["origin"][0].as_f64().unwrap() - 110.0).abs() < 1e-6,
        "{datum}"
    );
    // Frozen already: refused, with the reason.
    let refused = command(&mut doc, json!({"cmd": "freeze_datum", "feature": axis})).unwrap_err();
    assert!(refused.contains("fixed already"), "{refused}");
    // Only construction geometry is frozen in place.
    let refused =
        command(&mut doc, json!({"cmd": "freeze_datum", "feature": pattern})).unwrap_err();
    assert!(
        refused.contains("construction plane, axis or point"),
        "{refused}"
    );

    // Hub deleted: the datums stay, the pattern still turns about the axis.
    run(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": hub.to_string()}),
    );
    assert!(doc.feature(axis).is_some());
    assert!(doc.feature(plane).is_some());
    assert_eq!(doc.status(axis), Some(&FeatureStatus::Ok));
    assert_eq!(doc.status(pattern), Some(&FeatureStatus::Ok));
    for place in places {
        assert_eq!(found_at(&doc, bolt_component, place), 1, "{place:?}");
    }
    // Reopened, the same.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.instances(), doc.instances());

    // A modelling feature in the root is still refused.
    let refused = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 5, "width": 5, "height": 5, "operation": "new_body"}}),
    );
    assert!(refused.is_err(), "{refused:?}");
}

// --- Releasing a pattern's copy ---

/// A 2 × 3 grid of Part (20 mm along x, 15 mm along y) in an assembly.
fn grid(extra: Value, source: OccurrenceUid) -> Value {
    let mut value = json!({"type": "rectangular_pattern",
        "objects": {"type": "components", "occurrences": [source.to_string()]},
        "direction1": {"axis": "x", "quantity": 2, "distance": 20},
        "direction2": {"axis": "y", "quantity": 3, "distance": 30},
        "distance_type": "extent"});
    for (key, field) in extra.as_object().unwrap() {
        value[key] = field.clone();
    }
    value
}

#[test]
fn a_released_copy_of_a_grid_stays_where_it_is_jointed() {
    let mut doc = assembly();
    let (component, source) = part(&mut doc, "Part", [0.0; 3]);
    let pattern = added(&run(
        &mut doc,
        json!({"cmd": "add_feature", "def": grid(json!({}), source)}),
    ));
    assert_eq!(doc.status(pattern), Some(&FeatureStatus::Ok));
    assert_eq!(count(&doc, component), 6);
    let copy = occurrence_at(&doc, component, [20.0, 15.0, 0.0]);
    assert!(owned(&doc, copy));
    // The components query names the pattern of each copy.
    let tree = query(&doc, json!({"query": "components"}));
    let row = tree["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["uid"] == json!(copy.to_string()))
        .unwrap();
    assert_eq!(row["pattern"], json!(pattern.to_string()), "{row}");
    // A copy the pattern owns is not deleted on its own.
    let refused = command(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": copy.to_string()}),
    );
    assert!(refused.is_err());

    let before = doc.undo_depth();
    let released = run(
        &mut doc,
        json!({"cmd": "release_pattern_copy", "occurrence": copy.to_string()}),
    );
    assert_eq!(
        released["pattern"],
        json!(pattern.to_string()),
        "{released}"
    );
    assert_eq!(doc.undo_depth(), before + 1, "one undo step");
    assert!(doc.undo_label().unwrap().starts_with("Release "));
    assert!(!owned(&doc, copy));
    assert!(near(at(&doc, copy), [20.0, 15.0, 0.0]), "where it was");
    assert_eq!(count(&doc, component), 6, "not made again");
    let feature = query(
        &doc,
        json!({"query": "feature", "uid": pattern.to_string()}),
    );
    assert_eq!(
        feature["def"]["released"],
        json!([{"source": source.to_string(), "step": [1, 1, 0]}]),
        "{feature}"
    );
    let tree = query(&doc, json!({"query": "components"}));
    let row = tree["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["uid"] == json!(copy.to_string()))
        .unwrap();
    assert!(row.get("pattern").is_none(), "{row}");
    // Released twice: refused, it is no copy now.
    let again = command(
        &mut doc,
        json!({"cmd": "release_pattern_copy", "occurrence": copy.to_string()}),
    );
    assert!(again.is_err());

    // Jointed elsewhere: to the ground 200 mm along x.
    let joint = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": copy.to_string(), "geometry": {"point": [0, 0, 0]}},
               "b": {"geometry": {"point": [200, 0, 0]}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    let jointed = at(&doc, copy);
    assert!(!near(jointed, [20.0, 15.0, 0.0]), "{jointed:?}");

    // The quantities changed: 3 × 3, the edit without the released list.
    run(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": pattern.to_string(), "def": grid(
            json!({"direction1": {"axis": "x", "quantity": 3, "distance": 40}}), source)}),
    );
    assert_eq!(doc.status(pattern), Some(&FeatureStatus::Ok));
    assert_eq!(
        count(&doc, component),
        9,
        "eight from the pattern and the released one"
    );
    assert_eq!(
        found_at(&doc, component, [20.0, 15.0, 0.0]),
        0,
        "{:?}",
        at(&doc, copy)
    );
    assert!(near(at(&doc, copy), jointed));
    assert!(!owned(&doc, copy));
    let feature = query(
        &doc,
        json!({"query": "feature", "uid": pattern.to_string()}),
    );
    assert_eq!(
        feature["def"]["released"].as_array().unwrap().len(),
        1,
        "{feature}"
    );
    // And fewer: 2 × 2.
    run(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": pattern.to_string(), "def": grid(
            json!({"direction2": {"axis": "y", "quantity": 2, "distance": 15}}), source)}),
    );
    assert_eq!(count(&doc, component), 4);
    assert!(near(at(&doc, copy), jointed));

    // Saved and reopened: still released, in place.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    assert!(!owned(&reopened, copy));
    assert!(near(at(&reopened, copy), jointed));
    assert_eq!(count(&reopened, component), 4);

    // Undo through the edits and the joint, then the release: the copy is
    // the pattern's again, at its place in the grid.
    for _ in 0..3 {
        run(&mut doc, json!({"cmd": "undo"}));
    }
    assert!(!owned(&doc, copy));
    run(&mut doc, json!({"cmd": "undo"}));
    assert!(owned(&doc, copy));
    assert!(near(at(&doc, copy), [20.0, 15.0, 0.0]));
    assert_eq!(count(&doc, component), 6);
    let feature = query(
        &doc,
        json!({"query": "feature", "uid": pattern.to_string()}),
    );
    assert!(feature["def"].get("released").is_none(), "{feature}");
}

#[test]
fn a_mirrors_copy_is_released_moved_and_deleted() {
    let mut doc = assembly();
    let (component, source) = part(&mut doc, "Part", [20.0, 0.0, 0.0]);
    let mirror = added(&run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "mirror",
               "objects": {"type": "components", "occurrences": [source.to_string()]},
               "plane": "yz"}}),
    ));
    // Its block (10 x 10, from its origin) turned about y = 5, the middle
    // of its contents (mitcad#5135): its origin at (-20, 10, 0).
    let copy = occurrence_at(&doc, component, [-20.0, 10.0, 0.0]);
    run(
        &mut doc,
        json!({"cmd": "release_pattern_copy", "occurrence": copy.to_string()}),
    );
    assert!(!owned(&doc, copy));
    // Moved: it stays where it is put, and the mirror makes no new copy.
    doc.set_occurrence_transform(copy, Transform::translation([-50.0, 0.0, 0.0]), false)
        .unwrap();
    assert!(near(at(&doc, copy), [-50.0, 0.0, 0.0]));
    assert_eq!(count(&doc, component), 2);
    assert_eq!(doc.status(mirror), Some(&FeatureStatus::Ok));
    // Deleted like any occurrence; the mirror still makes none.
    run(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": copy.to_string()}),
    );
    assert_eq!(count(&doc, component), 1);
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(count(&reopened, component), 1);
}

#[test]
fn a_pattern_at_points_copy_is_released_by_its_target() {
    let mut doc = assembly();
    let (component, source) = part(&mut doc, "Part", [20.0, 10.0, 0.0]);
    let target = |p: [f64; 3]| json!({"point": {"point": p}});
    let definition = |targets: Value| {
        json!({"type": "pattern_at_points",
               "objects": {"type": "components", "occurrences": [source.to_string()]},
               "targets": targets})
    };
    let uid = doc
        .add_feature(
            &def(definition(json!([
                target([50.0, 40.0, 0.0]),
                target([80.0, 60.0, 0.0])
            ]))),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(count(&doc, component), 3);
    let copy = occurrence_at(&doc, component, [50.0, 40.0, 0.0]);
    run(
        &mut doc,
        json!({"cmd": "release_pattern_copy", "occurrence": copy.to_string()}),
    );
    assert!(!owned(&doc, copy));
    let feature = query(&doc, json!({"query": "feature", "uid": uid.to_string()}));
    let released = &feature["def"]["released"];
    assert_eq!(released.as_array().unwrap().len(), 1, "{feature}");
    assert!(released[0].get("target").is_some(), "{feature}");
    assert!(released[0].get("step").is_none(), "{feature}");

    // The targets in another order: the same copy stays released.
    doc.edit_feature(
        uid,
        &def(definition(json!([
            target([80.0, 60.0, 0.0]),
            target([50.0, 40.0, 0.0])
        ]))),
    )
    .unwrap();
    assert_eq!(count(&doc, component), 3);
    assert!(!owned(&doc, copy));
    assert_eq!(found_at(&doc, component, [50.0, 40.0, 0.0]), 1);

    // Its target taken away: the released copy stays, the entry goes.
    doc.edit_feature(uid, &def(definition(json!([target([80.0, 60.0, 0.0])]))))
        .unwrap();
    assert_eq!(count(&doc, component), 3);
    assert!(near(at(&doc, copy), [50.0, 40.0, 0.0]));
    let feature = query(&doc, json!({"query": "feature", "uid": uid.to_string()}));
    assert!(feature["def"].get("released").is_none(), "{feature}");

    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.instances(), doc.instances());
}

#[test]
fn only_a_pattern_copy_is_released() {
    let mut doc = assembly();
    let (_, source) = part(&mut doc, "Part", [0.0; 3]);
    let refused = command(
        &mut doc,
        json!({"cmd": "release_pattern_copy", "occurrence": source.to_string()}),
    )
    .unwrap_err();
    assert!(
        refused.contains("not a copy made by a pattern"),
        "{refused}"
    );
}
