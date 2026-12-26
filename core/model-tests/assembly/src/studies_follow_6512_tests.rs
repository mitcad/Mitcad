// SPDX-License-Identifier: MIT
//! Simulation studies follow Make Unique, Reparent Occurrence, Move
//! Features into a Component, Save Component as Design with Replace and
//! Discard History (mitcad#6512), with the mock kernel. A sub-assembly of a
//! post and a rail is placed twice, the second time turned a quarter; a
//! study of the second placement names its bodies, faces, contact, local
//! mesh size, material and coordinate system, and afterwards the same ones
//! where they went, its forces as they were in the design.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::simulation::LoadSpec;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model::{ComponentCopy, Document};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn body(feature: FeatureUid) -> BodyUid {
    BodyUid::new(feature, 0)
}

fn face(of: FeatureUid, role: &str) -> String {
    format!("{of}:{role}")
}

/// `value` with every feature and occurrence the copy has renamed to its
/// copy.
fn renamed(value: &Value, copy: &ComponentCopy) -> Value {
    let features = copy.features.iter();
    let names: BTreeMap<String, String> = features
        .map(|(of, to)| (of.to_string(), to.to_string()))
        .chain(
            copy.occurrences
                .iter()
                .map(|(of, to)| (of.to_string(), to.to_string())),
        )
        .collect();
    let mut out = String::new();
    let mut word = String::new();
    for c in value.to_string().chars().chain([' ']) {
        if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
            continue;
        }
        out.push_str(names.get(&word).unwrap_or(&word));
        word.clear();
        out.push(c);
    }
    serde_json::from_str(&out).unwrap()
}

struct Rig {
    doc: Doc,
    places: [OccurrenceUid; 2],
    post: (OccurrenceUid, FeatureUid),
    rail: (OccurrenceUid, FeatureUid),
}

impl Rig {
    fn new() -> Self {
        let mut doc = Document::new(MockKernel::default());
        let kernel = doc.kernel();
        kernel.box_faces.set(true);
        kernel.box_edges.set(true);
        kernel.box_face_outlines.set(true);
        let (sub, first) = doc
            .create_component(Some("Sub"), Transform::IDENTITY, true)
            .unwrap();
        let mut part = |name: &str, x: f64, size: [f64; 3]| {
            doc.activate_component(sub).unwrap();
            let placed = Transform::translation([x, 0.0, 0.0]);
            let (_, occurrence) = doc.create_component(Some(name), placed, true).unwrap();
            let made = run(
                &mut doc,
                json!({"cmd": "add_feature", "def": {
                    "type": "box", "plane": "xy", "corner": [0, 0], "length": size[0],
                    "width": size[1], "height": size[2], "operation": "new_body"}}),
            );
            (occurrence, made["uid"].as_str().unwrap().parse().unwrap())
        };
        let post = part("Post", 100.0, [40.0, 40.0, 500.0]);
        let rail = part("Rail", 140.0, [420.0, 30.0, 30.0]);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let turned = Transform {
            linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [0.0, 1000.0, 0.0],
        };
        let second = doc.copy_occurrence(first, Some(turned)).unwrap();
        Self {
            doc,
            places: [first, second],
            post,
            rail,
        }
    }

    /// Where the post and the rail are seen through a placement.
    fn seen(&self, placement: usize) -> [String; 2] {
        let sub = self.places[placement];
        [self.post.0, self.rail.0].map(|part| format!("{sub}/{part}"))
    }

    /// The rig with the study `Frame` of the post and the rail at the
    /// second placement: a force along the rail's own x in the rail's
    /// coordinates, one along the rail's origin axis, and a rotation about
    /// that axis.
    fn studied() -> Self {
        let mut rig = Self::new();
        let (post, rail) = (rig.post.1, rig.rail.1);
        let [on_post, on_rail] = rig.seen(1);
        run(
            &mut rig.doc,
            json!({"cmd": "add_simulation_study", "name": "Frame", "auto_contacts": false,
                   "bodies": [{"body": body(post), "occurrence": on_post},
                              {"body": body(rail), "occurrence": on_rail}],
                   "materials": [{"body": body(rail), "material": "aluminum"}],
                   "supports": [{"name": "Floor", "faces": [face(post, "bottom")],
                                 "type": "fixed"}],
                   "loads": [
                       {"name": "Tip", "faces": [face(rail, "side1")], "type": "force",
                        "force": [100, 0, 0], "frame": {"occurrence": on_rail}},
                       {"name": "Pull", "faces": [face(rail, "top")], "type": "force",
                        "force": [0, 0, 50],
                        "direction": {"type": "along", "reference": "x", "occurrence": on_rail}},
                       {"name": "Spin", "type": "rotation", "speed": 100,
                        "axis": {"origin": [0, 0, 0], "direction": [0, 0, 1]},
                        "axis_reference": {"reference": "x", "occurrence": on_rail}}],
                   "contacts": [{"name": "Joint", "type": "bonded",
                                 "sides": [[face(post, "side1")], [face(rail, "side3")]]}],
                   "mesh": {"max_size": 20,
                            "local": [{"size": 5, "bodies": [body(rail)]}]}}),
        );
        rig
    }

