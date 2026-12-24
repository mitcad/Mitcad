// SPDX-License-Identifier: MIT
//! Geometry of another component taken into a sketch whose component only a
//! later joint places (mitcad#6140). While the sketch is edited the
//! components are shown where the joint has them (mitcad#6125); a linked
//! projection would have the geometry where it is before the joint, off the
//! shown edge. What the sketch tools snap to is where the body is shown; a
//! linked projection is refused in words, or made there without its link
//! when the command says so, and stays there once the sketch is finished.
//!
//! Axle:1 is a grounded 10 x 10 x 5 block at the origin; Pully:1 a block of
//! the same size with a 2D and a 3D sketch after it, without a place of its
//! own: the rigid joint at the end of the timeline puts its origin on
//! Axle's point (60, 10, 5). The mock kernel knows one edge of Axle, from
//! (0, 0, 5) to (10, 0, 5): in Pully's sketch it is shown from (-60, -10)
//! to (-50, -10); before the joint it is from (0, 0) to (10, 0).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::{allow_attachments, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

/// The marker just after the 2D sketch and just after the 3D sketch.
const AFTER_SKETCH: usize = 5;
const AFTER_SKETCH3D: usize = 6;
/// Axle's edge in Pully's sketch where the joint has it, and without it.
const SHOWN: [[f64; 2]; 2] = [[-60.0, -10.0], [-50.0, -10.0]];
const UNJOINED: [[f64; 2]; 2] = [[0.0, 0.0], [10.0, 0.0]];

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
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
    axle: BodyUid,
    edge: String,
    sketch: String,
    sketch3d: String,
}

/// Axle and Pully without the joint.
fn unjoined() -> Design {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("Axle"), Transform::IDENTITY, true)
        .unwrap();
    let axle = block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("Pully"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut doc);
    allow_attachments(&mut doc);
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid.to_string();
    let (a, b) = doc.body_shape(axle).expect("Axle's block").edges[0].clone();
    let edge = EdgeName::new(a, b).to_string();
    doc.kernel().named_curves.borrow_mut().insert(
        edge.clone(),
        Curve3::Line {
            start: [0.0, 0.0, 5.0],
            end: [10.0, 0.0, 5.0],
        },
    );
    let mut design = Design {
        doc,
        axle,
        edge,
        sketch,
        sketch3d: String::new(),
    };
    design.run(json!({"cmd": "ground_occurrence", "occurrence": "Axle:1"}));
    let made = design.run(json!({"cmd": "sketch3d.create"}));
    design.sketch3d = made["uid"].as_str().unwrap().to_owned();
    assert_eq!(design.doc.marker(), AFTER_SKETCH3D);
    design
}

fn joined() -> Design {
    let mut design = unjoined();
    design.join();
    design
}

impl Design {
    fn run(&mut self, command: Value) -> Value {
        let text = command.to_string();
        match self.doc.command(&text) {
            Ok(result) => serde_json::from_str(&result).unwrap(),
            Err(e) => panic!("{text}: {e}"),
        }
    }

    fn refused(&mut self, command: Value) -> String {
        self.doc
            .command(&command.to_string())
            .expect_err("refused")
            .to_string()
    }

    fn join(&mut self) {
        self.doc.activate_component(ComponentUid::ROOT).unwrap();
        self.run(json!({"cmd": "add_joint", "kind": "rigid",
            "a": {"occurrence": "Pully:1", "geometry": {"point": [0, 0, 0]}},
            "b": {"occurrence": "Axle:1", "geometry": {"point": [60, 10, 5]}}}));
    }

    /// Edit Sketch as the application sends it.
    fn edit(&mut self, position: usize) {
        self.run(
            json!({"cmd": "set_marker", "position": position, "hold_results": true,
                   "hold_placements": true}),
        );
        assert!(self.doc.holds_placements());
    }

    fn finish(&mut self) {
        let end = self.doc.features().count();
        self.doc.set_marker(end).unwrap();
        assert!(!self.doc.holds_placements());
    }

