// SPDX-License-Identifier: MIT
//! Replace Component and the construction planes linked to the origin of a
//! component inside the replaced one (mitcad#7081), with the mock kernel.
//! The link goes to the origin of the replacement's component paired with
//! that one, whether it has bodies or not; without a counterpart the plane
//! is marked and listed, and fails. In This one and in All occurrences, and
//! one undo step brings the old planes back.
//!
//! Old is 200 mm along X with Key placed 5 mm up in it; New has a Key 8 mm
//! up, without a body; Bare has nothing in it. Three planes of the root: 3 mm
//! over the XY plane of Old's Key, at an angle to it about its Y axis, and
//! 3 mm over the XY plane of Old itself.

use serde_json::{Value, json};

use mitcad_model::datum::Datum;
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

/// A component of the root with a box, active, and where it is placed.
fn part(doc: &mut Document<MockKernel>, name: &str, x: f64) -> OccurrenceUid {
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, placed) = doc
        .create_component(Some(name), Transform::translation([x, 0.0, 0.0]), true)
        .unwrap();
    add(
        doc,
        json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10, "width": 10,
               "height": 10, "operation": "new_body"}),
    );
    placed
}

/// A component in the active one, `up` over its origin.
fn inner(doc: &mut Document<MockKernel>, name: &str, up: f64) -> OccurrenceUid {
    let (_, placed) = doc
        .create_component(Some(name), Transform::translation([0.0, 0.0, up]), true)
        .unwrap();
    placed
}

struct Rig {
    doc: Document<MockKernel>,
    old: OccurrenceUid,
    old_key: OccurrenceUid,
    new_key: OccurrenceUid,
    /// Over the origin of Old's Key, and at an angle to it.
    planes: [FeatureUid; 2],
    /// Over Old's own origin.
    own: FeatureUid,
}

fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    part(&mut doc, "New", 0.0);
    let new_key = inner(&mut doc, "Key (1)", 8.0);
    part(&mut doc, "Bare", 0.0);
    let old = part(&mut doc, "Old", 200.0);
    let old_key = inner(&mut doc, "Key", 5.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // Another one, which keeps Old in This one.
    run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": old.to_string(),
               "transform": {"translation": [300.0, 0.0, 0.0]}}),
    );
    let in_key = json!({"source": format!("{old}/{old_key}")});
    let over = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 3},
               "origin_links": {"xy": in_key}}),
    );
    let angle = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "angle", "line": "y", "angle": "30 deg", "plane": "xy"},
               "origin_links": {"xy": in_key, "y": in_key}}),
    );
    let own = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 3},
               "origin_links": {"xy": {"source": old.to_string()}}}),
    );
    Rig {
        doc,
        old,
        old_key,
        new_key,
        planes: [over, angle],
        own,
    }
}

/// A feature's definition as the `feature` query writes it.
fn written(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let asked = json!({"query": "feature", "uid": uid.to_string()}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&asked).unwrap()).unwrap();
    answer["def"].clone()
}

/// How high over the root's XY plane the origin of a plane is.
fn height(doc: &Document<MockKernel>, uid: FeatureUid) -> f64 {
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    match doc.datum(uid) {
        Some(Datum::Plane(plane)) => plane.origin[2],
        other => panic!("{uid} is no plane: {other:?}"),
    }
}

impl Rig {
    fn replace(&mut self, with: &str, all: bool) -> Value {
        let command = json!({"cmd": "replace_component", "occurrence": self.old.to_string(),
                             "all": all, "with": with});
        run(&mut self.doc, command)
    }

    fn definitions(&self) -> [Value; 3] {
        [self.planes[0], self.planes[1], self.own].map(|uid| written(&self.doc, uid))
    }

    fn assert_heights(&self, expected: [f64; 3]) {
        let uids = [self.planes[0], self.planes[1], self.own];
        for (uid, expected) in uids.into_iter().zip(expected) {
            let height = height(&self.doc, uid);
            assert!((height - expected).abs() < 1e-6, "{uid}: {height}");
        }
    }

    fn undone(&mut self, before: &[Value; 3]) {
        run(&mut self.doc, json!({"cmd": "undo"}));
        assert_eq!(self.definitions(), *before);
        self.assert_heights([8.0, 5.0, 3.0]);
    }
}

