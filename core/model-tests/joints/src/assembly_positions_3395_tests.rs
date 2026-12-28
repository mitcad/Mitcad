// SPDX-License-Identifier: MIT
//! Positions of an assembly (mitcad#3395, a Discord report): features of a
//! chassis placed by a moving assembly at several saved Positions, from one
//! assembly definition.
//!
//! The mock's blocks are 10 x 10 x 5 at their component's origin (a width
//! may be a parameter); a block on a slider sits on the other's top with
//! its left side at the slide's value. A projection of a face gives the
//! mock's `curves` (a square in the source component's coordinates) moved
//! by the link, so the projected square's corners tell where the source
//! is seen. The reporter's case: a chassis (grounded) and a carriage on a
//! slider along x; the chassis's sketch projects the carriage's top face
//! as the design is now and in Positions. The five-axis case: a chain of
//! two slides, a parameter-driven slide, a turn and a turn geared to it.

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane, ValueInput};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::sketch::{EntityKind, Ref};
use mitcad_model::test_support::{allow_attachments, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

// A parameter that Positions set renamed (mitcad#6737).
mod rename_6737;
// What reads a sketch's links keeps the Position they name (mitcad#7094).
mod links_7094;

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string()).unwrap_err().to_string()
}

fn uid(answer: &Value) -> FeatureUid {
    answer["uid"].as_str().unwrap().parse().unwrap()
}

/// A block `width` wide (10 deep, 5 high) in the active component.
fn block_in(doc: &mut Document<MockKernel>, width: ValueInput) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &width, &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

fn face(doc: &Document<MockKernel>, body: BodyUid, role: &str) -> String {
    doc.body_shape(body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == role)
        .unwrap()
        .to_string()
}

/// The mock's projected face: a square `width` wide on the block's top, in
/// its component's coordinates.
fn square(width: f64) -> Vec<Curve3> {
    let corners = [[0.0, 0.0], [width, 0.0], [width, 10.0], [0.0, 10.0]];
    (0..4)
        .map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            Curve3::Line {
                start: [a[0], a[1], 5.0],
                end: [b[0], b[1], 5.0],
            }
        })
        .collect()
}

/// The corners of a sketch's projection (its lines' ends), rounded and
/// sorted.
fn projected(doc: &Document<MockKernel>, sketch: FeatureUid, index: usize) -> Vec<[f64; 2]> {
    let s = query(doc, json!({"query": "sketch", "uid": sketch.to_string()}));
    let ids: Vec<String> = s["projections"][index]["entities"]
        .as_array()
        .unwrap_or_else(|| panic!("no projection {index}: {s}"))
        .iter()
        .filter_map(|e| e.as_str().map(str::to_owned))
        .collect();
    let round = |v: &Value| (v.as_f64().unwrap() * 1e6).round() / 1e6;
    let mut at: Vec<[f64; 2]> = Vec::new();
    for e in s["entities"].as_array().unwrap() {
        if e["type"] != "line" || !ids.iter().any(|id| e["id"] == id.as_str()) {
            continue;
        }
        for end in ["start", "end"] {
            let p = &e["geometry"][end];
            at.push([round(&p[0]), round(&p[1])]);
        }
    }
    at.sort_by(|a, b| a.partial_cmp(b).unwrap());
    at.dedup();
    assert!(!at.is_empty(), "projection {index} has no lines: {s}");
    at
}

/// `points` moved by `dx` along x.
fn shifted(points: &[[f64; 2]], dx: f64) -> Vec<[f64; 2]> {
    points.iter().map(|p| [p[0] + dx, p[1]]).collect()
}

fn assert_near(found: &[[f64; 2]], wanted: &[[f64; 2]], what: &str) {
    let close = found.len() == wanted.len()
        && found
            .iter()
            .zip(wanted)
            .all(|(a, b)| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6);
    assert!(close, "{what}: {found:?}, not {wanted:?}");
}

