// SPDX-License-Identifier: MIT
//! What an edit of an assembly must not work out again, and a question that
//! must not end the application (mitcad#7018), with the mock kernel:
//! the features a recompute evaluates are counted.
//!
//! - `joint_dof` of a component that its pattern has not placed yet is
//!   refused in words.
//! - Moving a sub-assembly leaves the features that take geometry from one
//!   part in it into another as they are; one part moved does not.
//! - A joint or a rename leaves an Envelope and a component Move as they
//!   are; what they do read evaluates them again.
//! - Undo and redo of Transparent and of a Browser folder recompute nothing.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, EntityUid, FeatureUid, OccurrenceUid};
use mitcad_model::sketch::Ref;
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::RegionKey;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    let result: Value = match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    };
    assert!(result["error"].is_null(), "{text}: {result}");
    result
}

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

/// A 10 x 10 rectangle on a sketch of its own in the active component: the
/// sketch, one of the rectangle's lines and its region.
fn rectangle(doc: &mut Document<MockKernel>) -> (FeatureUid, EntityUid, RegionKey) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let made = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap();
    (sketch, made.curves[0], made.region)
}

/// A component with a block in the root at `x`.
fn block(doc: &mut Document<MockKernel>, name: &str, x: f64) -> OccurrenceUid {
    let (_, placed) = doc
        .create_component(Some(name), shift(x, 0.0, 0.0), true)
        .unwrap();
    let made = json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
                      "width": 10, "height": 5, "operation": "new_body"});
    doc.add_feature(&def(made), None).unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    placed
}

/// A slider of `part` on the root's own geometry at `x`.
fn slider(doc: &mut Document<MockKernel>, part: &str, x: f64) -> Value {
    run(
        doc,
        json!({"cmd": "add_joint", "kind": "slider",
               "a": {"occurrence": part, "geometry": {"point": [0, 0, 0]}},
               "b": {"geometry": {"point": [x, 0, 0]}}}),
    )
}

#[test]
fn joint_dof_of_a_component_that_is_not_placed_is_refused_in_words() {
    let mut doc = Document::new(MockKernel::default());
    let seed = block(&mut doc, "Seed", 50.0);
    let before = doc.features().count();
    let pattern = json!({"type": "circular_pattern",
                         "objects": {"type": "components", "occurrences": [seed.to_string()]},
                         "axis": "z", "quantity": 4, "angle": std::f64::consts::TAU});
    doc.add_feature(&def(pattern), None).unwrap();
    let copy = doc
        .assembly()
        .occurrences
        .iter()
        .find(|o| o.pattern.is_some())
        .expect("a copy")
        .uid;
    let ask = |doc: &Document<MockKernel>, o: OccurrenceUid| {
        doc.query(&json!({"query": "joint_dof", "occurrence": o.to_string()}).to_string())
            .map(|text| serde_json::from_str::<Value>(&text).unwrap())
            .map_err(|e| e.to_string())
    };
    assert_eq!(
        ask(&doc, copy).unwrap()["occurrence"],
        json!(copy.to_string())
    );
    // Rolled back before the pattern: the copy is in the design, and it is
    // placed nowhere.
    doc.set_marker(before).unwrap();
    let refused = ask(&doc, copy).unwrap_err();
    assert!(
        refused.contains("not placed at this point of the timeline"),
        "{refused}"
    );
    assert!(!refused.contains(&copy.to_string()), "{refused}");
    // The seed is asked about as before.
    assert_eq!(ask(&doc, seed).unwrap()["dof"], json!(6));
    let end = doc.features().count();
    doc.set_marker(end).unwrap();
    assert_eq!(ask(&doc, copy).unwrap()["dof"], json!(0));
}

/// A bearing at `x` with a ring and a cage whose sketch projects a line of
/// the ring's and is extruded: the bearing's and the cage's occurrences.
fn bearing(doc: &mut Document<MockKernel>) -> (OccurrenceUid, OccurrenceUid, OccurrenceUid) {
    let (bearing, whole) = doc
        .add_component(Some("Bearing"), ComponentUid::ROOT, shift(50.3, 0.1, 0.7))
        .unwrap();
    let (ring, ring_at) = doc
        .add_component(Some("Ring"), bearing, shift(0.1, 0.2, 0.3))
        .unwrap();
    let (cage, cage_at) = doc
        .add_component(Some("Cage"), bearing, shift(20.7, 0.0, 0.0))
        .unwrap();
    doc.activate_component(ring).unwrap();
    let (source, line, _) = rectangle(doc);
    doc.activate_component(cage).unwrap();
    let (sketch, _, region) = rectangle(doc);
    doc.project_sketch_geometry(
        sketch,
        source,
        Some(&[Ref::Curve(line)]),
        true,
        Some(&[whole, ring_at]),
        Some(&[whole, cage_at]),
        false,
        false,
    )
    .unwrap();
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    (whole, ring_at, cage_at)
}

