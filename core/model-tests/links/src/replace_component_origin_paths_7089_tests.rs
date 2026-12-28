// SPDX-License-Identifier: MIT
//! Replace Component and the features that read an origin plane or axis of
//! a component inside the replaced one through an occurrence path or a link
//! beside their field (mitcad#7089), with the mock kernel: a Circular
//! Pattern and a Mirror of components, a move and a sketch of the root. The
//! path goes to the replacement's component paired with that one, whether it
//! has bodies or not; without a counterpart the feature is marked and
//! listed, and fails. In This one and in All occurrences, and one undo step
//! brings the old state back.
//!
//! Old, 100 mm along X, has a Key 10 mm along X and 5 mm up and a Rail at
//! its origin; New has the Key 30 mm along X and 8 mm up and the Rail a
//! quarter turned about Z, both without bodies; Bare has nothing in it.

use std::f64::consts::{FRAC_PI_2, TAU};

use serde_json::{Value, json};

use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(reply) => serde_json::from_str(&reply).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> FeatureUid {
    let made = run(doc, json!({"cmd": "add_feature", "def": def}));
    made["uid"].as_str().unwrap().parse().unwrap()
}

/// A component of the root `x` along X with a 10 mm cube.
fn cube(doc: &mut Document<MockKernel>, name: &str, x: f64) -> (ComponentUid, OccurrenceUid) {
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let placed = doc
        .create_component(Some(name), Transform::translation([x, 0.0, 0.0]), true)
        .unwrap();
    add(
        doc,
        json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10, "width": 10,
               "height": 10, "operation": "new_body"}),
    );
    placed
}

/// An empty component in `parent`.
fn inner(
    doc: &mut Document<MockKernel>,
    parent: ComponentUid,
    name: &str,
    at: Transform,
) -> OccurrenceUid {
    doc.activate_component(parent).unwrap();
    doc.create_component(Some(name), at, true).unwrap().1
}

struct Rig {
    doc: Document<MockKernel>,
    old: OccurrenceUid,
    old_key: OccurrenceUid,
    old_rail: OccurrenceUid,
    new_key: OccurrenceUid,
    new_rail: OccurrenceUid,
    /// What the pattern, the mirror and the move place, at the origin.
    parts: [ComponentUid; 3],
    slide: OccurrenceUid,
    pattern: FeatureUid,
    mirror: FeatureUid,
    moved: FeatureUid,
    sketch: FeatureUid,
}

fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let quarter = Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap();
    let (new, _) = cube(&mut doc, "New", 0.0);
    let new_key = inner(
        &mut doc,
        new,
        "Key (1)",
        Transform::translation([30.0, 0.0, 8.0]),
    );
    let new_rail = inner(&mut doc, new, "Rail (1)", quarter);
    cube(&mut doc, "Bare", 0.0);
    let (old_component, old) = cube(&mut doc, "Old", 100.0);
    let old_key = inner(
        &mut doc,
        old_component,
        "Key",
        Transform::translation([10.0, 0.0, 5.0]),
    );
    let old_rail = inner(&mut doc, old_component, "Rail", Transform::IDENTITY);
    let [turned, mirrored, slid] =
        ["Turned", "Mirrored", "Slid"].map(|name| cube(&mut doc, name, 0.0));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // Another one, which keeps Old in This one.
    run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": old.to_string(),
               "transform": {"translation": [300.0, 0.0, 0.0]}}),
    );
    let key = format!("{old}/{old_key}");
    let rail = format!("{old}/{old_rail}");
    let objects =
        |source: OccurrenceUid| json!({"type": "components", "occurrences": [source.to_string()]});
    let pattern = add(
        &mut doc,
        json!({"type": "circular_pattern", "objects": objects(turned.1), "axis": "z",
               "axis_occurrence": key, "quantity": 2, "angle": TAU}),
    );
    let mirror = add(
        &mut doc,
        json!({"type": "mirror", "objects": objects(mirrored.1), "plane": "yz",
               "plane_occurrence": key}),
    );
    let moved = add(
        &mut doc,
        json!({"type": "move_occurrence", "occurrences": [slid.1.to_string()],
               "transform": {"type": "translate_along", "axis": "x", "axis_occurrence": rail,
                             "distance": 7}}),
    );
    let sketch = add(
        &mut doc,
        json!({"type": "sketch", "plane": "xy", "plane_link": {"source": key}}),
    );
    Rig {
        doc,
        old,
        old_key,
        old_rail,
        new_key,
        new_rail,
        parts: [turned.0, mirrored.0, slid.0],
        slide: slid.1,
        pattern,
        mirror,
        moved,
        sketch,
    }
}

/// A feature's definition as the `feature` query writes it.
fn written(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let asked = json!({"query": "feature", "uid": uid.to_string()}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&asked).unwrap()).unwrap();
    answer["def"].clone()
}