/// The sketch's warnings, as the agents read them, in one text.
fn warnings(doc: &Document<MockKernel>, sketch: FeatureUid) -> String {
    let s = query(doc, json!({"query": "sketch", "uid": sketch.to_string()}));
    s["warnings"]
        .as_array()
        .map(|w| {
            w.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

struct Carriage {
    doc: Document<MockKernel>,
    chassis_component: ComponentUid,
    carriage: OccurrenceUid,
    carriage_body: BodyUid,
    slide: FeatureUid,
    /// The chassis's sketch.
    sketch: FeatureUid,
}

impl Carriage {
    fn run(&mut self, cmd: Value) -> Value {
        command(&mut self.doc, cmd)
    }

    fn carriage_x(&self) -> f64 {
        self.doc.placement(self.carriage).unwrap().translation[0]
    }

    fn drive(&mut self, tx: f64) {
        let slide = self.slide.to_string();
        self.run(json!({"cmd": "drive_joint", "joint": slide, "values": {"tx": tx}}));
        assert!((self.carriage_x() - tx).abs() < 1e-9, "driven to {tx}");
    }

    /// Projects the carriage's top face into the chassis's sketch, in a
    /// Position or as the design is now.
    fn project(&mut self, position: Option<&str>) {
        self.doc.activate_component(self.chassis_component).unwrap();
        let top = face(&self.doc, self.carriage_body, "end");
        let mut cmd = json!({"cmd": "sketch.project", "sketch": self.sketch.to_string(),
                             "source": top, "body": self.carriage_body,
                             "linked": true, "occurrence": self.carriage.to_string()});
        if let Some(position) = position {
            cmd["position"] = json!(position);
        }
        self.run(cmd);
        self.doc.activate_component(ComponentUid::ROOT).unwrap();
    }

    fn points(&self, index: usize) -> Vec<[f64; 2]> {
        projected(&self.doc, self.sketch, index)
    }
}

/// The reporter's design: a grounded chassis and a carriage on a slider
/// along x (its width the user parameter `carriage_width`), the chassis's
/// sketch after the joint.
fn carriage() -> Carriage {
    let rig = carriage_at(&[], &json!(0));
    assert!(rig.carriage_x().abs() < 1e-9, "the carriage at 0");
    rig
}

/// [`carriage`] in a design that `setup`'s commands begin, the slide's
/// position `tx`.
fn carriage_at(setup: &[Value], tx: &Value) -> Carriage {
    let mut doc = Document::new(MockKernel::default());
    for cmd in setup {
        command(&mut doc, cmd.clone());
    }
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "carriage_width", "expression": "10 mm"}),
    );
    let (chassis_component, chassis) = doc
        .create_component(Some("Chassis"), Transform::IDENTITY, true)
        .unwrap();
    let chassis_body = block_in(&mut doc, num(10.0));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, carriage) = doc
        .create_component(
            Some("Carriage"),
            Transform::translation([100.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
    let carriage_body = block_in(&mut doc, ValueInput::Name("carriage_width".to_owned()));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(chassis, true).unwrap();
    allow_attachments(&mut doc);
    let top = json!({"occurrence": chassis.to_string(),
                     "geometry": {"body": chassis_body, "face": face(&doc, chassis_body, "end")}});
    let bottom = json!({"occurrence": carriage.to_string(),
                        "geometry": {"body": carriage_body,
                                     "face": face(&doc, carriage_body, "start")}});
    let slide = uid(&command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x", "flip": true,
               "a": bottom, "b": top, "position": {"tx": tx}}),
    ));
    doc.activate_component(chassis_component).unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    doc.activate_component(ComponentUid::ROOT).unwrap();
    *doc.kernel().curves.borrow_mut() = square(10.0);
    let rig = Carriage {
        doc,
        chassis_component,
        carriage,
        carriage_body,
        slide,
        sketch,
    };
    assert_eq!(rig.doc.status(slide), Some(&FeatureStatus::Ok));
    rig
}

/// The reporter's case: two chassis projections made in two Positions
/// stay where they are when a third Position is shown, while the ordinary
/// projection follows the carriage; a common dimension edited moves both
/// with their own Positions; a motion study's playback moves only the
/// ordinary one.
#[test]
fn projections_in_two_positions_stay_when_a_third_is_shown() {
    let mut rig = carriage();
    // Today's linked projection follows the carriage as it is driven.
    rig.project(None);
    let at_zero = rig.points(0);
    rig.drive(40.0);
    assert_near(&rig.points(0), &shifted(&at_zero, 40.0), "followed to 40");
    let low = rig.run(json!({"cmd": "capture_assembly_position", "name": "Low"}));
    assert_eq!(low["name"], "Low");
    assert_eq!(
        low["joints"],
        json!([{"joint": rig.slide.to_string(), "name": "Joint1", "motion": "tx", "value": 40.0}])
    );
    assert_eq!(low["parameters"], json!([]));
    assert_eq!(rig.doc.undo_label(), Some("Capture Low"));
    rig.drive(120.0);
    rig.run(json!({"cmd": "capture_assembly_position", "name": "High"}));
    rig.drive(200.0);
    // Without a name: Position1.
    let far = rig.run(json!({"cmd": "capture_assembly_position"}));
    assert_eq!(far["name"], "Position1");
    rig.drive(0.0);

    // Projections made in Low and High: where those Positions put the
    // carriage, the design's carriage at 0.
    rig.project(Some("Low"));
    rig.project(Some("High"));
    assert_near(&rig.points(0), &at_zero, "the design as it is");
    assert_near(&rig.points(1), &shifted(&at_zero, 40.0), "in Low");
    assert_near(&rig.points(2), &shifted(&at_zero, 120.0), "in High");
    let s = query(
        &rig.doc,
        json!({"query": "sketch", "uid": rig.sketch.to_string()}),
    );
    assert_eq!(s["projections"][0]["link"].get("position"), None, "{s}");
    assert_eq!(s["projections"][1]["link"]["position"], low["id"], "{s}");
    assert_eq!(rig.doc.status(rig.sketch), Some(&FeatureStatus::Ok));

    // A third Position shown: the carriage goes there, the ordinary
    // projection with it; Low's and High's stay.
    rig.run(json!({"cmd": "show_assembly_position", "position": "Position1"}));
    assert_eq!(rig.doc.undo_label(), Some("Show Position1"));
    assert!((rig.carriage_x() - 200.0).abs() < 1e-9);
    assert_near(&rig.points(0), &shifted(&at_zero, 200.0), "shown at 200");
    assert_near(&rig.points(1), &shifted(&at_zero, 40.0), "Low stays");
    assert_near(&rig.points(2), &shifted(&at_zero, 120.0), "High stays");
    assert!(!warnings(&rig.doc, rig.sketch).contains("position"));

    // The positions query lists them with the sketch that uses them.
    let listed = query(&rig.doc, json!({"query": "assembly_positions"}));
    let names: Vec<&str> = listed["positions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Low", "High", "Position1"]);
    assert_eq!(listed["positions"][0]["users"], json!([rig.sketch]));
    assert_eq!(listed["positions"][2]["users"], json!([]));

    // A common dimension of the carriage edited (the mock's face with it):
    // both Positions' projections follow, each where its Position puts the
    // carriage, as the ordinary one does when the design is shown there.
    *rig.doc.kernel().curves.borrow_mut() = square(20.0);
    rig.run(json!({"cmd": "set_parameter", "name": "carriage_width", "expression": "20 mm"}));
    let low_now = rig.points(1);
    let high_now = rig.points(2);
    let wide = |points: &[[f64; 2]]| {
        points.iter().map(|p| p[0]).fold(f64::MIN, f64::max)
            - points.iter().map(|p| p[0]).fold(f64::MAX, f64::min)
    };
    assert!((wide(&low_now) - 20.0).abs() < 1e-6, "{low_now:?}");
    assert!((wide(&high_now) - 20.0).abs() < 1e-6, "{high_now:?}");
    rig.run(json!({"cmd": "show_assembly_position", "position": "Low"}));
    assert_near(&rig.points(0), &low_now, "Low shown");
    rig.run(json!({"cmd": "show_assembly_position", "position": "High"}));
    assert_near(&rig.points(0), &high_now, "High shown");
    assert_near(&rig.points(1), &low_now, "Low kept");

    // A motion study plays the carriage: the ordinary projection follows,
    // the Positions' stay.
    let slide = rig.slide.to_string();
    rig.run(json!({"cmd": "add_motion_study", "steps": 10, "keys": [
        {"joint": slide, "motion": "tx", "points": [[0, 0], [10, 60]]}]}));
    // (At 120 now: played to 60, everything 60 back.)
    let before_play = rig.points(0);
    let x_before = rig.carriage_x();
    rig.run(json!({"cmd": "play_study", "study": "Study1", "step": 10}));
    assert!((rig.carriage_x() - (x_before - 60.0)).abs() < 1e-6);
    assert_near(&rig.points(0), &shifted(&before_play, -60.0), "played");
    assert_near(&rig.points(1), &low_now, "Low after the study");
    assert_near(&rig.points(2), &high_now, "High after the study");
    rig.doc.undo();
    assert_near(&rig.points(0), &before_play, "undone");
}