    /// Project of Axle's edge into the 2D sketch, with `more` fields.
    fn project(&self, more: Value) -> Value {
        let mut command = json!({"cmd": "sketch.project", "sketch": self.sketch,
            "source": self.edge, "body": self.axle, "occurrence": "O1"});
        for (key, value) in more.as_object().unwrap() {
            command[key] = value.clone();
        }
        command
    }

    fn sketch(&self) -> Value {
        query(&self.doc, json!({"query": "sketch", "uid": self.sketch}))
    }

    /// The sketch's points are the two ends `wanted`, or none.
    fn ends(&self, wanted: &[[f64; 2]], what: &str) {
        let sketch = self.sketch();
        let mut found: Vec<[f64; 2]> = sketch["entities"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["type"] == "point")
            .map(|e| [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()])
            .collect();
        found.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!(
            found.len() == wanted.len()
                && found
                    .iter()
                    .zip(wanted)
                    .all(|(f, w)| (0..2).all(|i| (f[i] - w[i]).abs() < 1e-6)),
            "{what}: {found:?}, not {wanted:?}"
        );
    }

    /// The edge of Axle as the sketch tools get it, with the items out of
    /// the plane.
    fn snap(&self) -> Value {
        let items = query(
            &self.doc,
            json!({"query": "plane_geometry", "sketch": self.sketch, "out_of_plane": true}),
        );
        let items: Vec<Value> = items
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["source"] == self.edge.as_str())
            .cloned()
            .collect();
        assert_eq!(items.len(), 1, "{items:?}");
        assert_eq!(items[0]["occurrence"], "O1");
        items[0].clone()
    }

    fn snap_key(&self) -> Value {
        query(
            &self.doc,
            json!({"query": "plane_geometry_key", "sketch": self.sketch}),
        )["key"]
            .clone()
    }
}

fn near(point: &Value, wanted: [f64; 2]) -> bool {
    (0..2).all(|i| (point[i].as_f64().unwrap() - wanted[i]).abs() < 1e-6)
}

#[test]
fn the_snaps_are_where_the_body_is_shown() {
    let mut d = joined();
    // The marker moved by hand: the bodies are drawn before the joint, and
    // the snaps are there with them.
    d.doc.set_marker(AFTER_SKETCH).unwrap();
    let by_hand = d.snap();
    assert!(
        near(&by_hand["geometry"]["start"], UNJOINED[0]),
        "{by_hand}"
    );
    let key = d.snap_key();
    d.finish();
    d.edit(AFTER_SKETCH);
    let shown = d.snap();
    assert!(near(&shown["geometry"]["start"], SHOWN[0]), "{shown}");
    assert!(near(&shown["geometry"]["end"], SHOWN[1]), "{shown}");
    // At the joint's height the edge lies in the sketch's plane.
    assert!(shown.get("in_plane").is_none(), "{shown}");
    assert_ne!(d.snap_key(), key, "another place, another key");
}

#[test]
fn a_linked_projection_is_refused_in_words() {
    let mut d = joined();
    d.edit(AFTER_SKETCH);
    let project = d.project(json!({"linked": true}));
    let error = d.refused(project);
    assert!(
        error.starts_with("a later feature, such as a joint, moves the picked geometry"),
        "{error}"
    );
    assert!(
        error.contains("project it without Projection Link"),
        "{error}"
    );
    // Words only: no name, id or place.
    assert!(!error.contains("E{") && !error.contains("O1"), "{error}");
    d.ends(&[], "nothing added");
}

