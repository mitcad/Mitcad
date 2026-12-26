// SPDX-License-Identifier: MIT
//! Replace Component finds a mount frame by its name in the whole of the
//! replacement (mitcad#6933), with the mock kernel. A design linked or
//! copied in with its components has the frames of its parts on those
//! parts, so a fitting's `end_b` may be on itself in one design and on a
//! part in another. A tube stands on the fitting's `end_b`:
//!
//! - a fitting of one component replaced by a design of two with `end_b` on
//!   the second, and the other way round, and by one that has it on its
//!   other part: the tube stays on `end_b`, its joint's path leads to the
//!   occurrence that has the frame, though the replacement has a frame of
//!   its own that the order would give; one undo step brings the old joint
//!   back; linked and as a copy;
//! - an as-built joint, a constraint and a mirror on the frame follow it to
//!   the second part;
//! - a joint's frame override, given in the fitting's coordinates, holds
//!   the tube the same way on a part that is placed turned;
//! - an offset measured from the fitting's other frame, now on another part
//!   than the joint's: it stays, marked and reported, and the replacement
//!   is not refused.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::{FeatureDef, GeomRef};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(reply) => serde_json::from_str(&reply).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// A mount frame: its name, its height and its z, up or down, in its
/// component.
type Frame = (&'static str, f64, f64);

/// A block 10 mm high and the frames, in the active component.
fn part(doc: &mut Document<MockKernel>, frames: &[Frame]) {
    doc.add_feature(
        &def(
            json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
                   "width": 10, "height": 10, "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
    add_frames(doc, frames);
}

fn add_frames(doc: &mut Document<MockKernel>, frames: &[Frame]) {
    for (name, z, up) in frames {
        run(
            doc,
            json!({"cmd": "add_feature", "def": {"type": "joint_origin",
                "geometry": {"origin": [0, 0, z], "normal": [0, 0, up], "x_axis": [1, 0, 0]},
                "mount": {"name": name, "kind": "face", "joint": "revolute"}}}),
        );
    }
}

/// A design of one component.
fn single(frames: &[Frame]) -> String {
    let mut doc = Document::new(MockKernel::default());
    part(&mut doc, frames);
    doc.to_json()
}

/// A design of a Body at its origin and a Nut placed at `nut`, with a frame
/// of its own (`flange`) made before theirs.
fn split(body: &[Frame], nut: Transform, on_nut: &[Frame]) -> String {
    let mut doc = Document::new(MockKernel::default());
    add_frames(&mut doc, &[("flange", 3.0, -1.0)]);
    for (name, at, frames) in [("Body", Transform::IDENTITY, body), ("Nut", nut, on_nut)] {
        doc.create_component(Some(name), at, true).unwrap();
        part(&mut doc, frames);
        doc.activate_component(ComponentUid::ROOT).unwrap();
    }
    doc.to_json()
}

fn up(z: f64) -> Transform {
    Transform::translation([0.0, 0.0, z])
}

/// The designs as files in a folder of their own: a tube, the fitting
/// `single`, and others whose frame `end_b` is 25 mm up, facing up.
fn files(test: &str) -> PathBuf {
    let turned = up(30.0).after(
        &Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], std::f64::consts::PI).expect("a turn"),
    );
    let dir = mitcad_model::testing::unique_temp_dir(test);
    for (name, text) in [
        (
            "tube",
            single(&[("end_a", 0.0, -1.0), ("end_b", 100.0, 1.0)]),
        ),
        (
            "single",
            single(&[("end_a", 15.0, -1.0), ("end_b", 23.0, 1.0)]),
        ),
        // Its first frame is no end: by order it would take `end_b`'s place.
        (
            "taller",
            single(&[
                ("drain", 5.0, -1.0),
                ("end_a", 17.0, -1.0),
                ("end_b", 25.0, 1.0),
            ]),
        ),
        (
            "on_nut",
            split(&[("end_a", 17.0, -1.0)], up(20.0), &[("end_b", 5.0, 1.0)]),
        ),
        (
            "on_body",
            split(&[("end_b", 25.0, 1.0)], up(40.0), &[("end_a", 1.0, -1.0)]),
        ),
        // The Nut upside down, its frame's z down in it: up in the design.
        (
            "on_turned_nut",
            split(&[("end_a", 17.0, -1.0)], turned, &[("end_b", 5.0, -1.0)]),
        ),
    ] {
        std::fs::write(dir.join(format!("{name}.mitcad")), text).unwrap();
    }
    dir
}

/// The fields of `insert_component` and `replace_component` that name the
/// design `name`, with `more`.
fn design(dir: &Path, name: &str, link: bool, more: Value) -> Value {
    let mut fields = json!({"path": format!("{name}.mitcad"), "base": dir.to_string_lossy(),
                            "link": link});
    for (key, value) in more.as_object().unwrap() {
        fields[key] = value.clone();
    }
    fields
}

/// A design with a fitting, grounded, and a tube.
struct Rig {
    doc: Document<MockKernel>,
    dir: PathBuf,
    /// The fitting and its replacement linked, else copied.
    link: bool,
    fitting: OccurrenceUid,
    tube: OccurrenceUid,
}

fn occurrence(reply: &Value) -> OccurrenceUid {
    reply["occurrence"].as_str().unwrap().parse().unwrap()
}

impl Rig {
    /// The fitting of the design `name`, and the tube, inserted with
    /// `placed`; the answer of the tube's insert.
    fn with_tube(test: &str, name: &str, link: bool, placed: Value) -> (Self, Value) {
        let dir = files(test);
        let mut doc = Document::new(MockKernel::default());
        let more = json!({"cmd": "insert_component", "name": "Fitting"});
        let fitting = occurrence(&run(&mut doc, design(&dir, name, link, more)));
        assert_eq!(doc.assembly().occurrence_name(fitting), "Fitting:1");
        run(
            &mut doc,
            json!({"cmd": "ground_occurrence", "occurrence": fitting.to_string()}),
        );
        let inserted = run(&mut doc, design(&dir, "tube", true, placed));
        let rig = Self {
            doc,
            dir,
            link,
            fitting,
            tube: occurrence(&inserted),
        };
        (rig, inserted)
    }

    /// The linked fitting of the design `name`, and the tube beside it.
    fn new(test: &str, name: &str) -> Self {
        let beside = json!({"cmd": "insert_component", "name": "Tube"});
        Self::with_tube(test, name, true, beside).0
    }

    /// The path from the design to the component of `top` that has the
    /// frame `name`, on itself or on one placed in it, and its joint origin.
    fn frame(&self, top: OccurrenceUid, name: &str) -> (String, FeatureUid) {
        let a = self.doc.assembly();
        let component = a.occurrence(top).unwrap().component;
        let mut places = vec![(top.to_string(), component)];
        places.extend(
            a.children(component)
                .map(|o| (format!("{top}/{}", o.uid), o.component)),
        );
        let mut found = places.into_iter().filter_map(|(path, c)| {
            let entry = self.doc.features().find(|f| {
                f.component == c
                    && matches!(&f.def, FeatureDef::JointOrigin(origin)
                        if origin.mount.as_ref().is_some_and(|m| m.name == name))
            })?;
            Some((path, entry.uid))
        });
        let one = found.next().unwrap_or_else(|| panic!("no frame {name}"));
        assert_eq!(found.next(), None, "{name}");
        one
    }

    /// The fields of an origin on a frame.
    fn on(&self, top: OccurrenceUid, name: &str) -> Value {
        let (path, uid) = self.frame(top, name);
        json!({"occurrence": path, "geometry": uid.to_string()})
    }

    /// A rigid joint of the tube's `end_a` to `b`, with `more`.
    fn join(&mut self, b: Value, more: Value) -> FeatureUid {
        let mut command = json!({"cmd": "add_joint", "kind": "rigid",
                                 "a": self.on(self.tube, "end_a"), "b": b});
        for (key, value) in more.as_object().unwrap() {
            command[key] = value.clone();
        }
        let joint = run(&mut self.doc, command);
        let uid = joint["uid"].as_str().unwrap().parse().unwrap();
        self.holds(uid, "before");
        uid
    }

    fn holds(&self, uid: FeatureUid, what: &str) {
        let status = self.doc.status(uid);
        assert!(status.is_some_and(|s| s.is_ok()), "{what}: {status:?}");
    }

    /// The fitting replaced by the design `name`.
    fn replace(&mut self, name: &str) -> Value {
        let more = json!({"cmd": "replace_component", "occurrence": self.fitting.to_string()});
        let command = design(&self.dir, name, self.link, more);
        run(&mut self.doc, command)
    }

    /// A joint's side b: its path and its geometry.
    fn side_b(&self, joint: FeatureUid) -> (String, GeomRef) {
        match &self.doc.feature(joint).unwrap().def {
            FeatureDef::Joint(j) => (j.b.occurrence.to_string(), j.b.geometry.clone()),
            other => panic!("{joint} is no joint: {other:?}"),
        }
    }

    /// The tube's origin is `z` up, its z as `up` says.
    fn stands(&self, z: f64, up: f64, what: &str) {
        let at = self.doc.placement(self.tube).unwrap();
        let height = at.apply_point([0.0; 3])[2];
        let way = at.apply_vector([0.0, 0.0, 1.0])[2];
        assert!(
            (height - z).abs() < 1e-6 && (way - up).abs() < 1e-6,
            "{what}: at z {height}, its z {way}; expected {z}, {up}"
        );
    }

    fn close(self) {
        mitcad_model::testing::remove_temp(&self.dir);
    }
}

/// The answer's row of the slot `slot` of the feature `uid`.
fn row(reply: &Value, uid: FeatureUid, slot: &str) -> Value {
    reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["feature"] == uid.to_string() && r["slot"] == slot)
        .unwrap_or_else(|| panic!("no row {uid} {slot}: {reply}"))
        .clone()
}