/// A projection made as the design is now is moved into a Position and
/// back (`set_projection_position`); a Position renamed keeps its
/// projections; one recaptured moves them; the problems keep the last
/// geometry and say what is wrong in words.
#[test]
fn a_projection_moves_between_positions_and_problems_are_told() {
    let mut rig = carriage();
    rig.drive(40.0);
    rig.run(json!({"cmd": "capture_assembly_position", "name": "Low"}));
    rig.drive(0.0);
    rig.project(None);
    let at_zero = rig.points(0);
    let sketch = rig.sketch.to_string();
    rig.run(json!({"cmd": "set_projection_position", "sketch": sketch,
                   "projection": 0, "position": "Low"}));
    assert_near(&rig.points(0), &shifted(&at_zero, 40.0), "moved into Low");
    rig.run(json!({"cmd": "set_projection_position", "sketch": sketch, "projection": 0}));
    assert_near(&rig.points(0), &at_zero, "back to the design");
    rig.run(json!({"cmd": "set_projection_position", "sketch": sketch,
                   "projection": 0, "position": "Low"}));

    // Renamed: the projection keeps it (by id).
    rig.run(json!({"cmd": "rename_assembly_position", "position": "Low",
                   "new_name": "Parked"}));
    assert_near(&rig.points(0), &shifted(&at_zero, 40.0), "renamed");
    assert!(!warnings(&rig.doc, rig.sketch).contains("position"));
    let error = refused(
        &mut rig.doc,
        json!({"cmd": "show_assembly_position", "position": "Low"}),
    );
    assert!(error.contains("there is no saved position"), "{error}");

    // Captured again at 70: the projection follows.
    rig.drive(70.0);
    rig.run(json!({"cmd": "recapture_assembly_position", "position": "Parked"}));
    assert_near(&rig.points(0), &shifted(&at_zero, 70.0), "captured again");

    // The Position deleted: the projection stays where it was shown (the
    // sketch keeps it there in the same step) and says the saved position
    // is gone; the sketch does not fail.
    rig.run(json!({"cmd": "delete_assembly_position", "position": "Parked"}));
    assert_eq!(rig.doc.status(rig.sketch), Some(&FeatureStatus::Ok));
    assert_near(&rig.points(0), &shifted(&at_zero, 70.0), "kept");
    let said = warnings(&rig.doc, rig.sketch);
    assert!(
        said.contains("the saved position it uses is no longer in the design"),
        "{said}"
    );
    // A new Position does not take the deleted one's id.
    let next = rig.run(json!({"cmd": "capture_assembly_position", "name": "Other"}));
    assert_eq!(next["id"], 2);
    assert!(warnings(&rig.doc, rig.sketch).contains("no longer in the design"));
    rig.doc.undo();
    rig.doc.undo();
    assert!(!warnings(&rig.doc, rig.sketch).contains("position"));

    // The joint it sets deleted: said in words.
    let slide = rig.slide.to_string();
    rig.run(json!({"cmd": "delete_feature", "uid": slide}));
    assert_eq!(rig.doc.status(rig.sketch), Some(&FeatureStatus::Ok));
    let said = warnings(&rig.doc, rig.sketch);
    assert!(
        said.contains("a joint the saved position sets is no longer in the design"),
        "{said}"
    );
    rig.doc.undo();
    assert!(!warnings(&rig.doc, rig.sketch).contains("position"));

    // The source gone in the Position (the mock's face gives no curves):
    // the projection's general words, and the geometry the sketch keeps:
    // where it was shown when the Position was captured again (at 40), as
    // any linked projection whose source is gone keeps what the sketch
    // keeps.
    assert_near(&rig.points(0), &shifted(&at_zero, 70.0), "followed again");
    rig.doc.kernel().curves.borrow_mut().clear();
    rig.run(json!({"cmd": "set_parameter", "name": "carriage_width", "expression": "12 mm"}));
    assert_near(
        &rig.points(0),
        &shifted(&at_zero, 40.0),
        "the gone source kept",
    );
    let said = warnings(&rig.doc, rig.sketch);
    assert!(said.contains("it is gone"), "{said}");

    // Refusals: a Position for geometry picked without an occurrence (the
    // sketch's own component), a sketch's curves, two Positions of one
    // name.
    let top = face(&rig.doc, rig.carriage_body, "end");
    let error = refused(
        &mut rig.doc,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": top,
               "body": rig.carriage_body, "position": "Parked"}),
    );
    assert!(
        error.contains("only geometry of another component can be seen in a saved position"),
        "{error}"
    );
    let error = refused(
        &mut rig.doc,
        json!({"cmd": "sketch.project", "sketch": sketch,
               "source": {"sketch": sketch}, "position": "Parked"}),
    );
    assert!(
        error.contains("can be projected in a saved position"),
        "{error}"
    );
    let error = refused(
        &mut rig.doc,
        json!({"cmd": "capture_assembly_position", "name": "Parked"}),
    );
    assert!(error.contains("exists"), "{error}");
}