    /// The study as the design keeps it.
    fn study(&self) -> Value {
        json!(self.doc.simulation_studies()[0])
    }

    /// Asserts that the forces and the axis are where they were in the
    /// design: the rail's x at the second placement is the design's y, and
    /// its origin, 140 along the sub-assembly's x, is 1140 along y.
    #[track_caller]
    fn assert_forces(&self) {
        let study = self.doc.simulation_study("Frame").unwrap();
        let placed = self.doc.simulation_study_in_design(study);
        let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6);
        for (load, wanted) in placed.loads.iter().zip([100.0, 50.0]) {
            let LoadSpec::Force { force } = load.kind else {
                panic!("{load:?}");
            };
            assert!(load.frame.is_none() && load.direction.is_none(), "{load:?}");
            assert!(near(force, [0.0, wanted, 0.0]), "{load:?}");
        }
        let spin = &placed.loads[2];
        let LoadSpec::Rotation { axis, .. } = &spin.kind else {
            panic!("{spin:?}");
        };
        assert!(spin.axis_reference.is_none(), "{spin:?}");
        assert!(near(axis.origin, [0.0, 1140.0, 0.0]), "{spin:?}");
        assert!(near(axis.direction, [0.0, 1.0, 0.0]), "{spin:?}");
    }

    /// Asserts that the study names, at the occurrence `at`, the bodies
    /// `post` and `rail` that the base feature `base` holds, and only faces
    /// of those.
    #[track_caller]
    fn assert_stored(&self, base: FeatureUid, at: OccurrenceUid, [post, rail]: [&Value; 2]) {
        let study = self.study();
        assert_eq!(
            study["bodies"],
            json!([{"body": post, "occurrence": at}, {"body": rail, "occurrence": at}])
        );
        assert_ne!(post, rail);
        assert_eq!(study["materials"][0]["body"], *rail);
        assert_eq!(study["mesh"]["local"][0]["bodies"], json!([rail]));
        for faces in [
            &study["supports"][0]["faces"],
            &study["loads"][0]["faces"],
            &study["loads"][1]["faces"],
            &study["contacts"][0]["sides"][0],
            &study["contacts"][0]["sides"][1],
        ] {
            assert_eq!(list(faces).len(), 1, "{study}");
            let name = faces[0].as_str().unwrap();
            assert!(name.starts_with(&format!("{base}:import(")), "{study}");
        }
        self.assert_forces();
    }
}

#[test]
fn a_study_follows_a_placement_made_unique() {
    let mut rig = Rig::studied();
    rig.assert_forces();
    let was = rig.study();
    // The other placement made unique is not the study's.
    rig.doc.make_unique(rig.places[0]).unwrap();
    assert_eq!(rig.study(), was);
    rig.doc.undo().unwrap();

    let (_, copy) = rig.doc.make_unique(rig.places[1]).unwrap();
    let followed = renamed(&was, &copy);
    assert_ne!(followed, was);
    assert_eq!(rig.study(), followed);
    rig.assert_forces();
    rig.doc.undo().unwrap();
    assert_eq!(rig.study(), was);
}

/// A study of the post at both placements: its names without a placement
/// stand for both, so they are kept beside the copy's.
#[test]
fn a_study_of_both_placements_names_the_copy_beside_the_original() {
    let mut rig = Rig::new();
    let post = rig.post.1;
    let [on_first, on_second] = [0, 1].map(|placement| rig.seen(placement)[0].clone());
    run(
        &mut rig.doc,
        json!({"cmd": "add_simulation_study", "name": "Both", "auto_contacts": false,
               "bodies": [{"body": body(post), "occurrence": on_first},
                          {"body": body(post), "occurrence": on_second}],
               "materials": [{"body": body(post), "material": "aluminum"}],
               "supports": [{"name": "Floor", "faces": [face(post, "bottom")],
                             "type": "fixed"}]}),
    );
    let (_, copy) = rig.doc.make_unique(rig.places[1]).unwrap();
    let new = copy.features[&post];
    let study = rig.study();
    assert_eq!(study["bodies"][0]["body"], json!(body(post)), "{study}");
    assert_eq!(study["bodies"][1]["body"], json!(body(new)), "{study}");
    let faces = json!([face(post, "bottom"), face(new, "bottom")]);
    assert_eq!(study["supports"][0]["faces"], faces, "{study}");
    assert_eq!(
        study["materials"],
        json!([{"body": body(post), "material": "aluminum"},
               {"body": body(new), "material": "aluminum"}])
    );
}