/// A tube on the `end_b` of the design `from`, `z` up, replaced by `to`:
/// it is on the `end_b` there, on the component of the fitting that has it
/// (`inside`: one placed in it), and one undo step takes it back.
fn stays_on_end_b(from: &str, z: f64, to: &str, inside: bool) {
    for link in [true, false] {
        let what = format!("{from} by {to}, link: {link}");
        // As Place Component joins it: face to face, turning.
        let mounted = json!({"cmd": "insert_component", "name": "Tube",
                             "mount": {"frame": "end_a",
                                       "at": {"occurrence": "Fitting:1", "frame": "end_b"}}});
        let (mut rig, placed) = Rig::with_tube("6933-whole", from, link, mounted);
        let joint: FeatureUid = placed["joint"].as_str().unwrap().parse().unwrap();
        rig.holds(joint, &what);
        rig.stands(z, 1.0, &what);
        let before = rig.doc.feature(joint).unwrap().def.clone();
        let depth = rig.doc.undo_depth();

        let reply = rig.replace(to);
        assert_eq!(reply["unmatched"], 0, "{what}: {reply}");
        let on_frame = row(&reply, joint, "b");
        assert_eq!(on_frame["matched"], "name", "{what}: {reply}");
        assert_eq!(
            on_frame["message"],
            "its mount frame End B is the replacement's mount frame of the same name"
        );
        rig.holds(joint, &what);
        rig.stands(25.0, 1.0, &what);
        let (path, end_b) = rig.frame(rig.fitting, "end_b");
        assert_eq!(path.contains('/'), inside, "{what}: {path}");
        assert_eq!(rig.side_b(joint), (path, GeomRef::Datum(end_b)), "{what}");

        assert_eq!(rig.doc.undo_depth(), depth + 1, "{what}");
        run(&mut rig.doc, json!({"cmd": "undo"}));
        assert_eq!(rig.doc.feature(joint).unwrap().def, before, "{what}");
        rig.holds(joint, &what);
        rig.stands(z, 1.0, &format!("{what}, undone"));
        rig.close();
    }
}

