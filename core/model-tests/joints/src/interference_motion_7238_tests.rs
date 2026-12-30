// SPDX-License-Identifier: MIT
//! Interference over a motion (mitcad#7238) with the mock kernel: a joint's
//! range, a motion study of two joints, a joint that others are linked to,
//! a joint inside a flexible occurrence, contact sets the motion goes
//! through, pairs that touch or overlap from the start, overlaps accepted
//! as meant and those that grow on the way (mitcad#7242), a check cancelled
//! or out of time, a check kept, undone, saved and told as changed, and a
//! position of the motion as a preview. The search itself is tested by
//! `motion_search_tests.rs`, the exact shapes by `cli.interference_motion`.
//!
//! The mock's blocks are 10 x 10 x 5 at their component's origin. The plate
//! (Plate:1) is grounded at the origin; the pin (Pin:1) slides along x on
//! its top (x from `tx` to `tx + 10`, z from 5 to 10), so that it touches
//! the wall (Wall:1, grounded, x from 20 to 30) at 10, fills it at 20 and
//! leaves it at 30; the knob (Knob:1) turns about z on the plate's top.

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, InterferenceAnalysis, RecomputeMonitor};
use mitcad_model_api::{AnalysisApi, DocumentApi};

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    match doc.query(&query.to_string()) {
        Ok(answer) => serde_json::from_str(&answer).unwrap(),
        Err(e) => panic!("{query}: {e}"),
    }
}

fn query_error(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// A 10 x 10 x 5 block in the active component.
fn block_in(doc: &mut Document<MockKernel>) -> BodyUid {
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

fn face(doc: &Document<MockKernel>, body: BodyUid, role: &str) -> String {
    doc.body_shape(body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == role)
        .unwrap()
        .to_string()
}

/// A mock kernel that measures the bodies' boxes.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_interferences.set(true);
    kernel.measures_selections.set(true);
    kernel
}

struct Rig {
    doc: Document<MockKernel>,
    pin: OccurrenceUid,
    plate: BodyUid,
    pin_body: BodyUid,
    wall: BodyUid,
    knob: BodyUid,
}

fn rig() -> Rig {
    let mut doc = Document::new(kernel());
    let part = |doc: &mut Document<MockKernel>, name: &str, at: [f64; 3]| {
        let (_, o) = doc
            .create_component(Some(name), Transform::translation(at), true)
            .unwrap();
        let body = block_in(doc);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        (o, body)
    };
    let (plate, plate_body) = part(&mut doc, "Plate", [0.0; 3]);
    let (pin, pin_body) = part(&mut doc, "Pin", [100.0, 0.0, 0.0]);
    let (wall, wall_body) = part(&mut doc, "Wall", [20.0, 0.0, 5.0]);
    let (_, knob_body) = part(&mut doc, "Knob", [0.0, 100.0, 0.0]);
    doc.set_occurrence_grounded(plate, true).unwrap();
    doc.set_occurrence_grounded(wall, true).unwrap();
    let on = |occurrence: &str, body: BodyUid, face: String| json!({"occurrence": occurrence, "geometry": {"body": body, "face": face}});
    let top = on("Plate:1", plate_body, face(&doc, plate_body, "end"));
    let pin_bottom = on("Pin:1", pin_body, face(&doc, pin_body, "start"));
    let knob_bottom = on("Knob:1", knob_body, face(&doc, knob_body, "start"));
    command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x", "flip": true,
               "a": pin_bottom, "b": top, "position": {"tx": 0}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "revolute", "flip": true,
               "a": knob_bottom, "b": top, "position": {"rz": 0}}),
    );
    Rig {
        doc,
        pin,
        plate: plate_body,
        pin_body,
        wall: wall_body,
        knob: knob_body,
    }
}

impl Rig {
    /// The pin against the wall over `motion`.
    fn check(&self, motion: Value) -> Value {
        query(&self.doc, self.asked(motion))
    }

    fn asked(&self, motion: Value) -> Value {
        json!({"query": "interference", "bodies": [self.pin_body, self.wall], "motion": motion})
    }

    fn pin_x(&self) -> f64 {
        self.doc.placement(self.pin).unwrap().translation[0]
    }
}

/// The pin's slide from 0 to `to` mm.
fn slide(to: f64) -> Value {
    json!({"joint": "Joint1", "motion": "tx", "from": 0, "to": to})
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("no number: {value}"))
}

