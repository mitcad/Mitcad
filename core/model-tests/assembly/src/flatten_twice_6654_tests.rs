// SPDX-License-Identifier: MIT
//! Discard History with Flatten keeps a linked component placed once for
//! each placement of the sub-assembly it is in, and leaves a placement of
//! that sub-assembly outside the flattened component as it is
//! (mitcad#6654), with the mock kernel. A sub-assembly of a post and a
//! linked motor is placed twice in a frame, the second time turned a
//! quarter, and for some tests in the design beside the frame too.
//! (A flexible linked component: `flatten_flexible_6654_tests.rs` of the
//! joints' tests.)

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::properties::PropertyOwner;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, InstanceView};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn shift(x: f64, y: f64) -> Transform {
    Transform::translation([x, y, 0.0])
}

/// The texts of a list's items, sorted: for lists with an order of their
/// own.
fn sorted(items: &Value) -> Vec<String> {
    let items = items.as_array().unwrap_or_else(|| panic!("{items}"));
    let mut texts: Vec<String> = items.iter().map(Value::to_string).collect();
    texts.sort();
    texts
}

/// The boxes of the visible ones of `instances` in the design, sorted.
fn boxes_of(doc: &Doc, instances: Vec<InstanceView>) -> Vec<String> {
    let mut out: Vec<String> = instances
        .into_iter()
        .filter(|i| i.visible)
        .map(|i| {
            let shape = doc.body_shape(i.body).unwrap();
            let kernel = doc.kernel();
            let placed = kernel.transform_shape(shape, &i.transform, None).unwrap();
            let b = placed.bounds.unwrap();
            // (Plus 0: no -0.)
            let round = |v: f64| (v * 1000.0).round() / 1000.0 + 0.0;
            format!("{:?} {:?}", b.min.map(round), b.max.map(round))
        })
        .collect();
    out.sort();
    out
}

fn boxes(doc: &Doc) -> Vec<String> {
    boxes_of(doc, doc.instances())
}

struct Rig {
    doc: Doc,
    frame: (ComponentUid, OccurrenceUid),
    sub: ComponentUid,
    /// The sub-assembly's placements in the frame.
    places: [OccurrenceUid; 2],
    /// Its placement in the design, beside the frame.
    outside: Option<OccurrenceUid>,
    post: OccurrenceUid,
    motor: (ComponentUid, OccurrenceUid),
    /// Where the motor's design is.
    dir: PathBuf,
}

impl Rig {
    fn new(name: &str, outside: bool) -> Self {
        let mut doc = Document::new(MockKernel::default());
        let kernel = doc.kernel();
        kernel.adopts_bounds.set(true);
        kernel.box_faces.set(true);
        kernel.box_edges.set(true);
        kernel.lists_geometry.set(true);
        let frame = doc
            .create_component(Some("Frame"), shift(10.0, 0.0), true)
            .unwrap();
        let (sub, first) = doc
            .create_component(Some("Sub"), shift(100.0, 0.0), true)
            .unwrap();
        let mut part = |name: &str, x: f64| {
            doc.activate_component(sub).unwrap();
            let (component, occurrence) = doc
                .create_component(Some(name), shift(x, 0.0), true)
                .unwrap();
            run(
                &mut doc,
                json!({"cmd": "add_feature", "def": {
                    "type": "box", "plane": "xy", "corner": [0, 0], "length": 40, "width": 30,
                    "height": 20, "operation": "new_body"}}),
            );
            (component, occurrence)
        };
        let (_, post) = part("Post", 0.0);
        let motor = part("Motor", 50.0);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let dir = unique_temp_dir(name);
        let saved = run(
            &mut doc,
            json!({"cmd": "save_component_as_design", "component": "Motor",
                   "path": dir.join("Motor.mitcad"), "base": dir, "replace": true}),
        );
        assert_eq!(saved["replaced"], true, "{saved}");
        doc.activate_component(frame.0).unwrap();
        let turned = Transform {
            linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [0.0, 1000.0, 0.0],
        };
        let second = doc.copy_occurrence(first, Some(turned)).unwrap();
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let outside = outside.then(|| {
            doc.copy_occurrence(first, Some(shift(0.0, -500.0)))
                .unwrap()
        });
        Self {
            doc,
            frame,
            sub,
            places: [first, second],
            outside,
            post,
            motor,
            dir,
        }
    }

    /// Where the motor is seen through a placement in the frame.
    fn motor_in(&self, placement: usize) -> String {
        format!(
            "{}/{}/{}",
            self.frame.1, self.places[placement], self.motor.1
        )
    }

    /// Where a path has a point of the motor's.
    fn point(&self, path: &[OccurrenceUid]) -> [f64; 3] {
        self.doc.path_transform(path).apply_point([1.0, 2.0, 3.0])
    }