#[test]
fn unlinked_it_is_on_the_shown_edge_during_the_edit_and_after() {
    let mut d = joined();
    d.edit(AFTER_SKETCH);
    let project = d.project(json!({"linked": true, "unlink_if_moved": true}));
    let made = d.run(project.clone());
    let note = made["note_messages"][0].as_str().unwrap_or_default();
    assert!(
        note.starts_with("projected where it is shown, without Projection Link"),
        "{made}"
    );
    d.ends(&SHOWN, "during the edit");
    let sketch = d.sketch();
    assert_eq!(sketch["projections"], json!([]), "{sketch}");
    // The same edge again (a second snap to it): the curve that is there.
    let again = d.run(project);
    assert_eq!(again["entities"], json!([]), "{again}");
    assert!(again.get("notes").is_none(), "{again}");
    let line = made["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e.as_str().unwrap().starts_with('c'))
        .unwrap();
    assert!(
        again["reused"].as_array().unwrap().contains(line),
        "{again}"
    );
    d.ends(&SHOWN, "projected again");
    d.finish();
    d.ends(&SHOWN, "after Finish Sketch");
    d.doc.try_recompute_all().unwrap();
    d.ends(&SHOWN, "recomputed");
}

#[test]
fn asked_without_a_link_it_is_there_too_and_remembers_no_source() {
    let mut d = joined();
    d.edit(AFTER_SKETCH);
    let project = d.project(json!({"keep_source": true}));
    let made = d.run(project);
    assert!(made.get("notes").is_none(), "asked for: {made}");
    d.ends(&SHOWN, "unlinked");
    // Linked later it would leave the edge: there is nothing to link.
    let sketch = d.sketch();
    assert!(sketch.get("unlinked_projections").is_none(), "{sketch}");
}

#[test]
fn a_projection_that_no_later_feature_moves_stays_linked() {
    let mut d = unjoined();
    d.edit(AFTER_SKETCH);
    let project = d.project(json!({"linked": true, "unlink_if_moved": true}));
    let made = d.run(project);
    assert!(made.get("notes").is_none(), "{made}");
    d.ends(&UNJOINED, "during the edit");
    d.finish();
    let link = json!({"source": "O1", "target": "O2"});
    assert_eq!(d.sketch()["projections"][0]["link"], link);

    // A joint made later: the projection the design has keeps its place, as
    // before, also while the sketch is edited.
    d.join();
    d.ends(&UNJOINED, "joined");
    d.edit(AFTER_SKETCH);
    d.ends(&UNJOINED, "edited again");
    assert_eq!(d.sketch()["projections"][0]["link"], link);
    d.finish();
    d.ends(&UNJOINED, "finished again");
}

#[test]
fn a_3d_sketchs_point_is_not_attached_to_it() {
    let mut d = joined();
    d.edit(AFTER_SKETCH3D);
    let sketch = d.sketch3d.clone();
    let source = json!({"body": d.axle, "edge": d.edge, "occurrence": "O1"});
    let point = json!({"cmd": "sketch3d.add_point", "sketch": sketch, "at": [-60, -10, 0],
                       "source": source});
    let error = d.refused(point.clone());
    assert!(
        error.starts_with("a later feature, such as a joint, moves the picked geometry"),
        "{error}"
    );
    let include = json!({"cmd": "sketch3d.include", "sketch": sketch, "source": source});
    assert_eq!(d.refused(include), error);

    // As the application's drawing tools ask: placed there, not attached.
    let mut drawn = point;
    drawn["unlink_if_moved"] = json!(true);
    let made = d.run(drawn);
    let not_attached = |answer: &Value| {
        answer["note_messages"][0]
            .as_str()
            .is_some_and(|n| n.starts_with("the point is where it was placed, not attached"))
    };
    assert!(not_attached(&made), "{made}");
    assert_eq!(made["constraints"], json!([]), "{made}");
    let line = d.run(
        json!({"cmd": "sketch3d.add_line", "sketch": sketch, "start": [-60, -10, 0],
               "end": [-50, -10, 0], "start_source": source, "end_source": source,
               "unlink_if_moved": true}),
    );
    assert!(not_attached(&line), "{line}");
    assert_eq!(
        line["notes"].as_array().unwrap().len(),
        1,
        "said once: {line}"
    );
    let depth = d.doc.undo_depth();
    let attached = d.run(
        json!({"cmd": "sketch3d.attach", "sketch": sketch, "point": made["made"][0],
               "source": source, "unlink_if_moved": true}),
    );
    assert!(not_attached(&attached), "{attached}");
    assert_eq!(d.doc.undo_depth(), depth, "nothing changed");
    d.finish();
}