fn near(value: &Value, expected: f64, tolerance: f64) {
    let found = number(value);
    assert!(
        (found - expected).abs() <= tolerance,
        "{found} is not {expected}"
    );
}

/// The one pair of an answer: it collides from `first` to `last`, the most
/// at `worst` by 500 mm³.
fn collides(answer: &Value, first: f64, last: f64, worst: f64) {
    assert_eq!(answer["clear"], false, "{answer}");
    let pairs = answer["pairs"].as_array().unwrap();
    assert_eq!(pairs.len(), 1, "{answer}");
    let pair = &pairs[0];
    assert_eq!(pair["kind"], "collides");
    near(&pair["first"], first, 0.001);
    assert_eq!(pair["ranges"].as_array().unwrap().len(), 1, "{pair}");
    near(&pair["ranges"][0]["from"], first, 0.001);
    near(&pair["ranges"][0]["to"], last, 0.001);
    near(&pair["volume"], 500.0, 1.0);
    near(&pair["at"], worst, 0.05);
    assert_eq!(answer["unchecked"], json!([]), "{answer}");
    assert!(answer.get("stopped").is_none(), "{answer}");
}

#[test]
fn a_slide_through_a_wall_is_told_and_moves_nothing() {
    let rig = rig();
    let revision = rig.doc.revision();
    let answer = rig.check(slide(40.0));
    collides(&answer, 10.0, 30.0, 20.0);
    let pair = &answer["pairs"][0];
    assert_eq!(pair["occurrence_names"], json!(["Pin:1", "Wall:1"]));
    assert_eq!(
        answer["motion"],
        json!({"joint": "F9", "joint_name": "Joint1", "motion": "tx",
               "from": 0.0, "to": 40.0, "unit": "mm"})
    );
    assert_eq!(rig.doc.revision(), revision);
    assert!(rig.pin_x().abs() < 1e-9);
    // The other way round it comes from the wall's other side.
    let back = rig.check(json!({"joint": "Joint1", "from": 40, "to": "0 mm"}));
    let pair = &back["pairs"][0];
    near(&pair["first"], 30.0, 0.001);
    near(&pair["ranges"][0]["from"], 30.0, 0.001);
    near(&pair["ranges"][0]["to"], 10.0, 0.001);
    // As text.
    let text = rig
        .doc
        .analysis(&rig.asked(slide(40.0)).to_string(), false)
        .unwrap();
    assert!(
        text.contains("Motion: Joint1, 0.000 mm to 40.000 mm"),
        "{text}"
    );
    assert!(text.contains("Collisions: 1"), "{text}");
}

#[test]
fn ten_and_two_hundred_steps_find_the_same() {
    let rig = rig();
    for steps in [10, 200] {
        let mut asked = rig.asked(slide(40.0));
        asked["steps"] = json!(steps);
        collides(&query(&rig.doc, asked), 10.0, 30.0, 20.0);
    }
}

#[test]
fn a_clear_motion_tells_its_least_clearance_and_a_wanted_one_lists_it() {
    let rig = rig();
    let answer = rig.check(slide(8.0));
    assert_eq!(answer["clear"], true, "{answer}");
    assert_eq!(answer["pairs"], json!([]));
    near(&answer["least"]["distance"], 2.0, 0.005);
    near(&answer["least"]["at"], 8.0, 0.01);
    assert_eq!(answer["least"]["points"].as_array().unwrap().len(), 2);
    let mut asked = rig.asked(slide(8.0));
    asked["clearance"] = json!(3);
    let answer = query(&rig.doc, asked);
    assert_eq!(answer["clear"], false);
    let pair = &answer["pairs"][0];
    assert_eq!(pair["kind"], "close");
    near(&pair["first"], 7.0, 0.001);
    near(&pair["ranges"][0]["to"], 8.0, 1e-9);
    near(&pair["distance"], 2.0, 0.005);
    // In the design where the pin is then: at the wall's near side.
    near(&pair["points"][1][0], 20.0, 1e-6);
    near(&pair["points"][0][0], 18.0, 0.01);
}

#[test]
fn a_study_of_two_joints_is_checked_over_its_steps() {
    let mut rig = rig();
    command(
        &mut rig.doc,
        json!({"cmd": "add_motion_study", "steps": 20, "keys": [
            {"joint": "Joint1", "motion": "tx", "points": [[0, 0], [20, 40]]},
            {"joint": "Joint2", "motion": "rz", "points": [[0, 0], [20, "90 deg"]]}]}),
    );
    let answer = rig.check(json!({"study": "Study1"}));
    collides(&answer, 5.0, 15.0, 10.0);
    assert_eq!(answer["motion"]["unit"], "step");
    assert_eq!(answer["motion"]["to"], 20.0);
}

