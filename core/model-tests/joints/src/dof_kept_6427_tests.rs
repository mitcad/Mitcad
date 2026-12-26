// SPDX-License-Identifier: MIT
//! The degrees of freedom are worked out again only when something they
//! depend on changes (mitcad#6427), with the mock kernel: the analyses are
//! counted (`Document::dof_analyses`), and after every step the kept
//! reports are those worked out afresh (`Document::joint_dof_afresh`).
//!
//! The assembly has two components with joints. In the root: a grounded
//! base, three parts on sliders along z (the third in a rigid group with
//! another part), one on a turn that a motion link couples to the first
//! slider, and a Frame no joint of the root holds. In the Frame: an Arm on
//! a turn. The joints are on fixed points of the components' coordinates,
//! where the parts already are; only the base has a body.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::joints::DofReport;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

struct Bench {
    doc: Document<MockKernel>,
    frame: ComponentUid,
    body: BodyUid,
    second_slider: String,
    group: String,
    link: String,
}

fn at(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

fn bench() -> Bench {
    let mut doc = Document::new(MockKernel::default());
    let (_, base) = doc
        .create_component(Some("Base"), Transform::IDENTITY, true)
        .unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let block = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(base, true).unwrap();
    for (name, x) in [
        ("First", 20.0),
        ("Second", 40.0),
        ("Third", 60.0),
        ("Turn", 80.0),
        ("Rider", 100.0),
    ] {
        doc.create_component(Some(name), at(x, 0.0, 0.0), false)
            .unwrap();
    }
    let (frame, _) = doc
        .create_component(Some("Frame"), at(0.0, 200.0, 0.0), true)
        .unwrap();
    doc.create_component(Some("Arm"), Transform::IDENTITY, false)
        .unwrap();
    let mut bench = Bench {
        doc,
        frame,
        body: BodyUid::new(block, 0),
        second_slider: String::new(),
        group: String::new(),
        link: String::new(),
    };
    bench.uid_of(
        json!({"cmd": "add_joint", "name": "ArmTurn", "kind": "revolute",
                        "a": {"occurrence": "Arm:1", "geometry": {"point": [0, 0, 0]}},
                        "b": {"geometry": {"point": [0, 0, 0]}}}),
    );
    bench.doc.activate_component(ComponentUid::ROOT).unwrap();
    let mut joint = |name: &str, kind: &str, part: &str, x: f64| {
        bench.uid_of(json!({"cmd": "add_joint", "name": name, "kind": kind,
                            "a": {"occurrence": part, "geometry": {"point": [0, 0, 0]}},
                            "b": {"occurrence": "Base:1", "geometry": {"point": [x, 0, 0]}}}))
    };
    joint("Slide1", "slider", "First:1", 20.0);
    let second = joint("Slide2", "slider", "Second:1", 40.0);
    joint("Slide3", "slider", "Third:1", 60.0);
    joint("Turn1", "revolute", "Turn:1", 80.0);
    bench.second_slider = second;
    bench.group =
        bench.uid_of(json!({"cmd": "add_rigid_group", "occurrences": ["Third:1", "Rider:1"]}));
    bench.link = bench.uid_of(json!({"cmd": "add_motion_link",
                                     "a": {"joint": "Turn1", "motion": "rz"},
                                     "b": {"joint": "Slide1", "motion": "tz"},
                                     "coupling": {"type": "rack_pinion", "radius": 2}}));
    bench
}

impl Bench {
    fn run(&mut self, command: Value) -> Value {
        let text = command.to_string();
        match self.doc.command(&text) {
            Ok(result) => serde_json::from_str(&result).unwrap(),
            Err(e) => panic!("{text}: {e}"),
        }
    }

    /// Runs a command that adds a feature; its uid.
    fn uid_of(&mut self, command: Value) -> String {
        let result = self.run(command);
        assert_eq!(result["error"], Value::Null, "{result}");
        assert!(result["solved"].as_bool().unwrap_or(true), "{result}");
        result["uid"].as_str().unwrap().to_owned()
    }

    /// The reports of the root and the Frame.
    fn reports(&self) -> [DofReport; 2] {
        [ComponentUid::ROOT, self.frame].map(|c| self.doc.joint_dof(c))
    }

    /// How many analyses the application's refresh takes now: the `joints`
    /// query, then again with nothing changed (which takes none). The
    /// answers are the ones worked out afresh.
    fn analyses(&self, what: &str) -> u64 {
        let before = self.doc.dof_analyses();
        let first = query(&self.doc, json!({"query": "joints"}));
        let taken = self.doc.dof_analyses() - before;
        let again = query(&self.doc, json!({"query": "joints"}));
        assert_eq!(first, again, "{what}");
        let afresh = [ComponentUid::ROOT, self.frame].map(|c| self.doc.joint_dof_afresh(c));
        assert_eq!(self.reports(), afresh, "{what}");
        for report in &afresh {
            let listed = first["dof"]
                .as_array()
                .unwrap()
                .iter()
                .find(|d| d["component"] == report.component.to_string())
                .unwrap_or_else(|| panic!("{what}: {} is not listed", report.component));
            assert_eq!(listed["total"], report.total, "{what}");
            assert_eq!(listed["overconstrained"], report.overconstrained, "{what}");
            let mobile: Vec<bool> = report.units.iter().map(|u| u.mobile).collect();
            let units = listed["units"].as_array().unwrap();
            let listed: Vec<bool> = units
                .iter()
                .map(|u| u["mobile"].as_bool().unwrap())
                .collect();
            assert_eq!(listed, mobile, "{what}");
        }
        assert_eq!(self.doc.dof_analyses(), before + taken, "{what}");
        taken
    }

    /// Runs `command`, then undo, redo and undo: each takes `expected`
    /// analyses, and undo and redo give the reports of before and after.
    /// The reports after the command.
    fn step(&mut self, command: Value, expected: u64) -> [DofReport; 2] {
        let what = command.to_string();
        let before = self.reports();
        let result = self.run(command);
        assert!(result["error"].is_null(), "{what}: {result}");
        assert_eq!(self.analyses(&what), expected, "{what}");
        let after = self.reports();
        for (history, reports) in [("undo", &before), ("redo", &after), ("undo", &before)] {
            self.run(json!({"cmd": history}));
            let what = format!("{history} of {what}");
            assert_eq!(self.analyses(&what), expected, "{what}");
            assert_eq!(&self.reports(), reports, "{what}");
        }
        after
    }
}

/// Showing, hiding, naming, colouring and activating analyse nothing, and
/// neither do their undo and redo.
#[test]
fn what_moves_nothing_takes_no_analysis() {
    let mut bench = bench();
    assert_eq!(bench.analyses("the first time"), 2);
    let before = bench.reports();
    for command in [
        json!({"cmd": "set_occurrence_visible", "occurrence": "First:1", "visible": false}),
        json!({"cmd": "set_occurrence_visible", "occurrence": "Frame:1", "visible": false}),
        json!({"cmd": "set_body_visible", "uid": bench.body, "visible": false}),
        json!({"cmd": "rename_component", "component": "Second", "name": "Carriage"}),
        json!({"cmd": "set_component_color", "component": "Third", "color": 3}),
    ] {
        assert_eq!(bench.step(command, 0), before);
    }
    bench.run(json!({"cmd": "activate_component", "component": "Frame"}));
    assert_eq!(bench.analyses("another component active"), 0);
}

/// Each change of what the degrees of freedom depend on takes one analysis
/// of the component it is in, and so do its undo and redo; the other
/// component's report stays.
#[test]
fn each_change_takes_one_analysis_of_its_component() {
    let mut bench = bench();
    assert_eq!(bench.analyses("the first time"), 2);
    let [root, frame] = bench.reports();
    assert!(!root.overconstrained);

    // A joint: the second part may turn too.
    let uid = bench.second_slider.clone();
    let feature = query(&bench.doc, json!({"query": "feature", "uid": uid}));
    let mut def = feature["def"].clone();
    def["kind"] = json!("cylindrical");
    let after = bench.step(json!({"cmd": "edit_feature", "uid": uid, "def": def}), 1);
    assert_eq!(after[0].total, root.total + 1);

    // One more joint, which repeats the second slider's equations.
    let after = bench.step(
        json!({"cmd": "add_joint", "name": "Again", "kind": "slider",
               "a": {"occurrence": "Second:1", "geometry": {"point": [0, 0, 10]}},
               "b": {"occurrence": "Base:1", "geometry": {"point": [40, 0, 10]}}}),
        1,
    );
    assert_eq!(after[0].total, root.total);
    assert!(after[0].overconstrained);
    assert_eq!(after[0].redundant.len(), 1);

    // The motion link and the rigid group.
    let link = bench.link.clone();
    let after = bench.step(json!({"cmd": "suppress_feature", "uid": link}), 1);
    assert_eq!(after[0].total, root.total + 1);
    let group = bench.group.clone();
    let after = bench.step(json!({"cmd": "suppress_feature", "uid": group}), 1);
    assert_eq!(after[0].total, root.total + 6);

    // The grounding.
    let after = bench.step(
        json!({"cmd": "ground_occurrence", "occurrence": "Base:1", "grounded": false}),
        1,
    );
    assert_eq!(after[0].total, root.total + 6);

    // A placement: a joint driven, in the root and in the Frame.
    let after = bench.step(
        json!({"cmd": "drive_joint", "joint": "Slide2", "values": {"tz": 5}}),
        1,
    );
    assert_eq!(after[0], root);
    let after = bench.step(
        json!({"cmd": "drive_joint", "joint": "ArmTurn", "values": {"rz": "30 deg"}}),
        1,
    );
    assert_eq!(after, [root.clone(), frame.clone()]);

    // Where a part no joint is on is changes no joint's equations.
    let after = bench.step(
        json!({"cmd": "set_occurrence_transform", "occurrence": "Frame:1",
               "transform": {"translation": [0, 300, 0]}}),
        0,
    );
    assert_eq!(after, [root.clone(), frame.clone()]);

    // The marker before the motion link, the last feature, and back.
    let features = bench.doc.features().count();
    bench.run(json!({"cmd": "set_marker", "position": features - 1}));
    assert_eq!(bench.analyses("rolled back"), 1);
    assert_eq!(bench.reports()[0].total, root.total + 1);
    bench.run(json!({"cmd": "set_marker", "position": features}));
    assert_eq!(bench.analyses("rolled forward"), 1);
    assert_eq!(bench.reports(), [root, frame]);
}

/// A flexible occurrence's inner parts are units of the root: making it
/// flexible and driving its joint for it alone analyse the root again, and
/// hiding it does not.
#[test]
fn a_flexible_occurrence_counts_for_its_parent() {
    let mut bench = bench();
    assert_eq!(bench.analyses("the first time"), 2);
    let flexible = json!({"cmd": "set_occurrence_flexible", "occurrence": "Frame:1"});
    let after = bench.step(flexible.clone(), 1);
    assert!(after[0].units.iter().any(|u| !u.under.is_empty()));
    bench.run(flexible);
    assert_eq!(bench.analyses("flexible"), 1);
    // The Arm turns in this occurrence alone: the Frame's own report stays.
    bench.step(
        json!({"cmd": "drive_joint", "joint": "ArmTurn", "occurrence": "Frame:1",
               "values": {"rz": "30 deg"}}),
        1,
    );
    bench.step(
        json!({"cmd": "set_occurrence_visible", "occurrence": "Frame:1", "visible": false}),
        0,
    );
}

/// The `joints` query with `dof` false gives the same answer without the
/// degrees of freedom, and works none out: what Drive Joint and Motion
/// Link ask at every update of the commands' availability.
#[test]
fn the_joints_without_degrees_of_freedom_take_no_analysis() {
    let bench = bench();
    let before = bench.doc.dof_analyses();
    let plain = query(&bench.doc, json!({"query": "joints", "dof": false}));
    assert_eq!(bench.doc.dof_analyses(), before);
    assert!(plain.get("dof").is_none(), "{plain}");
    assert_eq!(plain["joints"].as_array().unwrap().len(), 5);
    assert_eq!(plain["joints"][1]["motions"], json!(["tz"]));
    let mut all = query(&bench.doc, json!({"query": "joints"}));
    assert_eq!(all["dof"].as_array().unwrap().len(), 2);
    assert_eq!(
        query(&bench.doc, json!({"query": "joints", "dof": true})),
        all
    );
    all.as_object_mut().unwrap().remove("dof");
    assert_eq!(plain, all);
}