/// The rows of the answer about the planes: each plane, its slot and how it
/// was matched, and their messages.
fn rows(reply: &Value) -> (Vec<(String, Value)>, Vec<String>) {
    reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            assert_eq!(row["slot"], "definition", "{reply}");
            (
                (
                    row["feature"].as_str().unwrap().to_owned(),
                    row["matched"].clone(),
                ),
                row["message"].as_str().unwrap().to_owned(),
            )
        })
        .unzip()
}

#[test]
fn a_plane_s_link_goes_to_the_origin_of_the_replacement_s_component() {
    for all in [false, true] {
        let mut rig = rig();
        rig.assert_heights([8.0, 5.0, 3.0]);
        let before = rig.definitions();
        let source = format!("{}/{}", rig.old, rig.old_key);
        assert_eq!(before[0]["origin_links"]["xy"]["source"], source);

        let reply = rig.replace("New", all);
        assert_eq!(reply["unmatched"], 0, "{reply}");
        // One row of the plane over the Key, and one for the plane and one
        // for the axis of the other.
        let (matched, messages) = rows(&reply);
        let [over, angle] = rig.planes.map(|uid| uid.to_string());
        let by_name = |uid: &String| (uid.clone(), json!("name"));
        assert_eq!(
            matched,
            [by_name(&over), by_name(&angle), by_name(&angle)],
            "{reply}"
        );
        assert!(
            messages.iter().any(|m| m
                == "its origin plane is that of the replacement's component of the \
                               same name"),
            "{messages:?}"
        );
        assert!(
            messages.iter().any(|m| m.starts_with("its origin axis is")),
            "{messages:?}"
        );

        let source = json!(format!("{}/{}", rig.old, rig.new_key));
        let after = rig.definitions();
        assert_eq!(after[0]["definition"], before[0]["definition"]);
        assert_eq!(after[1]["definition"], before[1]["definition"]);
        for link in [
            &after[0]["origin_links"]["xy"],
            &after[1]["origin_links"]["xy"],
            &after[1]["origin_links"]["y"],
        ] {
            assert_eq!(link["source"], source, "{link}");
        }
        // The replaced component's own origin is the occurrence's.
        assert_eq!(after[2], before[2]);
        rig.assert_heights([11.0, 8.0, 3.0]);

        rig.undone(&before);
    }
}

#[test]
fn a_plane_on_an_origin_without_a_counterpart_is_marked_and_listed() {
    for all in [false, true] {
        let mut rig = rig();
        let before = rig.definitions();

        let reply = rig.replace("Bare", all);
        assert_eq!(reply["unmatched"], 3, "{reply}");
        let (matched, messages) = rows(&reply);
        assert!(matched.iter().all(|(_, how)| how.is_null()), "{reply}");
        assert!(
            messages
                .iter()
                .all(|m| m.starts_with("its origin ") && m.contains("marked as broken")),
            "{messages:?}"
        );
        let after = rig.definitions();
        for (def, fields) in [
            (&after[0], vec![("plane", "face")]),
            (&after[1], vec![("line", "edge"), ("plane", "face")]),
        ] {
            // Its link is the marked geometry's body's now.
            assert!(def["origin_links"].is_null(), "{def}");
            for (field, kind) in fields {
                let marked = &def["definition"][field];
                let name = marked[kind].as_str().expect("marked geometry");
                assert!(name.contains(":replaced"), "{name}");
                let body = marked["body"].as_str().expect("its body");
                assert_eq!(def["links"][body]["source"], rig.old.to_string(), "{def}");
            }
        }
        assert_eq!(after[2], before[2]);

        // Saved and opened again, the marks are read as they are.
        let mut opened = Document::from_json(&rig.doc.to_json(), MockKernel::default()).unwrap();
        opened.recompute();
        for doc in [&rig.doc, &opened] {
            for (uid, def) in rig.planes.iter().zip(&after) {
                assert_eq!(written(doc, *uid), *def);
                let status = doc.status(*uid);
                assert!(
                    matches!(status, Some(FeatureStatus::Failed(_))),
                    "{uid}: {status:?}"
                );
            }
        }

        rig.undone(&before);
    }
}