#[test]
fn a_linked_joint_follows_the_one_checked() {
    let mut rig = rig();
    // The knob's turn slides the pin 2 mm a radian.
    command(
        &mut rig.doc,
        json!({"cmd": "add_motion_link", "a": {"joint": "Joint2", "motion": "rz"},
               "b": {"joint": "Joint1", "motion": "tx"},
               "coupling": {"type": "rack_pinion", "radius": 2}}),
    );
    let answer = rig.check(json!({"joint": "Joint2", "from": 0, "to": 20}));
    collides(&answer, 5.0, 15.0, 10.0);
    assert_eq!(answer["motion"]["unit"], "rad");
}

#[test]
fn a_joint_inside_a_flexible_occurrence_moves_there_alone() {
    let mut doc = Document::new(kernel());
    let (drawer, first) = doc
        .create_component(Some("Drawer"), Transform::IDENTITY, true)
        .unwrap();
    doc.create_component(Some("Tray"), Transform::IDENTITY, true)
        .unwrap();
    block_in(&mut doc);
    doc.activate_component(drawer).unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x",
               "a": {"occurrence": "Tray:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"geometry": {"point": [0, 0, 0]}}, "position": {"tx": 0}}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.copy_occurrence(first, Some(Transform::translation([0.0, 50.0, 0.0])))
        .unwrap();
    doc.create_component(Some("Wall"), Transform::translation([40.0, 0.0, 0.0]), true)
        .unwrap();
    block_in(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": "Drawer:1"}),
    );
    let answer = query(
        &doc,
        json!({"query": "interference", "motion": {"joint": "Joint1", "motion": "tx",
               "occurrence": "Drawer:1", "from": 0, "to": 60}}),
    );
    collides(&answer, 30.0, 50.0, 40.0);
    assert_eq!(answer["motion"]["occurrence_name"], "Drawer:1");
    let names = answer["pairs"][0]["occurrence_names"].to_string();
    assert!(
        names.contains("Drawer:1") && names.contains("Wall:1"),
        "{names}"
    );
    // The other drawer's tray stands still: only the two pairs of the one
    // that moves were looked at.
    assert_eq!(answer["of"], 2);

    // Kept: where the joint stands in the checked drawer is no change; in
    // its own component it moves the other drawer's tray (mitcad#7395).
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": answer["check"]}),
    );
    let changed =
        |doc: &Document<MockKernel>| query(doc, json!({"query": "analyses"}))[0]["changed"].clone();
    assert_eq!(changed(&doc), false);
    command(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": "Joint1", "occurrence": "Drawer:1",
               "values": {"tx": 5}}),
    );
    assert_eq!(changed(&doc), false);
    command(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": "Joint1", "values": {"tx": 5}}),
    );
    assert_eq!(changed(&doc), true);
    doc.undo();
    assert_eq!(changed(&doc), false);
}

#[test]
fn the_motion_goes_through_the_contacts_of_contact_sets() {
    let mut rig = rig();
    command(
        &mut rig.doc,
        json!({"cmd": "add_contact_set", "occurrences": ["Pin:1", "Wall:1"]}),
    );
    collides(&rig.check(slide(40.0)), 10.0, 30.0, 20.0);
}

#[test]
fn a_touch_from_the_start_is_no_collision_and_told_where_it_cannot_be_ruled_out() {
    let rig = rig();
    let asked = json!({"query": "interference", "bodies": [rig.plate, rig.pin_body],
                       "motion": slide(8.0)});
    // This kernel cannot tell the faces near each other.
    let answer = query(&rig.doc, asked.clone());
    assert_eq!(answer["pairs"], json!([]), "{answer}");
    assert_eq!(answer["touching"], 1);
    assert_eq!(answer["clear"], false, "{answer}");
    let part = &answer["unchecked"][0];
    near(&part["from"], 0.0, 1e-9);
    near(&part["to"], 8.0, 1e-9);
    assert_eq!(part["reason"], "close");
    assert_eq!(part["occurrence_names"], json!(["Plate:1", "Pin:1"]));
    // None that could come nearer.
    *rig.doc.kernel().face_gaps.borrow_mut() = Some(Vec::new());
    let answer = query(&rig.doc, asked);
    assert_eq!(answer["clear"], true, "{answer}");
    assert_eq!(answer["unchecked"], json!([]));
    assert!(answer.get("least").is_none(), "{answer}");
}