/// A spare carriage placed beside the slider's, projected in a Position,
/// then deleted: the projection says its occurrence is gone in words and
/// keeps its geometry.
#[test]
fn a_gone_occurrence_is_told() {
    let mut rig = carriage();
    let component = rig
        .doc
        .assembly()
        .occurrence(rig.carriage)
        .unwrap()
        .component;
    let spare = rig
        .doc
        .add_occurrence(
            component,
            ComponentUid::ROOT,
            Transform::translation([0.0, 50.0, 0.0]),
        )
        .unwrap();
    rig.drive(40.0);
    rig.run(json!({"cmd": "capture_assembly_position", "name": "Low"}));
    rig.doc.activate_component(rig.chassis_component).unwrap();
    let top = face(&rig.doc, rig.carriage_body, "end");
    rig.run(
        json!({"cmd": "sketch.project", "sketch": rig.sketch.to_string(),
                   "source": top, "body": rig.carriage_body,
                   "occurrence": spare.to_string(), "position": "Low"}),
    );
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    let kept = rig.points(0);
    let deleted = rig.doc.delete_occurrence(spare).unwrap();
    assert!(!deleted.contains(&rig.sketch), "{deleted:?}");
    assert_eq!(rig.doc.status(rig.sketch), Some(&FeatureStatus::Ok));
    let said = warnings(&rig.doc, rig.sketch);
    assert!(
        said.contains("the occurrence it is projected from"),
        "{said}"
    );
    assert_near(&rig.points(0), &kept, "kept");
}