#[test]
fn moving_a_sub_assembly_evaluates_none_of_its_in_context_features() {
    let mut doc = Document::new(MockKernel::default());
    let (whole, ring, _) = bearing(&mut doc);
    for by in [shift(100.0, 3.3, -7.1), shift(-0.1, 0.2, 1e3)] {
        doc.set_occurrence_transform(whole, by, false).unwrap();
        assert_eq!(doc.placement(whole), Some(by));
        assert_eq!(doc.stats().evaluated, Vec::<FeatureUid>::new());
        // Nothing evaluated again from an empty cache is another result.
        let versions = doc.versions();
        doc.try_recompute_all().unwrap();
        assert_eq!(doc.versions(), versions);
    }
    // A part moved in it changes what the cage's sketch sees.
    doc.set_occurrence_transform(ring, shift(1.0, 0.0, 0.0), false)
        .unwrap();
    let evaluated = doc.stats().evaluated;
    let first = evaluated.first().map(|uid| doc.feature(*uid).unwrap());
    assert_eq!(first.map(|f| f.def.type_name()), Some("sketch"));
}

#[test]
fn a_joint_or_a_rename_leaves_an_envelope_and_a_move_as_they_are() {
    let mut doc = Document::new(MockKernel::default());
    let machine = block(&mut doc, "Machine", 0.0);
    let carried = block(&mut doc, "Carried", 100.0);
    block(&mut doc, "Slide", 200.0);
    let envelope = doc
        .add_feature(
            &def(json!({"type": "envelope", "occurrence": machine.to_string(), "detail": 10})),
            None,
        )
        .unwrap()
        .uid;
    let moved = doc
        .add_feature(
            &def(
                json!({"type": "move_occurrence", "occurrences": [carried.to_string()],
                        "transform": {"type": "point_to_point", "origin": "middle",
                                      "to": {"point": [105, 5, 40]}}}),
            ),
            None,
        )
        .unwrap()
        .uid;
    for uid in [envelope, moved] {
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    }
    let lifted = doc.placement(carried).unwrap().translation;
    assert_eq!(lifted, [100.0, 0.0, 37.5]);
    let joint = slider(&mut doc, "Slide:1", 200.0);
    assert_eq!(joint["solved"], json!(true), "{joint}");
    let evaluated = doc.stats().evaluated;
    assert!(
        !evaluated.contains(&envelope) && !evaluated.contains(&moved),
        "{evaluated:?}"
    );
    // A rename recomputes nothing, and neither does the next edit evaluate
    // them for it.
    let slide = doc
        .assembly()
        .components
        .iter()
        .find(|c| c.name == "Slide")
        .unwrap()
        .uid;
    doc.rename_component(slide, "Carriage").unwrap();
    doc.try_recompute().unwrap();
    assert_eq!(doc.stats().evaluated, Vec::<FeatureUid>::new());
    // A component more is read by the Envelope (mitcad#1321).
    block(&mut doc, "Late", 300.0);
    doc.try_recompute().unwrap();
    assert_eq!(doc.status(envelope), Some(&FeatureStatus::Ok));
}

#[test]
fn transparent_and_folders_recompute_nothing_in_undo_and_redo() {
    let mut doc = Document::new(MockKernel::default());
    let part = block(&mut doc, "Part", 0.0).to_string();
    slider(&mut doc, "Part:1", 0.0);
    let recomputes = doc.recompute_count();
    for command in [
        json!({"cmd": "set_occurrence_transparent", "occurrence": part, "transparent": true}),
        json!({"cmd": "set_occurrence_folder", "occurrence": part, "folder": "Rails"}),
    ] {
        run(&mut doc, command.clone());
        let shown = doc.assembly().occurrences[0].clone();
        assert!(doc.undo().is_some());
        assert_ne!(doc.assembly().occurrences[0], shown);
        assert!(doc.redo().is_some());
        assert_eq!(doc.assembly().occurrences[0], shown);
        assert_eq!(doc.recompute_count(), recomputes, "{command}");
    }
    // A rename between two of them, undone with both.
    let component = doc.assembly().occurrences[0].component;
    doc.rename_component(component, "Rail").unwrap();
    while doc
        .undo_label()
        .is_some_and(|l| !l.starts_with("Add ") && !l.contains("Joint"))
    {
        doc.undo();
    }
    assert_eq!(doc.recompute_count(), recomputes);
    assert_eq!(doc.assembly().occurrences[0].folder, None);
    assert!(!doc.assembly().occurrences[0].transparent);
}
