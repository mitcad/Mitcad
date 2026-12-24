// SPDX-License-Identifier: MIT
//! Editing a sketch of a component that only a later joint places
//! (mitcad#6125, Cloud #2345). Edit Sketch rolls the timeline back to just
//! after the sketch, before the joint; with `hold_placements` the
//! component stays shown where the joint has it for the whole edit, in
//! everything that places it (the instances, the occurrence tree, a path's
//! transform), and the hold ends when the timeline rolls forward again.
//!
//! Axle:1 is a grounded 10 x 10 x 5 block at the origin; Pully:1 a block of
//! the same size with a 2D and a 3D sketch after it, without a place of its
//! own: the rigid joint at the end of the timeline puts its origin on
//! Axle's point (60, 10, 5).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

/// Where the joint puts Pully's origin.
const JOINED: [f64; 3] = [60.0, 10.0, 5.0];
/// Where it is without the joint.
const UNJOINED: [f64; 3] = [0.0, 0.0, 0.0];
/// The marker at the timeline's end, just after the 2D sketch and just
/// after the 3D sketch.
const END: usize = 7;
const AFTER_SKETCH: usize = 5;
const AFTER_SKETCH3D: usize = 6;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// A 10 x 10 x 5 block of the active component.
fn block(doc: &mut Document<MockKernel>) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

struct Design {
    doc: Document<MockKernel>,
    pully: OccurrenceUid,
    body: BodyUid,
    sketch: FeatureUid,
}

fn design() -> Design {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("Axle"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    command(
        &mut doc,
        json!({"cmd": "ground_occurrence", "occurrence": "Axle:1"}),
    );
    let (_, pully) = doc
        .create_component(Some("Pully"), Transform::IDENTITY, true)
        .unwrap();
    let body = block(&mut doc);
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": "Pully:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Axle:1", "geometry": {"point": JOINED}}}),
    );
    assert_eq!(doc.marker(), END);
    let design = Design {
        doc,
        pully,
        body,
        sketch,
    };
    design.shown_at(JOINED, "joined");
    design
}

impl Design {
    /// Edit Sketch as the application sends it.
    fn edit(&mut self, position: usize) {
        command(
            &mut self.doc,
            json!({"cmd": "set_marker", "position": position, "hold_results": true,
                   "hold_placements": true}),
        );
        assert_eq!(self.doc.marker(), position);
        assert!(self.doc.holds_placements());
        assert!(self.doc.holds_results());
    }

    /// Pully:1's origin is at `wanted` wherever the design is shown from,
    /// and Axle:1 at the design's origin.
    fn shown_at(&self, wanted: [f64; 3], what: &str) {
        let check = |found: [f64; 3], wanted: [f64; 3], read: &str| {
            assert!(
                (0..3).all(|i| (found[i] - wanted[i]).abs() < 1e-6),
                "{what}, {read}: {found:?}, not {wanted:?}"
            );
        };
        check(
            self.doc.path_transform(&[self.pully]).apply_point([0.0; 3]),
            wanted,
            "path_transform",
        );
        let instances = self.doc.instances();
        assert_eq!(instances.len(), 2, "{what}");
        for instance in instances {
            let place = if instance.body == self.body {
                wanted
            } else {
                UNJOINED
            };
            check(instance.transform.apply_point([0.0; 3]), place, "instances");
        }
        let tree = query(&self.doc, json!({"query": "components"}));
        let pully = tree["occurrences"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["name"] == "Pully:1")
            .unwrap_or_else(|| panic!("no Pully:1 in {tree}"));
        for rows in ["world", "transform"] {
            let at = |row: usize| pully[rows][row][3].as_f64().unwrap();
            check([at(0), at(1), at(2)], wanted, rows);
        }
    }
}