/// The five-axis example: slides along x and y (the y slide driven by the
/// parameter `reach`), a turn, a slide along the turned x and a turn
/// geared to the first. Two Positions keep the free axes and `reach`, not
/// the geared turn nor the parameter-driven slide; projections of the last
/// part in each are where Show Position puts it; the design saves and
/// reopens with one occurrence per part, and a renamed Position keeps its
/// projection.
#[test]
fn a_five_axis_mechanism_keeps_its_positions_without_copies() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "reach", "expression": "0 mm"}),
    );
    let mut parts: Vec<(ComponentUid, OccurrenceUid, BodyUid)> = Vec::new();
    for (i, name) in ["Base", "Axis1", "Axis2", "Axis3", "Axis4", "Axis5"]
        .iter()
        .enumerate()
    {
        let (c, o) = doc
            .create_component(
                Some(name),
                Transform::translation([0.0, 0.0, 5.0 * i as f64]),
                true,
            )
            .unwrap();
        let body = block_in(&mut doc, num(10.0));
        doc.activate_component(ComponentUid::ROOT).unwrap();
        parts.push((c, o, body));
    }
    doc.set_occurrence_grounded(parts[0].1, true).unwrap();
    allow_attachments(&mut doc);
    let side = |doc: &Document<MockKernel>, i: usize, role: &str| {
        let (_, o, body) = parts[i];
        json!({"occurrence": o.to_string(),
               "geometry": {"body": body, "face": face(doc, body, role)}})
    };
    let joints = [
        json!({"kind": "slider", "slide_axis": "x", "position": {"tx": 0}}),
        json!({"kind": "slider", "slide_axis": "y", "position": {"ty": "reach * 2"}}),
        json!({"kind": "revolute", "position": {"rz": 0}}),
        json!({"kind": "slider", "slide_axis": "x", "position": {"tx": 0}}),
        json!({"kind": "revolute", "position": {"rz": 0}}),
    ];
    let mut uids = Vec::new();
    for (i, joint) in joints.iter().enumerate() {
        let mut cmd = joint.clone();
        cmd["cmd"] = json!("add_joint");
        cmd["flip"] = json!(true);
        cmd["a"] = side(&doc, i + 1, "start");
        cmd["b"] = side(&doc, i, "end");
        let added = command(&mut doc, cmd);
        uids.push(uid(&added));
    }
    // The last turn geared to the first.
    command(
        &mut doc,
        json!({"cmd": "add_motion_link",
               "a": {"joint": uids[2].to_string(), "motion": "rz"},
               "b": {"joint": uids[4].to_string(), "motion": "rz"},
               "coupling": {"type": "gear", "ra": 1, "rb": 2}}),
    );
    for joint in &uids {
        assert_eq!(doc.status(*joint), Some(&FeatureStatus::Ok), "{joint}");
    }
    // The base's sketch, after the joints.
    doc.activate_component(parts[0].0).unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    doc.activate_component(ComponentUid::ROOT).unwrap();
    *doc.kernel().curves.borrow_mut() = square(10.0);

    let drive = |doc: &mut Document<MockKernel>, values: [(usize, &str, &str); 3], reach: &str| {
        for (j, motion, value) in values {
            let mut driven = serde_json::Map::new();
            driven.insert(motion.to_owned(), json!(value));
            command(
                doc,
                json!({"cmd": "drive_joint", "joint": uids[j].to_string(),
                       "values": driven}),
            );
        }
        command(
            doc,
            json!({"cmd": "set_parameter", "name": "reach", "expression": reach}),
        );
    };
    drive(
        &mut doc,
        [(0, "tx", "30 mm"), (2, "rz", "30 deg"), (3, "tx", "5 mm")],
        "4 mm",
    );
    let first = command(
        &mut doc,
        json!({"cmd": "capture_assembly_position", "name": "P1", "parameters": ["reach"]}),
    );
    // The free axes, not the geared turn nor the parameter-driven slide.
    let kept: Vec<(String, String)> = first["joints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| {
            (
                j["joint"].as_str().unwrap().to_owned(),
                j["motion"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        kept,
        [
            (uids[0].to_string(), "tx".to_owned()),
            (uids[2].to_string(), "rz".to_owned()),
            (uids[3].to_string(), "tx".to_owned()),
        ]
    );
    assert_eq!(
        first["parameters"],
        json!([{"name": "reach", "value": 4.0}])
    );
    drive(
        &mut doc,
        [(0, "tx", "-20 mm"), (2, "rz", "70 deg"), (3, "tx", "12 mm")],
        "7 mm",
    );
    command(
        &mut doc,
        json!({"cmd": "capture_assembly_position", "name": "P2", "parameters": ["reach"]}),
    );

    // The last part's top projected into the base's sketch in P1, in P2
    // and as the design is now.
    let tool = parts[5];
    doc.activate_component(parts[0].0).unwrap();
    let top = face(&doc, tool.2, "end");
    for position in [Some("P1"), Some("P2"), None] {
        let mut cmd = json!({"cmd": "sketch.project", "sketch": sketch.to_string(),
                             "source": top, "body": tool.2, "linked": true,
                             "occurrence": tool.1.to_string()});
        if let Some(position) = position {
            cmd["position"] = json!(position);
        }
        command(&mut doc, cmd);
    }
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let in_p1 = projected(&doc, sketch, 0);
    let in_p2 = projected(&doc, sketch, 1);
    assert_ne!(in_p1, in_p2);
    // Each where the design is when its Position is shown.
    command(
        &mut doc,
        json!({"cmd": "show_assembly_position", "position": "P1"}),
    );
    assert_near(&projected(&doc, sketch, 2), &in_p1, "P1 shown");
    command(
        &mut doc,
        json!({"cmd": "show_assembly_position", "position": "P2"}),
    );
    assert_near(&projected(&doc, sketch, 2), &in_p2, "P2 shown");
    assert_near(&projected(&doc, sketch, 0), &in_p1, "P1 kept");

    // Several joints played by a study: P1's and P2's projections stay.
    command(
        &mut doc,
        json!({"cmd": "add_motion_study", "steps": 10, "keys": [
            {"joint": uids[0].to_string(), "motion": "tx", "points": [[0, 0], [10, 15]]},
            {"joint": uids[2].to_string(), "motion": "rz", "points": [[0, 0], [10, "45 deg"]]}]}),
    );
    command(
        &mut doc,
        json!({"cmd": "play_study", "study": "Study1", "step": 10}),
    );
    assert_near(&projected(&doc, sketch, 0), &in_p1, "P1 after the study");
    assert_near(&projected(&doc, sketch, 1), &in_p2, "P2 after the study");

    // Saved and reopened: one occurrence per part, the Positions and the
    // projections as they were.
    let occurrences = doc.assembly().occurrences.len();
    let components = doc.assembly().components.len();
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    *reopened.kernel().curves.borrow_mut() = square(10.0);
    reopened.recompute();
    assert_eq!(reopened.assembly().occurrences.len(), occurrences);
    assert_eq!(reopened.assembly().components.len(), components);
    assert_eq!(
        query(&reopened, json!({"query": "assembly_positions"})),
        query(&doc, json!({"query": "assembly_positions"}))
    );
    assert_eq!(reopened.status(sketch), Some(&FeatureStatus::Ok));
    assert_near(&projected(&reopened, sketch, 0), &in_p1, "P1 reopened");
    assert_near(&projected(&reopened, sketch, 1), &in_p2, "P2 reopened");

    // Renamed: still referenced, still where it was; saved again too.
    command(
        &mut reopened,
        json!({"cmd": "rename_assembly_position", "position": "P1", "new_name": "Home"}),
    );
    assert_near(&projected(&reopened, sketch, 0), &in_p1, "renamed");
    assert!(!warnings(&reopened, sketch).contains("position"));
    let again = Document::from_json(&reopened.to_json(), MockKernel::default()).unwrap();
    assert_eq!(
        json!(again.assembly_position("Home").unwrap().id),
        first["id"]
    );
}

/// A parameter that only the carriage's appearance follows (mitcad#5094),
/// in a design whose chassis sketch sees the carriage in a saved Position:
/// changing it evaluates no feature and no Position, and the projection
/// stays; the carriage's width, which its block reads, still recomputes.
#[test]
fn a_look_parameter_evaluates_nothing_where_a_sketch_sees_a_position() {
    let mut rig = carriage();
    rig.drive(40.0);
    rig.run(json!({"cmd": "capture_assembly_position", "name": "Low"}));
    rig.drive(0.0);
    rig.project(Some("Low"));
    let in_low = rig.points(0);
    rig.run(json!({"cmd": "add_parameter", "name": "Finish", "expression": "'Black'"}));
    rig.run(
        json!({"cmd": "set_body_appearance", "uid": rig.carriage_body.to_string(),
                   "expression": "if(Finish = 'Black'; 'paint_black'; 'paint_red')"}),
    );
    let look = |rig: &Carriage| rig.doc.body_attributes(rig.carriage_body).appearance;
    assert_eq!(look(&rig).as_deref(), Some("paint_black"));

    let recomputes = rig.doc.recompute_count();
    rig.run(json!({"cmd": "set_parameter", "name": "Finish", "expression": "'Red'"}));
    assert_eq!(
        rig.doc.recompute_count(),
        recomputes,
        "a change of looks only recomputed"
    );
    let evaluated = rig.doc.stats().evaluated;
    assert!(evaluated.is_empty(), "{evaluated:?}");
    assert_eq!(look(&rig).as_deref(), Some("paint_red"));
    assert_near(&rig.points(0), &in_low, "Low kept");
    assert_eq!(rig.doc.status(rig.sketch), Some(&FeatureStatus::Ok));
    // Undo: the same.
    rig.doc.undo().unwrap();
    assert_eq!(rig.doc.recompute_count(), recomputes);
    assert_eq!(look(&rig).as_deref(), Some("paint_black"));

    // The width the carriage's block reads recomputes, and the projection
    // in Low follows it.
    *rig.doc.kernel().curves.borrow_mut() = square(20.0);
    rig.run(json!({"cmd": "set_parameter", "name": "carriage_width", "expression": "20 mm"}));
    assert!(rig.doc.recompute_count() > recomputes);
    let wide = rig.points(0);
    let width = wide.iter().map(|p| p[0]).fold(f64::MIN, f64::max)
        - wide.iter().map(|p| p[0]).fold(f64::MAX, f64::min);
    assert!((width - 20.0).abs() < 1e-6, "{wide:?}");
}

/// The carriage at `Offset`, worked out from `Slide` with `offset` after
/// `setup`'s commands: 20 mm in the design, where Slide is 10 mm. The
/// chassis's sketch sees it as the design is (projection 0) and in the
/// Position Far, which sets Slide to 15 mm (projection 1). The parameters
/// Spare, which follows Slide, and Free move nothing (mitcad#6732).
fn followed(setup: &[Value], offset: &str) -> Carriage {
    let parameter = |name: &str, expression: &str| {
        json!({"cmd": "add_parameter", "name": name, "unit": "mm",
               "expression": expression})
    };
    let mut commands = vec![parameter("Slide", "10 mm")];
    commands.extend_from_slice(setup);
    commands.push(parameter("Offset", offset));
    commands.push(parameter("Spare", "Slide * 2"));
    commands.push(parameter("Free", "8 mm"));
    let mut rig = carriage_at(&commands, &json!("Offset"));
    rig.run(json!({"cmd": "set_parameter", "name": "Slide", "expression": "15 mm"}));
    let far = rig.run(json!({"cmd": "capture_assembly_position", "name": "Far",
                             "parameters": ["Slide"]}));
    assert_eq!(far["joints"], json!([]), "the slide follows Slide");
    rig.run(json!({"cmd": "set_parameter", "name": "Slide", "expression": "10 mm"}));
    rig.project(None);
    rig.project(Some("Far"));
    rig.assert_seen(30.0);
    rig
}

/// `set_table` of the table Stops: where the slide goes for a Slide of 10,
/// 15 and 99 mm.
fn stops(reach: [f64; 3]) -> Value {
    json!({"cmd": "set_table", "name": "Stops", "table": {
        "columns": [{"name": "At", "unit": "mm"}, {"name": "Reach", "unit": "mm"}],
        "rows": [[10, reach[0]], [15, reach[1]], [99, reach[2]]]}})
}

fn set_expression(name: &str, expression: &str) -> Value {
    json!({"cmd": "set_parameter", "name": name, "expression": expression})
}

impl Carriage {
    /// The design's carriage is at 20 mm, and the sketch sees it at `far`
    /// in the Position.
    #[track_caller]
    fn assert_seen(&self, far: f64) {
        assert!(
            (self.carriage_x() - 20.0).abs() < 1e-9,
            "the design's own carriage at {}",
            self.carriage_x()
        );
        assert_eq!(self.doc.status(self.sketch), Some(&FeatureStatus::Ok));
        let said = warnings(&self.doc, self.sketch);
        assert!(!said.contains("position"), "{said}");
        let design = self.points(0);
        assert_near(&self.points(1), &shifted(&design, far - 20.0), "in Far");
    }

    /// An edit that keeps the design's values and moves the carriage in the
    /// Position: one undo step, in which the sketch is made again; undo and
    /// redo give the places of before and after.
    #[track_caller]
    fn edit_moves(&mut self, edit: Value, label: &str, before: f64, after: f64) {
        self.assert_seen(before);
        let depth = self.doc.undo_depth();
        self.run(edit);
        assert_eq!(self.doc.undo_depth(), depth + 1);
        assert_eq!(self.doc.undo_label(), Some(label));
        let evaluated = self.doc.stats().evaluated;
        assert!(evaluated.contains(&self.sketch), "{evaluated:?}");
        self.assert_seen(after);
        assert_eq!(self.doc.undo().as_deref(), Some(label));
        self.assert_seen(before);
        self.run(json!({"cmd": "redo"}));
        self.assert_seen(after);
    }

    /// An edit that changes nothing the Position uses: an undo step that
    /// recomputes nothing.
    #[track_caller]
    fn edit_keeps(&mut self, edit: Value) {
        let recomputes = self.doc.recompute_count();
        let versions = self.doc.versions();
        let depth = self.doc.undo_depth();
        self.run(edit.clone());
        assert_eq!(self.doc.undo_depth(), depth + 1, "{edit}");
        assert_eq!(self.doc.recompute_count(), recomputes, "{edit}");
        assert_eq!(self.doc.versions(), versions, "{edit}");
    }
}

/// An expression and a limit edited so that the design's value stays and
/// the Position's changes: the projection in the Position follows in the
/// edit's undo step. Expressions whose values the Position's joints do not
/// use recompute nothing (mitcad#6732).
#[test]
fn a_projection_in_a_position_follows_an_expression_that_keeps_the_design_s_value() {
    let mut rig = followed(&[], "Slide * 2");
    rig.edit_moves(
        set_expression("Offset", "Slide + 10 mm"),
        "Change Offset",
        30.0,
        25.0,
    );
    rig.edit_moves(
        json!({"cmd": "set_parameter", "name": "Offset", "max": "22 mm"}),
        "Change Limits of Offset",
        25.0,
        22.0,
    );
    // One that nothing follows, one whose own value changes in the
    // Position where nothing reads it, and one with the same values in both.
    rig.edit_keeps(set_expression("Free", "4 mm * 2"));
    rig.edit_keeps(set_expression("Spare", "Slide + 10 mm"));
    rig.edit_keeps(set_expression("Offset", "10 mm + Slide"));
    rig.assert_seen(22.0);
}

/// A cell of a table that only the Position's value looks up, and one that
/// neither does (mitcad#6732).
#[test]
fn a_projection_in_a_position_follows_a_cell_only_the_position_looks_up() {
    let mut rig = followed(
        &[stops([20.0, 30.0, 7.0])],
        "XLOOKUP(Slide; Stops.At; Stops.Reach)",
    );
    rig.edit_moves(stops([20.0, 25.0, 7.0]), "Edit Table Stops", 30.0, 25.0);
    rig.edit_keeps(stops([20.0, 25.0, 8.0]));
    rig.edit_keeps(set_expression("Free", "4 mm * 2"));
    rig.assert_seen(25.0);
}

/// A limit that the design's value keeps and the Position's does not: the
/// sketch says at once that the Position cannot be used, and follows it
/// again when the limit gives way (mitcad#6732).
#[test]
fn a_projection_says_when_a_limit_refuses_the_position_s_value() {
    let mut rig = followed(&[], "Slide * 2");
    let refused = "a parameter the saved position sets does not take its saved value";
    rig.run(json!({"cmd": "set_parameter", "name": "Slide", "max": "12 mm", "strict": true}));
    let said = warnings(&rig.doc, rig.sketch);
    assert!(said.contains(refused), "{said}");
    // The same problem still: nothing to make again.
    rig.edit_keeps(set_expression("Free", "4 mm * 2"));
    rig.doc.undo().unwrap();
    rig.doc.undo().unwrap();
    rig.assert_seen(30.0);
    rig.run(json!({"cmd": "redo"}));
    let said = warnings(&rig.doc, rig.sketch);
    assert!(said.contains(refused), "{said}");
    rig.run(json!({"cmd": "set_parameter", "name": "Slide", "max": "40 mm"}));
    rig.assert_seen(30.0);
}

/// [`followed`] with Offset twice what a driven dimension measures: Slide,
/// 10 mm in the design and 15 mm in the Position. And the dimension's
/// parameter.
fn followed_measure() -> (Carriage, String) {
    let mut rig = followed(
        &[
            json!({"cmd": "sketch.create"}),
            json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
                   "width": 60, "height": "Slide"}),
            json!({"cmd": "sketch.add_dimension", "sketch": "F1",
                   "dimension": {"type": "length", "line": "c4"}, "driven": true}),
        ],
        "Slide * 2",
    );
    let parameters = query(&rig.doc, json!({"query": "parameters"}));
    let measured = parameters
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == "reference")
        .unwrap_or_else(|| panic!("the driven dimension's parameter: {parameters}"));
    assert_eq!(measured["owner"], "F1");
    assert!((measured["value"].as_f64().unwrap() - 10.0).abs() < 1e-9);
    let measured = measured["name"].as_str().unwrap().to_owned();
    rig.run(set_expression("Offset", &format!("{measured} * 2")));
    (rig, measured)
}