/// How many overlaps and distances the kernel computed for `asked`.
fn computed(doc: &Document<MockKernel>, asked: Value) -> (Value, [usize; 2]) {
    let made = || ["interferences", "measure_between"].map(|call| doc.kernel().count(call));
    let before = made();
    let answer = query(doc, asked);
    let after = made();
    (answer, [after[0] - before[0], after[1] - before[1]])
}

#[test]
fn bodies_that_slide_on_each_other_all_the_way_are_measured_once() {
    let rig = rig();
    rig.doc.kernel().lists_geometry.set(true);
    let asked = json!({"query": "interference", "bodies": [rig.plate, rig.pin_body],
                       "motion": slide(8.0)});
    let (answer, made) = computed(&rig.doc, asked);
    assert_eq!(answer["clear"], true, "{answer}");
    assert_eq!(answer["touching"], 1);
    assert_eq!(answer["unchecked"], json!([]));
    assert_eq!(made, [1, 1]);
    // From where it touches the wall the pin goes into it: found as ever.
    let answer = rig.check(json!({"joint": "Joint1", "from": 10, "to": 40}));
    let pair = &answer["pairs"][0];
    assert_eq!(pair["kind"], "collides", "{answer}");
    near(&pair["first"], 10.0, 0.05);
    near(&pair["ranges"][0]["to"], 30.0, 0.05);
    near(&pair["volume"], 500.0, 1.0);
}

#[test]
fn an_overlap_from_the_start_is_listed_by_itself_until_it_grows() {
    let rig = rig();
    let from = |from: f64| json!({"joint": "Joint1", "from": from, "to": 40});
    // The pin fills the wall at 20 and only leaves it.
    let answer = rig.check(from(20.0));
    assert_eq!(answer["pairs"], json!([]), "{answer}");
    assert_eq!(answer["overlapping"].as_array().unwrap().len(), 1);
    near(&answer["overlapping"][0]["volume"], 500.0, 1e-6);
    assert_eq!(answer["unchecked"], json!([]), "{answer}");
    assert_eq!(answer["clear"], false);
    // Half in it at 15, it goes on into it.
    let answer = rig.check(from(15.0));
    let pair = &answer["pairs"][0];
    near(&pair["volume_at_start"], 250.0, 1e-6);
    near(&pair["volume"], 500.0, 1.0);
    near(&pair["first"], 15.0, 0.05);
    near(&pair["ranges"][0]["to"], 25.0, 0.05);
    assert_eq!(answer["overlapping"], json!([]));
}

/// The pin in the wall at `at` mm of its slide, that overlap accepted.
fn accepted_at(at: f64, limits: Value) -> Rig {
    let mut rig = rig();
    command(
        &mut rig.doc,
        json!({"cmd": "drive_joint", "joint": "Joint1", "values": {"tx": at}}),
    );
    let mut accept = json!({"cmd": "accept_overlap", "note": "Press fit",
                            "pairs": [{"a": rig.wall, "b": rig.pin_body}]});
    for (key, value) in limits.as_object().unwrap() {
        accept[key] = value.clone();
    }
    command(&mut rig.doc, accept);
    rig
}

#[test]
fn an_accepted_overlap_is_no_collision_of_a_motion() {
    let rig = accepted_at(20.0, json!({"depth_limit": 5}));
    let from = |from: f64| json!({"joint": "Joint1", "from": from, "to": 40});
    // In the wall from the start, and run into on the way.
    for start in [20.0, 15.0, 0.0] {
        let answer = rig.check(from(start));
        assert_eq!(answer["pairs"], json!([]), "{answer}");
        assert_eq!(answer["overlapping"], json!([]), "{answer}");
        assert_eq!(
            answer["clear"],
            answer["unchecked"] == json!([]),
            "{answer}"
        );
        assert!(answer.get("least").is_none(), "{answer}");
        let row = &answer["accepted"][0];
        assert_eq!(row["state"], "accepted", "{answer}");
        near(&row["volume"], 500.0, 1.0);
        assert_eq!(row["accepted"]["note"], "Press fit");
        assert_eq!(row["accepted"]["id"], 1);
        assert_eq!(answer["accepted"].as_array().unwrap().len(), 1);
    }
    // The overlaps the search computed are the ones judged (mitcad#7642):
    // no more of them than without a record.
    let (answer, judged) = computed(&rig.doc, rig.asked(from(20.0)));
    assert_eq!(answer["clear"], true);
    let mut without = accepted_at(20.0, json!({}));
    without.doc.undo();
    let (answer, searched) = computed(&without.doc, without.asked(from(20.0)));
    assert!(answer.get("accepted").is_none(), "{answer}");
    assert_eq!(judged[0], searched[0]);
    let text = rig
        .doc
        .analysis(&rig.asked(from(20.0)).to_string(), false)
        .unwrap();
    assert!(text.contains("Accepted overlaps: 1"), "{text}");
    assert!(text.contains("Press fit"), "{text}");
}

