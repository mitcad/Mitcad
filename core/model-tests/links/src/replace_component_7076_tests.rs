// SPDX-License-Identifier: MIT
//! Replace Component and the plane of a planar sketch turned into a 3D
//! sketch (mitcad#7076), with the mock kernel. Such a sketch keeps the plane
//! it was drawn on, on a face or a construction plane of another component,
//! with the link it is seen through. The component replaced, that plane goes
//! where the plane of a planar sketch beside it goes: to the replacement's,
//! or marked where the replacement has none, in This one and in All
//! occurrences, and one undo step brings the old one back.
//!
//! Old is a 10 mm cube with a plane 20 mm up, 200 mm along X; New is a box
//! 12 mm high with a plane 25 mm up, Bare a sphere.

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

/// Adds a feature or a sketch by `command`; its uid.
fn made(doc: &mut Document<MockKernel>, command: Value) -> FeatureUid {
    run(doc, command)["uid"].as_str().unwrap().parse().unwrap()
}

/// A component of the root with a box `height` high and a plane `plane` up;
/// its occurrence and the two features.
fn part(
    doc: &mut Document<MockKernel>,
    name: &str,
    x: f64,
    (height, plane): (f64, f64),
) -> (OccurrenceUid, [FeatureUid; 2]) {
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, placed) = doc
        .create_component(Some(name), Transform::translation([x, 0.0, 0.0]), true)
        .unwrap();
    let block = made(
        doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": "xy", "corner": [0, 0], "length": 10, "width": 10,
            "height": height, "operation": "new_body"}}),
    );
    let plane = made(
        doc,
        json!({"cmd": "add_feature", "def": {
            "type": "construction_plane",
            "definition": {"type": "offset", "plane": "xy", "distance": plane}}}),
    );
    (placed, [block, plane])
}

/// A planar sketch of the root and one like it turned into a 3D sketch.
#[derive(Clone, Copy)]
struct Pair {
    planar: FeatureUid,
    spatial: FeatureUid,
}

struct Rig {
    doc: Document<MockKernel>,
    old: OccurrenceUid,
    /// New's box and plane.
    new: [FeatureUid; 2],
    /// On the top of Old's box, and on its plane.
    pairs: [Pair; 2],
}

fn rig() -> Rig {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.box_face_outlines.set(true);
    let mut doc = Document::new(kernel);
    let (_, new) = part(&mut doc, "New", 0.0, (12.0, 25.0));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("Bare"), Transform::IDENTITY, true)
        .unwrap();
    made(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "sphere", "plane": {"type": "origin", "plane": "xy"}, "diameter": 10,
            "operation": "new_body"}}),
    );
    let (old, [block, plane]) = part(&mut doc, "Old", 200.0, (10.0, 20.0));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // Another one, which keeps Old in This one.
    run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": old.to_string(),
               "transform": {"translation": [300.0, 0.0, 0.0]}}),
    );
    let top = json!({"face": format!("{block}:top"), "body": format!("{block}.b0")});
    let pairs = [top, json!(plane.to_string())].map(|on| {
        let [planar, spatial] = [(); 2].map(|()| {
            let sketch = made(
                &mut doc,
                json!({"cmd": "sketch.create", "plane": on, "occurrence": old.to_string()}),
            );
            run(
                &mut doc,
                json!({"cmd": "sketch.add_line", "sketch": sketch.to_string(),
                       "start": [1, 1], "end": [5, 1]}),
            );
            sketch
        });
        run(
            &mut doc,
            json!({"cmd": "sketch3d.convert", "sketch": spatial.to_string()}),
        );
        Pair { planar, spatial }
    });
    Rig {
        doc,
        old,
        new,
        pairs,
    }
}

/// A feature's definition as the `feature` query writes it.
fn written(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let asked = json!({"query": "feature", "uid": uid.to_string()}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&asked).unwrap()).unwrap();
    answer["def"].clone()
}

/// The planes of a pair, which are the same and seen through `old`.
fn plane_of(doc: &Document<MockKernel>, pair: Pair, old: OccurrenceUid) -> Value {
    let (planar, spatial) = (written(doc, pair.planar), written(doc, pair.spatial));
    assert_eq!(spatial["type"], "spatial_sketch");
    assert_eq!(spatial["support"], planar["plane"], "{spatial}");
    let link = &spatial["planar"]["plane_link"];
    assert_eq!(link["source"], old.to_string(), "{spatial}");
    assert_eq!(*link, planar["plane_link"], "{spatial}");
    planar["plane"].clone()
}