/// The slide follows a driven dimension: what it measures in the Position
/// counts there, for an expression that moves the carriage and for one that
/// does not (mitcad#6732).
#[test]
fn a_projection_in_a_position_follows_an_expression_of_a_driven_dimension() {
    let (mut rig, measured) = followed_measure();
    rig.edit_moves(
        set_expression("Offset", &format!("{measured} + 10 mm")),
        "Change Offset",
        30.0,
        25.0,
    );
    rig.edit_keeps(set_expression("Free", "4 mm * 2"));
    rig.assert_seen(25.0);
}

/// In the design, the slide takes what the driven dimension measures in the
/// edit that changes it, not in the next one (mitcad#6732); the Position's
/// carriage stays.
#[test]
fn a_slide_follows_a_driven_dimension_in_the_edit_that_changes_it() {
    let (mut rig, _) = followed_measure();
    rig.run(set_expression("Slide", "12 mm"));
    assert!((rig.carriage_x() - 24.0).abs() < 1e-9);
    assert_near(&rig.points(1), &shifted(&rig.points(0), 6.0), "in Far");
    rig.doc.undo().unwrap();
    rig.assert_seen(30.0);
    rig.run(json!({"cmd": "redo"}));
    assert!((rig.carriage_x() - 24.0).abs() < 1e-9);
}