#[test]
fn an_accepted_overlap_that_grows_on_the_way_is_told_with_where() {
    // Deeper on its way out than the limit lets it: said where it is.
    let rig = accepted_at(20.0, json!({}));
    let answer = rig.check(json!({"joint": "Joint1", "from": 20, "to": 40}));
    assert_eq!(answer["clear"], false, "{answer}");
    assert!(answer.get("accepted").is_none(), "{answer}");
    let grown = &answer["overlapping"][0]["grown"];
    assert_eq!(grown["in"], json!(["depth"]), "{answer}");
    assert!(number(&grown["at"]) > 20.0, "{answer}");
    assert_eq!(grown["accepted"]["id"], 1);

    // More of it than accepted: at its largest.
    let rig = accepted_at(12.0, json!({"depth_limit": 5}));
    let answer = rig.check(slide(40.0));
    let pair = &answer["pairs"][0];
    assert_eq!(pair["kind"], "collides", "{answer}");
    assert_eq!(pair["grown"]["in"], json!(["volume"]), "{answer}");
    assert_eq!(pair["grown"]["at"], pair["at"]);

    // However wide the volume's limit is: past the wall's middle the pin is
    // in it with its other end.
    let rig = accepted_at(12.0, json!({"depth_limit": 5, "volume_limit": 1000}));
    assert_eq!(rig.check(slide(20.0))["clear"], true);
    let answer = rig.check(slide(40.0));
    let grown = &answer["pairs"][0]["grown"];
    assert_eq!(grown["in"], json!(["place"]), "{answer}");
    assert!(number(&grown["at"]) > 20.0, "{answer}");
}

#[test]
fn a_cancel_and_a_time_limit_keep_what_was_found() {
    let mut rig = rig();
    let monitor = Arc::new(RecomputeMonitor::new());
    rig.doc.set_monitor(Some(Arc::clone(&monitor)));
    *rig.doc.kernel().cancel_after_measures.borrow_mut() =
        Some((Arc::new(AtomicUsize::new(30)), monitor));
    let answer = rig.check(slide(40.0));
    assert_eq!(answer["stopped"]["reason"], "cancelled", "{answer}");
    assert_eq!(answer["stopped"]["checked"], 0);
    assert_eq!(answer["pairs"][0]["kind"], "collides", "{answer}");
    assert_eq!(answer["clear"], false);
    // Cancelled before anything was looked at: the query says so.
    let error = query_error(&rig.doc, rig.asked(slide(40.0)));
    assert!(error.contains("cancel"), "{error}");

    rig.doc.set_monitor(None);
    let mut asked = rig.asked(slide(40.0));
    asked["time_limit"] = json!(1e-6);
    let answer = query(&rig.doc, asked);
    assert_eq!(answer["stopped"]["reason"], "time", "{answer}");
    assert_eq!(answer["clear"], false);
}

