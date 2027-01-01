// SPDX-License-Identifier: MIT

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::simulation::LoadSpec;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::transform::Transform;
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
    /// that axis. A cooling study heats the rail and has a fan on it, a vent
    /// on the post and the post's emissivity; a drop study lands on the post
    /// and is struck on the rail.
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
        let bodies = json!([{"body": body(post), "occurrence": on_post},
                            {"body": body(rail), "occurrence": on_rail}]);
        run(
            &mut rig.doc,
            json!({"cmd": "add_simulation_study", "name": "Cooled", "kind": "cooling",
                   "auto_contacts": false, "bodies": bodies,
                   "cooling": {
                       "heat": [{"body": body(rail), "occurrence": on_rail, "power": 12}],
                       "emissivities": [{"body": body(post), "emissivity": 0.5}],
                       "fans": [{"name": "Fan", "face": face(rail, "side1"),
                                 "occurrence": on_rail, "curve": [[0, 25], [36, 0]]}],
                       "vents": [{"name": "Grille", "face": face(post, "bottom"),
                                  "occurrence": on_post, "open": 0.6}]}}),
        );
        run(
            &mut rig.doc,
            json!({"cmd": "add_simulation_study", "name": "Dropped", "kind": "drop",
                   "auto_contacts": false, "bodies": bodies,
                   "drop": {"height": 1000, "first": {"faces": [face(post, "bottom")]},
                            "ball": {"mass": 1, "at": {"faces": [face(rail, "top")]}},
                            "bodies": [{"body": body(rail), "elastic": true}]}}),
        );
        rig
    }

    /// Every study as the design keeps it.
    fn studies(&self) -> Value {
        json!(self.doc.simulation_studies())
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
        // The other studies are on the same bodies and faces.
        let floor = &study["supports"][0]["faces"];
        let [tip, pull] = [0, 1].map(|i| &study["loads"][i]["faces"]);
        let studies = self.studies();
        let (cooled, dropped) = (&studies[1], &studies[2]);
        assert_eq!(cooled["bodies"], study["bodies"]);
        let cooling = &cooled["cooling"];
        assert_eq!(
            cooling["heat"],
            json!([{"body": rail, "occurrence": at, "power": 12.0}])
        );
        assert_eq!(
            cooling["emissivities"],
            json!([{"body": post, "emissivity": 0.5}])
        );
        for (opening, face) in [(&cooling["fans"], tip), (&cooling["vents"], floor)] {
            assert_eq!(opening[0]["face"], face[0], "{cooling}");
            assert_eq!(opening[0]["occurrence"], json!(at), "{cooling}");
        }
        assert_eq!(dropped["bodies"], study["bodies"]);
        let drop = &dropped["drop"];
        assert_eq!(drop["first"]["faces"], *floor, "{drop}");
        assert_eq!(drop["ball"]["at"]["faces"], *pull, "{drop}");
        assert_eq!(drop["bodies"][0]["body"], *rail, "{drop}");
        self.assert_forces();
    }
}

/// A study of the post at both placements: its names without a placement
/// stand for both, so they are kept beside the copy's. A fan without one is
/// on the first, and so is the one face that hits the floor first.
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
               "contacts": [{"name": "Contact1", "type": "frictionless", "itself": body(post)}],
               "supports": [{"name": "Floor", "faces": [face(post, "bottom")],
                             "type": "fixed"}]}),
    );
    let bodies = json!([{"body": body(post), "occurrence": on_first},
                        {"body": body(post), "occurrence": on_second}]);
    run(
        &mut rig.doc,
        json!({"cmd": "add_simulation_study", "name": "Cooled", "kind": "cooling",
               "auto_contacts": false, "bodies": bodies,
               "cooling": {
                   "heat": [{"body": body(post), "power": 12},
                            {"body": body(post), "occurrence": on_second, "temperature": 70}],
                   "emissivities": [{"body": body(post), "emissivity": 0.5}],
                   "fans": [{"name": "Fan", "face": face(post, "top"),
                             "curve": [[0, 25], [36, 0]]}],
                   "vents": [{"name": "Grille", "face": face(post, "top"),
                              "occurrence": on_second, "open": 0.6}]}}),
    );
    run(
        &mut rig.doc,
        json!({"cmd": "add_simulation_study", "name": "Dropped", "kind": "drop",
               "auto_contacts": false, "bodies": bodies,
               "drop": {"height": 1000, "first": {"faces": [face(post, "bottom")]}}}),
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
    // Each body touches itself in a contact of its own (mitcad#8099).
    let contacts = list(&study["contacts"]);
    let itself: Vec<[&Value; 2]> = contacts
        .iter()
        .map(|c| [&c["name"], &c["itself"]])
        .collect();
    assert_eq!(
        json!(itself),
        json!([["Contact1", body(post)], ["Contact2", body(new)]])
    );
    let studies = rig.studies();
    let on_copy = &study["bodies"][1]["occurrence"];
    assert_ne!(*on_copy, json!(on_second));
    let cooling = &studies[1]["cooling"];
    assert_eq!(
        cooling["heat"],
        json!([{"body": body(post), "power": 12.0},
               {"body": body(new), "power": 12.0},
               {"body": body(new), "occurrence": on_copy, "temperature": 70.0}])
    );
    assert_eq!(
        cooling["emissivities"],
        json!([{"body": body(post), "emissivity": 0.5},
               {"body": body(new), "emissivity": 0.5}])
    );
    let (fan, vent) = (&cooling["fans"][0], &cooling["vents"][0]);
    assert_eq!(fan["face"], json!(face(post, "top")), "{cooling}");
    assert!(fan.get("occurrence").is_none(), "{cooling}");
    assert_eq!(vent["face"], json!(face(new, "top")), "{cooling}");
    assert_eq!(vent["occurrence"], *on_copy, "{cooling}");
    let dropped = &studies[2];
    assert_eq!(dropped["bodies"], study["bodies"]);
    let first = json!([face(post, "bottom")]);
    assert_eq!(dropped["drop"]["first"]["faces"], first, "{dropped}");
}