/// A feature after a sketch that sees a saved Position goes through itself
/// only, in the design and in the Position (mitcad#7018).
#[test]
fn a_position_in_use_goes_on_from_its_last_evaluation() {
    let mut rig = carriage();
    rig.drive(40.0);
    rig.run(json!({"cmd": "capture_assembly_position", "name": "Low"}));
    rig.drive(0.0);
    rig.project(Some("Low"));
    let in_low = rig.points(0);
    let features = rig.doc.features().count() as u64;
    let lookups = rig.doc.cache().stats.lookups;
    let block = json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
                       "width": 10, "height": 5, "operation": "new_body"});
    rig.doc
        .add_feature(&mitcad_model::test_support::def(block), None)
        .unwrap();
    let taken = rig.doc.cache().stats.lookups - lookups;
    assert!(taken <= 4 && taken < features, "{taken} of {features}");
    assert_near(&rig.points(0), &in_low, "Low kept");
}

/// A sketch with a projection in a Position and an Equation Curve whose
/// parameter changed without a sketch edit: the Position captured again
/// keeps the sketch as it is shown, the curve as it is drawn now
/// (mitcad#6210).
#[test]
fn a_position_captured_again_keeps_an_equation_curve_as_drawn() {
    let mut rig = carriage();
    rig.drive(40.0);
    rig.run(json!({"cmd": "capture_assembly_position", "name": "Low"}));
    rig.project(Some("Low"));
    rig.run(json!({"cmd": "add_parameter", "name": "h", "expression": "4 mm"}));
    let sketch = rig.sketch;
    let made = rig.run(
        json!({"cmd": "sketch.equation_curve", "sketch": sketch, "y": "h * x / 20",
               "start": 20, "end": 30}),
    );
    // How high above its place at 1 mm the sketch stores each of its points.
    let stored = |rig: &Carriage| -> Vec<f64> {
        let FeatureDef::Sketch(def) = &rig.doc.feature(sketch).unwrap().def else {
            panic!("{sketch} is not a sketch");
        };
        let point = |p: &Value| {
            let id = p.as_str().unwrap().parse::<Ref>().unwrap().uid();
            match def.entity(id).map(|e| &e.kind) {
                Some(EntityKind::Point { at }) => at[1] * 20.0 / at[0],
                other => panic!("{p} is no point: {other:?}"),
            }
        };
        made["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(point)
            .collect()
    };
    let all = |found: Vec<f64>, h: f64| {
        assert!(found.len() >= 8, "{found:?}");
        assert!(found.iter().all(|v| (v - h).abs() < 1e-6), "{found:?}");
    };
    rig.run(set_expression("h", "8 mm"));
    all(stored(&rig), 4.0);
    rig.drive(70.0);
    rig.run(json!({"cmd": "recapture_assembly_position", "position": "Low"}));
    assert_eq!(rig.doc.status(sketch), Some(&FeatureStatus::Ok));
    all(stored(&rig), 8.0);
}