#[test]
fn a_study_follows_an_occurrence_to_another_parent() {
    let mut rig = Rig::studied();
    let above = Transform::translation([0.0, 0.0, 50.0]);
    let (_, cell) = rig
        .doc
        .create_component(Some("Cell"), above, false)
        .unwrap();
    let was = rig.study();
    let sub = rig.places[1];
    let result = run(
        &mut rig.doc,
        json!({"cmd": "reparent_occurrence", "occurrence": sub.to_string(),
               "parent": cell.to_string()}),
    );
    assert!(
        list(&result["updated"]).contains(&json!("Frame")),
        "{result}"
    );
    let (old, new) = (format!("\"{sub}/"), format!("\"{cell}/{sub}/"));
    let wanted: Value = serde_json::from_str(&was.to_string().replace(&old, &new)).unwrap();
    assert_ne!(wanted, was);
    assert_eq!(rig.study(), wanted);
    rig.assert_forces();
    rig.doc.undo().unwrap();
    assert_eq!(rig.study(), was);
}

/// The post's features go into a new component placed in the post: its
/// body is studied there, the rail as before.
#[test]
fn a_study_follows_features_into_a_new_component() {
    let mut rig = Rig::studied();
    let was = rig.study();
    let post = rig.post.0;
    let component = rig.doc.assembly().occurrence(post).unwrap().component;
    run(
        &mut rig.doc,
        json!({"cmd": "move_to_component", "component": component}),
    );
    let placed = &rig.doc.assembly().occurrences;
    let new = placed.iter().find(|o| o.parent == component).unwrap().uid;
    let (old, through) = (format!("/{post}\""), format!("/{post}/{new}\""));
    let wanted: Value = serde_json::from_str(&was.to_string().replace(&old, &through)).unwrap();
    assert_ne!(wanted, was);
    assert_eq!(rig.study(), wanted);
    rig.assert_forces();
}

#[test]
fn a_study_follows_a_component_into_its_own_design() {
    let dir = unique_temp_dir("6512-study");
    let mut rig = Rig::studied();
    let was = rig.study();
    run(
        &mut rig.doc,
        json!({"cmd": "save_component_as_design", "component": "Sub",
               "path": dir.join("Sub.mitcad"), "base": dir, "replace": true}),
    );
    let sub = rig.doc.assembly().occurrence(rig.places[1]).unwrap();
    let sub = rig.doc.assembly().component(sub.component).unwrap();
    let base = sub.link.as_ref().unwrap().feature;
    let study = rig.study();
    let [post, rail] = [0, 1].map(|i| &study["bodies"][i]["body"]);
    rig.assert_stored(base, rig.places[1], [post, rail]);
    // The rail's coordinates went with it: the force is given in the
    // component's, which lie the same way.
    assert_eq!(
        study["loads"][0]["frame"],
        json!({"occurrence": rig.places[1]})
    );

    rig.doc.undo().unwrap();
    assert_eq!(rig.study(), was);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_study_follows_the_bodies_a_component_without_history_has() {
    let mut rig = Rig::studied();
    let was = rig.study();
    run(
        &mut rig.doc,
        json!({"cmd": "discard_history", "component": "Sub", "flatten": true}),
    );
    let study = rig.study();
    let [post, rail] = [0, 1].map(|i| &study["bodies"][i]["body"]);
    let base: BodyUid = serde_json::from_value(post.clone()).unwrap();
    rig.assert_stored(base.feature, rig.places[1], [post, rail]);
    rig.doc.undo().unwrap();
    assert_eq!(rig.study(), was);

    // The post alone, which stays where it is placed.
    run(
        &mut rig.doc,
        json!({"cmd": "discard_history", "component": "Post"}),
    );
    let [on_post, _] = rig.seen(1);
    let study = rig.study();
    let of = rig.doc.assembly().occurrence(rig.post.0).unwrap().component;
    let new = rig.doc.component_bodies(of)[0];
    assert_ne!(new, body(rig.post.1));
    assert_eq!(
        study["bodies"][0],
        json!({"body": new, "occurrence": on_post})
    );
    assert_eq!(study["bodies"][1], was["bodies"][1]);
    let floor = study["supports"][0]["faces"][0].as_str().unwrap();
    assert!(
        floor.starts_with(&format!("{}:import(", new.feature)),
        "{study}"
    );
    assert_eq!(study["loads"], was["loads"]);
    rig.assert_forces();
}