#[test]
fn a_kept_check_is_undone_saved_and_told_as_changed() {
    let mut rig = rig();
    // Placed by rounding off the origin, which the file leaves out
    // (mitcad#7382).
    let off = Transform::translation([1e-12, 0.0, 0.0]);
    rig.doc.create_component(Some("Spare"), off, false).unwrap();
    let answer = rig.check(slide(40.0));
    let def = answer["check"].clone();
    assert_eq!(def["type"], "interference");
    let added = command(&mut rig.doc, json!({"cmd": "add_analysis", "def": def}));
    let name = added["name"].clone();
    let kept = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "analyses"}))
            .as_array()
            .unwrap()
            .first()
            .cloned()
    };
    assert_eq!(kept(&rig.doc).unwrap()["changed"], false);
    // Run again by its name.
    let again = query(&rig.doc, json!({"query": "interference", "name": name}));
    collides(&again, 10.0, 30.0, 20.0);
    assert_eq!(again["check"], def);

    // Where the checked joint stands is no change, another joint's place is.
    command(
        &mut rig.doc,
        json!({"cmd": "drive_joint", "joint": "Joint1", "values": {"tx": 5}}),
    );
    assert_eq!(kept(&rig.doc).unwrap()["changed"], false);
    command(
        &mut rig.doc,
        json!({"cmd": "drag_occurrence", "occurrence": "Pin:1", "target": [8, 0, 5]}),
    );
    assert!((rig.pin_x() - 8.0).abs() < 1e-6, "{}", rig.pin_x());
    assert_eq!(kept(&rig.doc).unwrap()["changed"], false);
    rig.doc.undo();
    command(
        &mut rig.doc,
        json!({"cmd": "drive_joint", "joint": "Joint2", "values": {"rz": 0.5}}),
    );
    assert_eq!(kept(&rig.doc).unwrap()["changed"], true);
    rig.doc.undo();
    assert_eq!(kept(&rig.doc).unwrap()["changed"], false);

    // Grounding the component the joint moves is a change, and so is
    // ungrounding one (mitcad#7384).
    for (occurrence, grounded) in [("Pin:1", true), ("Wall:1", false)] {
        command(
            &mut rig.doc,
            json!({"cmd": "ground_occurrence", "occurrence": occurrence, "grounded": grounded}),
        );
        assert_eq!(kept(&rig.doc).unwrap()["changed"], true, "{occurrence}");
        rig.doc.undo();
        assert_eq!(kept(&rig.doc).unwrap()["changed"], false, "{occurrence}");
    }

    // Saved and opened again.
    let text = rig.doc.to_json();
    let mut copy = Document::from_json(&text, kernel()).unwrap();
    assert_eq!(copy.to_json(), text);
    // Not evaluated yet, and then evaluated (mitcad#7382).
    assert_eq!(kept(&copy).unwrap()["changed"], false);
    copy.recompute();
    assert_eq!(kept(&copy).unwrap()["changed"], false);
    collides(
        &query(&copy, json!({"query": "interference", "name": name})),
        10.0,
        30.0,
        20.0,
    );

    // The drive and the check taken back.
    rig.doc.undo();
    rig.doc.undo();
    assert!(kept(&rig.doc).is_none());
}

/// Two grounded Drawers 50 apart, Drawer:1 flexible, each with a Tray that
/// slides free along x (Joint1, the Drawer's) and a Box 20 up that nothing
/// in the Drawer holds. In the root the Box of Drawer:1 slides free along x
/// (Joint2).
fn drawers() -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    let (drawer, first) = doc
        .create_component(Some("Drawer"), Transform::IDENTITY, true)
        .unwrap();
    for (name, up) in [("Tray", 0.0), ("Box", 20.0)] {
        doc.create_component(Some(name), Transform::translation([0.0, 0.0, up]), true)
            .unwrap();
        block_in(&mut doc);
        doc.activate_component(drawer).unwrap();
    }
    let slider = |of: &str, up: f64| {
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x",
               "a": {"occurrence": of, "geometry": {"point": [0, 0, 0]}},
               "b": {"geometry": {"point": [0, 0, up]}}})
    };
    command(&mut doc, slider("Tray:1", 0.0));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .copy_occurrence(first, Some(Transform::translation([0.0, 50.0, 0.0])))
        .unwrap();
    for drawer in [first, second] {
        doc.set_occurrence_grounded(drawer, true).unwrap();
    }
    doc.set_occurrence_flexible(first, true).unwrap();
    command(&mut doc, slider("Drawer:1/Box:1", 20.0));
    doc
}

/// Keeps a check of all bodies over `motion`.
fn keep(doc: &mut Document<MockKernel>, motion: Value) {
    let answer = query(doc, json!({"query": "interference", "motion": motion}));
    command(
        doc,
        json!({"cmd": "add_analysis", "def": answer["check"].clone()}),
    );
}