/// How high above the root's XY plane both sketches of a pair lie.
fn height_of(doc: &Document<MockKernel>, pair: Pair) -> f64 {
    for uid in [pair.planar, pair.spatial] {
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    }
    let planar = doc.sketch_output(pair.planar).expect("its frame").frame;
    let output = doc.spatial_sketch(pair.spatial).expect("its result");
    let spatial = output.frame.expect("its frame");
    for (a, b) in [
        (planar.origin, spatial.origin),
        (planar.x_axis, spatial.x_axis),
        (planar.y_axis, spatial.y_axis),
    ] {
        assert!(
            a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6),
            "{planar:?} and {spatial:?}"
        );
    }
    planar.origin[2]
}

fn assert_failed(doc: &Document<MockKernel>, pair: Pair) {
    for uid in [pair.planar, pair.spatial] {
        let status = doc.status(uid);
        assert!(
            matches!(status, Some(FeatureStatus::Failed(_))),
            "{uid}: {status:?}"
        );
    }
}

/// The one row of the answer about the sketch `uid`, of its field `slot`.
fn row(reply: &Value, uid: FeatureUid, slot: &str) -> Value {
    let rows: Vec<&Value> = reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["feature"] == uid.to_string())
        .collect();
    assert_eq!(rows.len(), 1, "{uid}: {reply}");
    assert_eq!(rows[0]["slot"], slot, "{reply}");
    rows[0].clone()
}

impl Rig {
    fn replace(&mut self, with: &str, all: bool) -> Value {
        let command = json!({"cmd": "replace_component", "occurrence": self.old.to_string(),
                             "all": all, "with": with});
        run(&mut self.doc, command)
    }

    fn definitions(&self) -> Vec<Value> {
        self.pairs
            .iter()
            .flat_map(|pair| [pair.planar, pair.spatial])
            .map(|uid| written(&self.doc, uid))
            .collect()
    }

    fn undone(&mut self, before: &[Value]) {
        run(&mut self.doc, json!({"cmd": "undo"}));
        assert_eq!(self.definitions(), before);
        let heights = self.pairs.map(|pair| height_of(&self.doc, pair));
        assert!(near(heights, [10.0, 20.0]), "{heights:?}");
    }
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6)
}

#[test]
fn a_converted_sketch_s_plane_goes_to_the_replacement_s_as_a_planar_sketch_s_does() {
    for all in [false, true] {
        let mut rig = rig();
        let before = rig.definitions();
        let heights = rig.pairs.map(|pair| height_of(&rig.doc, pair));
        assert!(near(heights, [10.0, 20.0]), "{heights:?}");

        let reply = rig.replace("New", all);
        assert_eq!(reply["unmatched"], 0, "{reply}");
        for pair in rig.pairs {
            for (uid, slot) in [(pair.planar, "plane"), (pair.spatial, "support")] {
                assert_eq!(row(&reply, uid, slot)["matched"], "name", "{reply}");
            }
        }
        let [block, plane] = rig.new;
        let top = plane_of(&rig.doc, rig.pairs[0], rig.old);
        assert_eq!(top["face"], format!("{block}:top"));
        assert_eq!(top["body"], format!("{block}.b0"));
        let on_plane = plane_of(&rig.doc, rig.pairs[1], rig.old);
        assert_eq!(on_plane, plane.to_string());
        let heights = rig.pairs.map(|pair| height_of(&rig.doc, pair));
        assert!(near(heights, [12.0, 25.0]), "{heights:?}");

        rig.undone(&before);
    }
}

#[test]
fn a_converted_sketch_s_plane_without_a_counterpart_is_marked_as_a_planar_sketch_s_is() {
    for all in [false, true] {
        let mut rig = rig();
        let before = rig.definitions();

        let reply = rig.replace("Bare", all);
        assert_eq!(reply["unmatched"], 4, "{reply}");
        for pair in rig.pairs {
            for (uid, slot) in [(pair.planar, "plane"), (pair.spatial, "support")] {
                let row = row(&reply, uid, slot);
                assert_eq!(row["matched"], Value::Null, "{reply}");
                let message = row["message"].as_str().unwrap();
                assert!(message.contains("marked as broken"), "{message}");
            }
            let marked = plane_of(&rig.doc, pair, rig.old);
            let face = marked["face"].as_str().expect("a face");
            assert!(face.contains(":replaced"), "{face}");
            assert_failed(&rig.doc, pair);
        }

        // Saved and opened again, the marks are read as they are.
        let mut opened = Document::from_json(&rig.doc.to_json(), MockKernel::default()).unwrap();
        opened.recompute();
        for pair in rig.pairs {
            assert_eq!(
                plane_of(&opened, pair, rig.old),
                plane_of(&rig.doc, pair, rig.old)
            );
            assert_failed(&opened, pair);
        }

        rig.undone(&before);
    }
}