#[test]
fn the_component_stays_at_its_joint_while_its_sketch_is_edited() {
    let mut d = design();
    d.edit(AFTER_SKETCH);
    d.shown_at(JOINED, "opened");
    // A change of the sketch, and its undo, evaluate it again: the place
    // stays.
    d.doc
        .add_rectangle(d.sketch, [20.0, 0.0], &num(4.0), &num(4.0))
        .unwrap();
    d.shown_at(JOINED, "changed");
    d.doc.undo();
    assert!(d.doc.holds_placements());
    d.shown_at(JOINED, "undone");
    d.doc.redo();
    d.shown_at(JOINED, "redone");
    // Recompute All drops the held results, not the place of the edit.
    d.doc.try_recompute_all().unwrap();
    d.shown_at(JOINED, "recomputed");
    // Finish Sketch.
    d.doc.set_marker(END).unwrap();
    assert!(!d.doc.holds_placements());
    d.shown_at(JOINED, "finished");
}

#[test]
fn a_3d_sketch_of_the_component_is_edited_there_too() {
    let mut d = design();
    d.edit(AFTER_SKETCH3D);
    d.shown_at(JOINED, "opened");
    d.doc.set_marker(END).unwrap();
    assert!(!d.doc.holds_placements());
    d.shown_at(JOINED, "finished");
}

#[test]
fn cancel_sketch_ends_the_hold() {
    let mut d = design();
    // Unchanged: the marker's move undone.
    let depth = d.doc.undo_depth();
    d.edit(AFTER_SKETCH);
    assert_eq!(d.doc.undo().as_deref(), Some("Move Timeline Marker"));
    assert!(!d.doc.holds_placements());
    d.shown_at(JOINED, "cancelled unchanged");
    // Changed: rolled forward, merged into one step and undone.
    d.edit(AFTER_SKETCH);
    d.doc
        .add_rectangle(d.sketch, [20.0, 0.0], &num(4.0), &num(4.0))
        .unwrap();
    d.doc.set_marker(END).unwrap();
    command(
        &mut d.doc,
        json!({"cmd": "merge_undo", "depth": depth, "label": "Edit Sketch", "sketch_steps": false}),
    );
    assert_eq!(d.doc.undo().as_deref(), Some("Edit Sketch"));
    assert_eq!((d.doc.marker(), d.doc.undo_depth()), (END, depth));
    assert!(!d.doc.holds_placements());
    d.shown_at(JOINED, "cancelled changed");
}

#[test]
fn a_marker_moved_without_the_hold_shows_the_place_at_the_marker() {
    let mut d = design();
    // By hand, and with the results alone held, as before.
    d.doc.set_marker(AFTER_SKETCH).unwrap();
    d.shown_at(UNJOINED, "by hand");
    // Edit Sketch forward from there holds nothing: the place is the one at
    // the new marker.
    command(
        &mut d.doc,
        json!({"cmd": "set_marker", "position": AFTER_SKETCH3D, "hold_results": true,
               "hold_placements": true}),
    );
    assert!(!d.doc.holds_placements());
    d.shown_at(UNJOINED, "forward");
    d.doc.set_marker(END).unwrap();
    d.shown_at(JOINED, "at the end");
    command(
        &mut d.doc,
        json!({"cmd": "set_marker", "position": AFTER_SKETCH, "hold_results": true}),
    );
    assert!(d.doc.holds_results());
    assert!(!d.doc.holds_placements());
    d.shown_at(UNJOINED, "results held");
}

#[test]
fn the_hold_ends_when_the_marker_leaves_the_sketch_or_the_sketch_goes() {
    let mut d = design();
    d.edit(AFTER_SKETCH);
    d.doc.set_marker(AFTER_SKETCH - 1).unwrap();
    assert!(!d.doc.holds_placements());
    d.shown_at(UNJOINED, "rolled back further");
    d.doc.set_marker(END).unwrap();
    d.edit(AFTER_SKETCH);
    let sketch = d.sketch;
    command(
        &mut d.doc,
        json!({"cmd": "delete_feature", "uid": sketch, "dependents": true}),
    );
    assert!(!d.doc.holds_placements());
    d.shown_at(UNJOINED, "sketch deleted");
}