    /// The plan of Flatten of the frame.
    fn plan(&self) -> Value {
        query(
            &self.doc,
            json!({"query": "discard_history", "component": "Frame", "flatten": true}),
        )
    }

    /// Flattens the frame: the motors that stand where the motor was seen
    /// through the first and the second placement.
    fn flatten(&mut self) -> [OccurrenceUid; 2] {
        let was = self
            .places
            .map(|sub| self.point(&[self.frame.1, sub, self.motor.1]));
        run(
            &mut self.doc,
            json!({"cmd": "discard_history", "component": "Frame", "flatten": true}),
        );
        let motors = self.children(self.frame.0);
        assert_eq!(motors.len(), 2, "{motors:?}");
        was.map(|was| {
            let there = |o: &&OccurrenceUid| {
                let now = self.point(&[self.frame.1, **o]);
                (0..3).all(|k| (now[k] - was[k]).abs() < 1e-6)
            };
            let found: Vec<&OccurrenceUid> = motors.iter().filter(there).collect();
            assert_eq!(found.len(), 1, "one motor at {was:?}");
            let placed = self.doc.assembly().occurrence(*found[0]).unwrap();
            assert_eq!(placed.component, self.motor.0);
            *found[0]
        })
    }

    fn children(&self, component: ComponentUid) -> Vec<OccurrenceUid> {
        let a = self.doc.assembly();
        a.children(component).map(|o| o.uid).collect()
    }

    fn file(&self) -> Value {
        serde_json::from_str(&self.doc.to_json()).unwrap()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        remove_temp(&self.dir);
    }
}

/// D1: both motors and both posts are where they were, the motors placed in
/// the frame, each with a name and the properties of its own; one undo
/// brings the sub-assembly back.
#[test]
fn a_linked_component_stays_at_each_placement_of_its_sub_assembly() {
    let mut rig = Rig::new("6654-twice", false);
    let owner = rig.motor.1.to_string();
    run(
        &mut rig.doc,
        json!({"cmd": "set_property", "owner": owner, "set": "Pset_Common",
               "key": "Reference", "value": "M1"}),
    );
    let was = boxes(&rig.doc);
    assert_eq!(was.len(), 4, "{was:?}");
    let plan = rig.plan();
    assert_eq!(plan["blocked"], Value::Null, "{plan}");
    assert_eq!(plan["kept_components"], 2, "{plan}");
    // The sub-assembly's two placements and the post's.
    assert_eq!(plan["occurrences"], 3, "{plan}");
    assert_eq!(plan["components"], 2, "{plan}");
    assert_eq!(plan["new_bodies"], 2, "{plan}");

    let motors = rig.flatten();
    assert_eq!(boxes(&rig.doc), was);
    assert!(!rig.doc.assembly().exists(rig.sub));
    assert_eq!(rig.doc.component_bodies(rig.frame.0).len(), 2);
    // The first is the occurrence it was.
    assert_eq!(motors[0], rig.motor.1);
    let names = motors.map(|o| rig.doc.assembly().occurrence_name(o));
    assert_eq!(names, ["Motor:1", "Motor:2"]);
    for motor in motors {
        let kept = rig.doc.property_store();
        let own = kept.get(PropertyOwner::Occurrence(motor), "Pset_Common", "Reference");
        assert!(own.is_some(), "the reference of {motor}");
    }

    rig.doc.undo().unwrap();
    assert_eq!(rig.children(rig.frame.0), rig.places);
    assert_eq!(boxes(&rig.doc), was);
}

/// D2: the sub-assembly placed beside the frame keeps its post and its
/// motor, with what is kept about them there.
#[test]
fn a_sub_assembly_placed_outside_keeps_its_linked_component() {
    let mut rig = Rig::new("6654-outside", true);
    let outer = rig.outside.unwrap();
    let on_outer = format!("{outer}/{}", rig.motor.1);
    for occurrence in [on_outer.clone(), rig.motor_in(1)] {
        run(
            &mut rig.doc,
            json!({"cmd": "set_selectable", "occurrence": occurrence, "selectable": false}),
        );
    }
    let through = |rig: &Rig| {
        let instances = rig.doc.instances().into_iter();
        let outer: Vec<InstanceView> = instances.filter(|i| i.path[0] == outer).collect();
        let named: Vec<(Vec<OccurrenceUid>, BodyUid)> =
            outer.iter().map(|i| (i.path.clone(), i.body)).collect();
        (named, boxes_of(&rig.doc, outer))
    };
    let (was, all) = (through(&rig), boxes(&rig.doc));
    assert_eq!((was.0.len(), all.len()), (2, 6), "{was:?}");
    let plan = rig.plan();
    assert_eq!(plan["kept_components"], 2, "{plan}");
    // Nothing but the two placements in the frame goes.
    assert_eq!(plan["occurrences"], 2, "{plan}");
    assert_eq!(plan["components"], 0, "{plan}");

    let motors = rig.flatten();
    assert_eq!(through(&rig), was);
    assert_eq!(boxes(&rig.doc), all);
    assert_eq!(rig.children(rig.sub), [rig.post, rig.motor.1]);
    assert!(!motors.contains(&rig.motor.1), "{motors:?}");
    assert_eq!(
        sorted(&json!(rig.doc.unselectable())),
        sorted(&json!([{"occurrence": on_outer},
                       {"occurrence": format!("{}/{}", rig.frame.1, motors[1])}]))
    );
}