/// Where the instances of `part` are is where `wanted` says.
fn assert_places(doc: &Document<MockKernel>, part: ComponentUid, wanted: &[[f64; 3]], what: &str) {
    let found: Vec<[f64; 3]> = doc
        .instances()
        .into_iter()
        .filter(|i| i.component == part)
        .map(|i| i.transform.translation)
        .collect();
    let near = |a: &[f64; 3], b: &[f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
    assert!(
        found.len() == wanted.len() && wanted.iter().all(|w| found.iter().any(|f| near(f, w))),
        "{what}: {found:?}, expected {wanted:?}"
    );
}

fn assert_failed(doc: &Document<MockKernel>, uid: FeatureUid) {
    let status = doc.status(uid);
    assert!(
        matches!(status, Some(FeatureStatus::Failed(_))),
        "{uid}: {status:?}"
    );
}

/// The answer's rows: each feature, its slot, how it was matched and the
/// message.
fn rows(reply: &Value) -> Vec<(String, String, Value, String)> {
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                text(&row["feature"]),
                text(&row["slot"]),
                row["matched"].clone(),
                text(&row["message"]),
            )
        })
        .collect()
}

impl Rig {
    fn features(&self) -> [FeatureUid; 4] {
        [self.pattern, self.mirror, self.moved, self.sketch]
    }

    fn definitions(&self) -> [Value; 4] {
        self.features().map(|uid| written(&self.doc, uid))
    }

    fn replace(&mut self, with: &str, all: bool) -> Value {
        let command = json!({"cmd": "replace_component", "occurrence": self.old.to_string(),
                             "all": all, "with": with});
        run(&mut self.doc, command)
    }