#[test]
fn a_study_follows_an_occurrence_to_another_parent() {
    let mut rig = Rig::studied();
    let above = Transform::translation([0.0, 0.0, 50.0]);
    let (_, cell) = rig
        .doc
        .create_component(Some("Cell"), above, false)
        .unwrap();
    let was = rig.studies();
    let sub = rig.places[1];
    let result = run(
        &mut rig.doc,
        json!({"cmd": "reparent_occurrence", "occurrence": sub.to_string(),
               "parent": cell.to_string()}),
    );
    for name in ["Frame", "Cooled", "Dropped"] {
        let updated = list(&result["updated"]);
        assert!(updated.contains(&json!(name)), "{name}: {result}");
    }
    let (old, new) = (format!("\"{sub}/"), format!("\"{cell}/{sub}/"));
    let wanted: Value = serde_json::from_str(&was.to_string().replace(&old, &new)).unwrap();
    assert_ne!(wanted, was);
    assert_eq!(rig.studies(), wanted);
    rig.assert_forces();
    rig.doc.undo().unwrap();
    assert_eq!(rig.studies(), was);
}

/// Two bodies of one part, of which one goes into a component of its own: the
/// fan on it goes along, the vent on the other stays.
#[test]
fn a_fan_goes_with_the_body_its_face_is_on() {
    let mut rig = Rig::new();
    let post = rig.post.1;
    let part = rig.doc.assembly().occurrence(rig.post.0).unwrap().component;
    rig.doc.activate_component(part).unwrap();
    let made = run(
        &mut rig.doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": "xy", "corner": [0, 100], "length": 40,
            "width": 40, "height": 40, "operation": "new_body"}}),
    );
    let cap: FeatureUid = made["uid"].as_str().unwrap().parse().unwrap();
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    let [at, _] = rig.seen(1);
    let opening = |name: &str, of: FeatureUid| json!({"name": name, "face": face(of, "top"), "occurrence": at});
    let (mut fan, mut vent) = (opening("Fan", cap), opening("Grille", post));
    fan["curve"] = json!([[0, 25], [36, 0]]);
    vent["open"] = json!(0.6);
    run(
        &mut rig.doc,
        json!({"cmd": "add_simulation_study", "name": "Cooled", "kind": "cooling",
               "auto_contacts": false,
               "bodies": [{"body": body(post), "occurrence": at},
                          {"body": body(cap), "occurrence": at}],
               "cooling": {"heat": [{"body": body(post), "occurrence": at, "power": 12}],
                           "fans": [fan], "vents": [vent]}}),
    );
    run(
        &mut rig.doc,
        json!({"cmd": "move_to_component", "component": part, "bodies": [body(cap)]}),
    );
    let study = rig.study();
    let went = &study["bodies"][1]["occurrence"];
    assert!(
        went.as_str().unwrap().starts_with(&format!("{at}/")),
        "{study}"
    );
    let cooling = &study["cooling"];
    assert_eq!(cooling["fans"][0]["occurrence"], *went, "{study}");
    assert_eq!(cooling["vents"][0]["occurrence"], json!(at), "{study}");
    assert_eq!(cooling["heat"][0]["occurrence"], json!(at), "{study}");
}

#[test]
fn a_study_follows_a_component_into_its_own_design() {
    let dir = unique_temp_dir("6512-study");
    let mut rig = Rig::studied();
    let was = rig.studies();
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
    assert_eq!(rig.studies(), was);
    let _ = std::fs::remove_dir_all(&dir);
}