/// D3: the hatching chosen for the motor at each placement is that motor's
/// afterwards.
#[test]
fn each_placement_keeps_its_own_hatch_choice() {
    let mut rig = Rig::new("6654-hatch", false);
    for command in [
        json!({"cmd": "add_drawing", "size": "A3"}),
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 120], "scale": "1:10"}),
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 1,
               "occurrence": rig.motor_in(0), "spacing": 4}),
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 1,
               "occurrence": rig.motor_in(1), "spacing": 6, "angle": 135}),
    ] {
        run(&mut rig.doc, command);
    }
    let hatches = |rig: &Rig| rig.file()["drawings"][0]["sheets"][0]["hatches"].clone();
    let was = hatches(&rig);
    let motors = rig.flatten();
    let [first, second] = motors.map(|o| format!("{}/{o}", rig.frame.1));
    assert_eq!(
        sorted(&hatches(&rig)),
        sorted(&json!([{"occurrence": first, "spacing": 4.0},
                       {"occurrence": second, "angle": 135, "spacing": 6.0}]))
    );
    rig.doc.undo().unwrap();
    assert_eq!(hatches(&rig), was);
}

/// Isolate of the second placement, planes hidden in it, contact sets and
/// the steps of an explode view find each motor where it was.
#[test]
fn what_is_kept_beside_the_timeline_follows_each_placement() {
    let mut rig = Rig::new("6654-beside", false);
    let frame = rig.frame.1;
    let [in_first, in_second] = rig.places.map(|sub| format!("{frame}/{sub}"));
    let motors = [0, 1].map(|placement| rig.motor_in(placement));
    let post = format!("{in_first}/{}", rig.post);
    for command in [
        json!({"cmd": "set_isolation", "items": [{"occurrence": in_second}]}),
        json!({"cmd": "set_view_show", "planes": false, "occurrence": in_second}),
        json!({"cmd": "add_contact_set", "occurrences": motors}),
        json!({"cmd": "add_explode_view", "name": "Apart", "steps": [
            {"occurrences": [motors[1]], "distance": 40, "direction": "z"},
            {"occurrences": [post, motors[0], in_second], "distance": 20, "direction": "z"}]}),
    ] {
        run(&mut rig.doc, command);
    }
    let was = boxes_of(&rig.doc, rig.doc.shown_instances());
    assert_eq!(was.len(), 2, "{was:?}");

    let [first, second] = rig.flatten().map(|o| format!("{frame}/{o}"));
    assert_eq!(boxes_of(&rig.doc, rig.doc.shown_instances()), was);
    let file = rig.file();
    let scoped = &file["display"]["scoped"];
    assert_eq!(*scoped, json!({second.clone(): {"planes": true}}));
    assert_eq!(
        file["contact_sets"][0]["occurrences"],
        json!([first, second])
    );
    let steps = &file["explode_views"][0]["steps"];
    assert_eq!(steps[0]["occurrences"], json!([second]), "{steps}");
    // Everything in the frame moved: the frame does.
    assert_eq!(steps[1]["occurrences"], json!([frame]), "{steps}");
}

/// With the second placement hidden, the motor that stands there is hidden,
/// and the first one is not; the same in a Display State that hid it.
#[test]
fn a_hidden_placement_stays_hidden() {
    let mut rig = Rig::new("6654-hidden", false);
    let bulb = json!({"cmd": "set_occurrence_visible", "occurrence": rig.places[1]});
    let turn = |rig: &mut Rig, visible: bool| {
        let mut command = bulb.clone();
        command["visible"] = json!(visible);
        run(&mut rig.doc, command);
    };
    turn(&mut rig, false);
    run(
        &mut rig.doc,
        json!({"cmd": "add_display_state", "name": "First"}),
    );
    let was = boxes(&rig.doc);
    assert_eq!(was.len(), 2, "{was:?}");
    rig.flatten();
    assert_eq!(boxes(&rig.doc), was);
    rig.doc.undo().unwrap();

    turn(&mut rig, true);
    assert_eq!(boxes(&rig.doc).len(), 4);
    rig.flatten();
    assert_eq!(boxes(&rig.doc).len(), 4);
    let state = rig.doc.display_state_instances("First").unwrap();
    assert_eq!(boxes_of(&rig.doc, state), was);
}