/// Whether the design has changed since, by the kept checks in their order.
fn changed(doc: &Document<MockKernel>) -> Vec<bool> {
    query(doc, json!({"query": "analyses"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|kept| kept["changed"].as_bool().unwrap())
        .collect()
}

#[test]
fn making_an_occurrence_flexible_or_rigid_changes_a_kept_check() {
    let mut doc = drawers();
    let make = |doc: &mut Document<MockKernel>, flexible: bool| {
        command(
            doc,
            json!({"cmd": "set_occurrence_flexible", "occurrence": "Drawer:2", "flexible": flexible}),
        );
    };
    let motion = json!({"joint": "Joint2", "from": 0, "to": 10});
    keep(&mut doc, motion.clone());
    assert_eq!(changed(&doc), [false]);
    make(&mut doc, true);
    assert_eq!(changed(&doc), [true]);
    doc.undo();
    assert_eq!(changed(&doc), [false]);
    // Kept with it flexible, and then rigid again.
    make(&mut doc, true);
    keep(&mut doc, motion);
    assert_eq!(changed(&doc), [true, false]);
    make(&mut doc, false);
    assert_eq!(changed(&doc), [false, true]);
    doc.undo();
    assert_eq!(changed(&doc), [true, false]);
}

#[test]
fn a_drag_in_a_flexible_occurrence_changes_the_checks_that_do_not_move_it() {
    let mut doc = drawers();
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": "Drawer:2"}),
    );
    keep(
        &mut doc,
        json!({"joint": "Joint1", "occurrence": "Drawer:1", "from": 0, "to": 10}),
    );
    keep(&mut doc, json!({"joint": "Joint2", "from": 0, "to": 10}));
    assert_eq!(changed(&doc), [false, false]);
    for (part, up, expected) in [
        // A free part and a free joint that neither check moves.
        ("Drawer:2/Box:1", 20, [true, true]),
        ("Drawer:2/Tray:1", 0, [true, true]),
        // The first check's joint, and the part the second one's moves.
        ("Drawer:1/Tray:1", 0, [false, true]),
        ("Drawer:1/Box:1", 20, [true, false]),
    ] {
        let before = doc.revision();
        command(
            &mut doc,
            json!({"cmd": "drag_occurrence", "occurrence": part,
                   "point": [0, 0, up], "target": [7, 0, up]}),
        );
        assert_ne!(doc.revision(), before, "{part} was not moved");
        assert_eq!(changed(&doc), expected, "{part}");
        doc.undo();
        assert_eq!(changed(&doc), [false, false], "{part} back");
    }
}

/// Keeps the check over a whole turn of a joint without limits, drives the
/// joint and expects no change and the same range (mitcad#7400).
fn whole_turn_stays(doc: &mut Document<MockKernel>, asked: &Value, drive: Value) {
    let first = query(doc, asked.clone());
    let added = command(doc, json!({"cmd": "add_analysis", "def": first["check"]}));
    command(doc, drive);
    // The joint is somewhere else now: asked anew the turn begins there.
    let anew = query(doc, asked.clone());
    assert_ne!(anew["motion"]["from"], first["motion"]["from"], "{anew}");
    let kept = query(doc, json!({"query": "analyses"}))[0].clone();
    assert_eq!(kept["changed"], false, "{kept}");
    let again = query(doc, json!({"query": "interference", "name": added["name"]}));
    assert_eq!(again["motion"], first["motion"]);
    assert_eq!(again["check"], first["check"]);
}

#[test]
fn a_kept_whole_turn_stays_the_same_when_its_joint_is_driven() {
    let mut rig = rig();
    let asked = json!({"query": "interference", "bodies": [rig.knob, rig.wall],
                       "motion": {"joint": "Joint2"}});
    whole_turn_stays(
        &mut rig.doc,
        &asked,
        json!({"cmd": "drive_joint", "joint": "Joint2", "values": {"rz": 0.5}}),
    );

    // The same in a flexible occurrence.
    let mut doc = Document::new(kernel());
    let (hinge, _) = doc
        .create_component(Some("Hinge"), Transform::IDENTITY, true)
        .unwrap();
    doc.create_component(Some("Flap"), Transform::IDENTITY, true)
        .unwrap();
    block_in(&mut doc);
    doc.activate_component(hinge).unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "revolute",
               "a": {"occurrence": "Flap:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"geometry": {"point": [0, 0, 0]}}, "position": {"rz": 0}}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("Wall"), Transform::translation([40.0, 0.0, 0.0]), true)
        .unwrap();
    block_in(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": "Hinge:1"}),
    );
    whole_turn_stays(
        &mut doc,
        &json!({"query": "interference",
                "motion": {"joint": "Joint1", "occurrence": "Hinge:1"}}),
        json!({"cmd": "drive_joint", "joint": "Joint1", "occurrence": "Hinge:1",
               "values": {"rz": 0.5}}),
    );
}

#[test]
fn a_whole_turn_is_another_check_with_another_body_or_place_alone() {
    let mut rig = rig();
    // Without a range: a whole turn from where the knob stands.
    let def: InterferenceAnalysis =
        serde_json::from_value(json!({"motion": {"joint": "F10", "motion": "rz"}})).unwrap();
    let state = |rig: &Rig| rig.doc.checked_state(&def).expect("the turn's state");
    let before = state(&rig);
    command(
        &mut rig.doc,
        json!({"cmd": "drive_joint", "joint": "Joint2", "values": {"rz": 0.5}}),
    );
    assert_eq!(state(&rig), before);
    // The plate thicker, and another component placed elsewhere.
    rig.doc.set_parameter("d3", 6.0).unwrap();
    assert_ne!(state(&rig), before);
    rig.doc.undo();
    assert_eq!(state(&rig), before);
    let place = Transform::translation([0.0, 0.0, 50.0]);
    rig.doc
        .create_component(Some("Post"), place, false)
        .unwrap();
    let with_post = state(&rig);
    let post = rig.doc.assembly().occurrences.last().unwrap().uid;
    let place = Transform::translation([0.0, 0.0, 60.0]);
    rig.doc
        .set_occurrence_transform(post, place, false)
        .unwrap();
    assert_ne!(state(&rig), with_post);
    rig.doc.undo();
    assert_eq!(state(&rig), with_post);
}

#[test]
fn a_kept_check_follows_its_study() {
    let mut rig = rig();
    command(
        &mut rig.doc,
        json!({"cmd": "add_motion_study", "steps": 20, "keys": [
            {"joint": "Joint1", "motion": "tx", "points": [[0, 0], [20, 40]]}]}),
    );
    let def = rig.check(json!({"study": "Study1"}))["check"].clone();
    command(&mut rig.doc, json!({"cmd": "add_analysis", "def": def}));
    command(
        &mut rig.doc,
        json!({"cmd": "edit_motion_study", "name": "Study1", "new_name": "Opening"}),
    );
    let kept = query(&rig.doc, json!({"query": "analyses"}))[0].clone();
    assert_eq!(kept["motion"], json!({"study": "Opening"}), "{kept}");
    // Its study deleted, it says so.
    command(
        &mut rig.doc,
        json!({"cmd": "delete_motion_study", "name": "Opening"}),
    );
    let kept = query(&rig.doc, json!({"query": "analyses"}))[0].clone();
    assert!(kept["error"].is_string(), "{kept}");
}

#[test]
fn a_position_of_the_motion_is_a_preview() {
    let rig = rig();
    let pose = query(
        &rig.doc,
        json!({"query": "motion_pose", "motion": slide(40.0), "at": 20}),
    );
    let placements = pose["placements"].as_array().unwrap();
    assert_eq!(placements.len(), 1, "{pose}");
    assert_eq!(placements[0]["path"], rig.pin.to_string());
    near(&placements[0]["transform"][0][3], 20.0, 1e-9);
    assert!(rig.pin_x().abs() < 1e-9);
    let error = query_error(
        &rig.doc,
        json!({"query": "motion_pose", "motion": slide(40.0), "at": 41}),
    );
    assert!(error.contains("not in the range"), "{error}");
}

#[test]
fn what_cannot_be_checked_is_refused_in_words() {
    let mut rig = rig();
    let error = query_error(&rig.doc, rig.asked(json!({"joint": "Joint1"})));
    assert!(error.contains("slides without limits"), "{error}");
    let error = query_error(
        &rig.doc,
        rig.asked(json!({"joint": "Joint1", "study": "S"})),
    );
    assert!(error.contains("a joint or a motion study"), "{error}");
    let error = query_error(
        &rig.doc,
        rig.asked(json!({"joint": "Joint2", "motion": "tx"})),
    );
    assert!(error.contains("has no free motion"), "{error}");
    // The knob's turn moves neither of the two.
    let error = query_error(&rig.doc, rig.asked(json!({"joint": "Joint2"})));
    assert!(error.contains("moves none of these bodies"), "{error}");
    let mut asked = rig.asked(Value::Null);
    asked["clearance"] = json!(1);
    let error = query_error(&rig.doc, asked);
    assert!(error.contains("go with a motion"), "{error}");
    let error = rig
        .doc
        .command(
            &json!({"cmd": "add_analysis", "def": {"type": "interference", "clearance": 1}})
                .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("goes with a motion"), "{error}");
}