#[test]
fn a_frame_on_the_fitting_is_found_on_the_second_component_of_its_replacement() {
    stays_on_end_b("single", 23.0, "on_nut", true);
}

#[test]
fn a_frame_on_the_second_component_is_found_on_a_replacement_of_one() {
    stays_on_end_b("on_nut", 25.0, "taller", false);
}

#[test]
fn a_frame_on_one_component_is_found_on_another_of_the_replacement() {
    stays_on_end_b("on_nut", 25.0, "on_body", true);
}

#[test]
fn other_references_follow_the_frame_to_the_component_that_has_it() {
    let mut rig = Rig::new("6933-others", "single");
    let (old_path, old_end_b) = rig.frame(rig.fitting, "end_b");
    let on_frame = rig.on(rig.fitting, "end_b");
    for (name, x) in [("Clip", 300.0), ("Label", 400.0), ("Block", 500.0)] {
        rig.doc
            .create_component(Some(name), Transform::translation([x, 0.0, 0.0]), true)
            .unwrap();
        part(&mut rig.doc, &[]);
        rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    }
    let a = rig.doc.assembly();
    let block = a
        .occurrences
        .iter()
        .find(|o| a.occurrence_name(o.uid) == "Block:1")
        .unwrap()
        .uid;
    let mut made = Vec::new();
    for command in [
        json!({"cmd": "add_as_built_joint", "kind": "revolute", "a": "Clip:1",
               "b": rig.fitting.to_string(), "origin": on_frame}),
        json!({"cmd": "add_constraint_set",
               "rows": [{"type": "align", "a": {"occurrence": "Label:1", "geometry": "xy"},
                         "b": on_frame}]}),
        json!({"cmd": "add_feature", "def": {"type": "mirror",
               "objects": {"type": "components", "occurrences": [block.to_string()]},
               "plane": old_end_b.to_string(), "plane_occurrence": old_path}}),
    ] {
        let reply = run(&mut rig.doc, command);
        let uid: FeatureUid = reply["uid"].as_str().unwrap().parse().unwrap();
        rig.holds(uid, "before");
        made.push(uid);
    }

    let reply = rig.replace("on_nut");
    assert_eq!(reply["unmatched"], 0, "{reply}");
    let (path, end_b) = rig.frame(rig.fitting, "end_b");
    assert!(path.contains('/'), "{path}");
    for uid in made {
        let rows = reply["references"].as_array().unwrap();
        let on_it: Vec<&Value> = rows
            .iter()
            .filter(|r| r["feature"] == uid.to_string())
            .collect();
        assert_eq!(on_it.len(), 1, "{uid}: {reply}");
        assert_eq!(on_it[0]["matched"], "name", "{reply}");
        // The frame and the path to it, together.
        let asked = json!({"query": "feature", "uid": uid.to_string()}).to_string();
        let answer: Value = serde_json::from_str(&rig.doc.query(&asked).unwrap()).unwrap();
        let written = answer["def"].to_string();
        for text in [&path, &end_b.to_string()] {
            assert!(
                written.contains(&format!("\"{text}\"")),
                "{text}: {written}"
            );
        }
        assert!(!written.contains(&format!("\"{old_end_b}\"")), "{written}");
        rig.holds(uid, "after");
    }
    rig.close();
}