    /// The copies about and across x = `key`, the slide's place and how high
    /// the sketch lies.
    fn assert_built(&self, key: f64, slide: [f64; 3], height: f64) {
        for uid in self.features() {
            assert_eq!(self.doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
        }
        let [turned, mirrored, slid] = self.parts;
        let about = [2.0 * key, 0.0, 0.0];
        assert_places(&self.doc, turned, &[[0.0; 3], about], "the pattern");
        // Turned half a turn, the cube fills the box its image fills.
        let across = [2.0 * key, 10.0, 0.0];
        assert_places(&self.doc, mirrored, &[[0.0; 3], across], "the mirror");
        assert_places(&self.doc, slid, &[slide], "the move");
        let output = self.doc.sketch_output(self.sketch).expect("its frame");
        let origin = output.frame.origin;
        assert!((origin[0] - key).abs() < 1e-6, "{origin:?}");
        assert!((origin[2] - height).abs() < 1e-6, "{origin:?}");
    }

    fn assert_old(&self) {
        self.assert_built(110.0, [7.0, 0.0, 0.0], 5.0);
    }

    fn undone(&mut self, before: &[Value; 4]) {
        run(&mut self.doc, json!({"cmd": "undo"}));
        assert_eq!(self.definitions(), *before);
        self.assert_old();
    }
}

#[test]
fn they_go_to_the_origin_of_the_replacement_s_component() {
    for all in [false, true] {
        let mut rig = rig();
        rig.assert_old();
        let before = rig.definitions();

        let reply = rig.replace("New", all);
        assert_eq!(reply["unmatched"], 0, "{reply}");
        let expected: Vec<(String, String, Value, String)> = [
            (rig.pattern, "axis", "axis"),
            (rig.mirror, "plane", "plane"),
            (rig.moved, "transform", "axis"),
            (rig.sketch, "plane", "plane"),
        ]
        .into_iter()
        .map(|(uid, slot, word)| {
            let message = format!(
                "its origin {word} is that of the replacement's component of the same name"
            );
            (uid.to_string(), slot.to_owned(), json!("name"), message)
        })
        .collect();
        assert_eq!(rows(&reply), expected);

        // Only their paths changed.
        let (key, rail) = (
            json!(format!("{}/{}", rig.old, rig.new_key)),
            json!(format!("{}/{}", rig.old, rig.new_rail)),
        );
        let mut wanted = before.clone();
        wanted[0]["axis_occurrence"] = key.clone();
        wanted[1]["plane_occurrence"] = key.clone();
        wanted[2]["transform"]["axis_occurrence"] = rail;
        wanted[3]["plane_link"]["source"] = key;
        assert_eq!(rig.definitions(), wanted);
        // About and across x = 130, along Y with the turned Rail, 8 mm up.
        rig.assert_built(130.0, [0.0, 7.0, 0.0], 8.0);

        rig.undone(&before);
    }
}

#[test]
fn without_a_counterpart_they_are_marked_and_listed() {
    for all in [false, true] {
        let mut rig = rig();
        let before = rig.definitions();

        let reply = rig.replace("Bare", all);
        assert_eq!(reply["unmatched"], 4, "{reply}");
        let rows = rows(&reply);
        let listed: Vec<(String, &str)> = rows
            .iter()
            .map(|(uid, slot, _, _)| (uid.clone(), slot.as_str()))
            .collect();
        let slots = ["axis", "plane", "transform", "plane"];
        let expected: Vec<(String, &str)> = rig
            .features()
            .iter()
            .map(ToString::to_string)
            .zip(slots)
            .collect();
        assert_eq!(listed, expected, "{reply}");
        for (_, _, matched, message) in &rows {
            assert!(matched.is_null(), "{reply}");
            assert!(
                message.starts_with("its origin ") && message.contains("marked as broken"),
                "{message}"
            );
        }

        // None is read from Bare's own origin.
        let after = rig.definitions();
        let old = json!(rig.old.to_string());
        for (pick, kind, path) in [
            (&after[0]["axis"], "edge", &after[0]["axis_occurrence"]),
            (&after[1]["plane"], "face", &after[1]["plane_occurrence"]),
            (
                &after[2]["transform"]["axis"],
                "edge",
                &after[2]["transform"]["axis_occurrence"],
            ),
            (
                &after[3]["plane"],
                "face",
                &after[3]["plane_link"]["source"],
            ),
        ] {
            let name = pick[kind].as_str().unwrap_or_else(|| panic!("{pick}"));
            assert!(name.contains(":replaced"), "{pick}");
            assert_eq!(*path, old, "{pick}");
        }

        // Saved and opened again, the marks are read as they are.
        let mut opened = Document::from_json(&rig.doc.to_json(), MockKernel::default()).unwrap();
        opened.recompute();
        for doc in [&rig.doc, &opened] {
            for (uid, def) in rig.features().into_iter().zip(&after) {
                assert_failed(doc, uid);
                assert_eq!(written(doc, uid), *def);
            }
            for part in rig.parts {
                assert_places(doc, part, &[[0.0; 3]], "nothing is placed by a mark");
            }
        }

        rig.undone(&before);
    }
}

/// A move of the slide from the frame `from` of the Rail onto the Key's XY
/// plane.
fn move_onto_key(rig: &mut Rig, from: Value) {
    let def = json!({"type": "move_occurrence", "occurrences": [rig.slide.to_string()],
        "transform": {"type": "frame_to_frame", "from": from,
            "to": {"coordinate_system": "xy",
                   "coordinate_system_occurrence": format!("{}/{}", rig.old, rig.old_key)}}});
    run(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": rig.moved.to_string(), "def": def}),
    );
}

/// How the references of the slide's move were matched.
fn matched_of_move(rig: &Rig, reply: &Value) -> Vec<Value> {
    rows(reply)
        .into_iter()
        .filter(|(uid, ..)| *uid == rig.moved.to_string())
        .map(|(_, _, matched, _)| matched)
        .collect()
}

/// The Rail's frame by its origin and two axes, which are marked alike, and
/// picked whole, of the same name as the Key's: each origin has its row.
#[test]
fn a_move_between_the_frames_of_two_components_goes_with_both_or_is_marked() {
    for (axes, count) in [(true, 4), (false, 2)] {
        let from = |rig: &Rig| {
            let rail = format!("{}/{}", rig.old, rig.old_rail);
            if axes {
                json!({"origin": "origin", "origin_occurrence": rail,
                       "z_axis": "z", "z_axis_occurrence": rail,
                       "x_axis": "x", "x_axis_occurrence": rail})
            } else {
                json!({"coordinate_system": "xy", "coordinate_system_occurrence": rail})
            }
        };
        // From (100, 0, 0) onto (110, 0, 5).
        let mut found = rig();
        let frame = from(&found);
        move_onto_key(&mut found, frame);
        let slid = found.parts[2];
        assert_places(&found.doc, slid, &[[10.0, 0.0, 5.0]], "Old");
        // The Rail's X along Y: 100 mm behind it is 100 mm along its Y, from
        // the Key at (130, 0, 8).
        let reply = found.replace("New", true);
        let matched = matched_of_move(&found, &reply);
        assert_eq!(matched, vec![json!("name"); count], "{reply}");
        assert_places(&found.doc, slid, &[[130.0, 100.0, 8.0]], "New");

        let mut lost = rig();
        let frame = from(&lost);
        move_onto_key(&mut lost, frame);
        let reply = lost.replace("Bare", true);
        let matched = matched_of_move(&lost, &reply);
        assert_eq!(matched, vec![Value::Null; count], "{reply}");
        assert_failed(&lost.doc, lost.moved);
        assert_places(&lost.doc, lost.parts[2], &[[0.0; 3]], "Bare");
    }
}