#[test]
fn a_frame_override_holds_the_same_way_on_a_component_placed_turned() {
    let mut rig = Rig::new("6933-override", "single");
    // The frame turned over, in the fitting's coordinates.
    let mut b = rig.on(rig.fitting, "end_b");
    b["frame_override"] = json!({"z_axis": [0, 0, -1]});
    let joint = rig.join(b, json!({}));
    let way = rig
        .doc
        .placement(rig.tube)
        .unwrap()
        .apply_vector([0.0, 0.0, 1.0])[2];
    rig.stands(23.0, way, "before");

    let reply = rig.replace("on_turned_nut");
    assert_eq!(reply["unmatched"], 0, "{reply}");
    rig.holds(joint, "after");
    rig.stands(25.0, way, "after");
    rig.close();
}

#[test]
fn an_offset_from_a_frame_on_another_component_is_marked_and_does_not_refuse() {
    let mut rig = Rig::new("6933-offset", "single");
    let from = json!({"a": rig.on(rig.tube, "end_a"), "b": rig.on(rig.fitting, "end_a")});
    let b = rig.on(rig.fitting, "end_b");
    let joint = rig.join(b, json!({"offset_from": {"offset": from}}));

    let reply = rig.replace("on_nut");
    assert_eq!(reply["unmatched"], 1, "{reply}");
    assert_eq!(row(&reply, joint, "b")["matched"], "name", "{reply}");
    let offset = row(&reply, joint, "offset_from: b");
    assert_eq!(offset["matched"], Value::Null, "{reply}");
    let message = offset["message"].as_str().unwrap();
    assert!(
        message.contains("on another component of the replacement"),
        "{message}"
    );
    // Both on the joint's component, the offset's waiting for new geometry.
    let (path, end_b) = rig.frame(rig.fitting, "end_b");
    assert_eq!(rig.side_b(joint), (path.clone(), GeomRef::Datum(end_b)));
    let FeatureDef::Joint(j) = &rig.doc.feature(joint).unwrap().def else {
        panic!("a joint");
    };
    let reference = &j.offset_from.offset.as_ref().unwrap().b;
    assert_eq!(reference.occurrence.to_string(), path);
    let error = rig
        .doc
        .status(joint)
        .and_then(|s| s.error().map(ToString::to_string))
        .expect("the joint fails");
    assert!(
        error.contains("the offset is measured from is gone"),
        "{error}"
    );
    rig.close();
}
