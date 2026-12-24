// SPDX-License-Identifier: MIT
//! Mount Component puts a component held by its `shaft` mount frame on a
//! hole's mount frame (mitcad#6398), with the mock kernel: by the frame's
//! joint origin and by its name, the axes met, the shaft's start at the
//! hole's face, Depth further in, and the mount following the hole's
//! component; a frame that is no hole's is refused in words.
//!
//! Pin: a cylinder Ø8 x 50 along its z, its frame `outside` at its first
//! end (z = 0), z to the tip. Block: a box 30 x 30 x 20 placed at (0, 200,
//! 0) turned so that its z is the world's x, its hole frame `bore` in its
//! top (world x = 20), its face frame `base` in its bottom.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::{FeatureDef, GeomRef};
use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::*;

struct Setup {
    doc: Document<MockKernel>,
    pin: String,
    block: String,
    bore: Value,
    base: Value,
}

fn run(doc: &mut Document<MockKernel>, fields: Value) -> Value {
    let text = fields.to_string();
    command(doc, fields).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn setup() -> Setup {
    let mut doc = design();
    let root = doc.active_component().to_string();
    let mut component = |name: &str, transform: Value, features: &[Value]| {
        run(
            &mut doc,
            json!({"cmd": "create_component", "name": name, "transform": transform}),
        );
        let made = doc.active_component();
        let added: Vec<Value> = features
            .iter()
            .map(|def| run(&mut doc, json!({"cmd": "add_feature", "def": def}))["uid"].clone())
            .collect();
        run(
            &mut doc,
            json!({"cmd": "activate_component", "component": root}),
        );
        let occurrence = doc.assembly().occurrences_of(made).next().unwrap().uid;
        (made.to_string(), occurrence.to_string(), added)
    };
    let (pin, _, _) = component(
        "Pin",
        json!([[1, 0, 0, 100], [0, 1, 0, 0], [0, 0, 1, 0]]),
        &[
            json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 8,
                   "height": 50, "operation": "new_body"}),
            json!({"type": "joint_origin", "geometry": "xy",
                   "mount": {"name": "outside", "kind": "shaft", "diameter": 8}}),
        ],
    );
    let (_, block, added) = component(
        "Block",
        json!([[0, 0, 1, 0], [0, 1, 0, 200], [-1, 0, 0, 0]]),
        &[
            json!({"type": "box", "plane": "xy", "corner": [-15, -15], "length": 30,
                   "width": 30, "height": 20, "operation": "new_body"}),
            json!({"type": "joint_origin",
                   "geometry": {"origin": [0, 0, 20], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
                   "mount": {"name": "bore", "kind": "hole", "diameter": 8.1}}),
            json!({"type": "joint_origin", "geometry": "xy", "flip": true,
                   "mount": {"name": "base", "kind": "face"}}),
        ],
    );
    Setup {
        doc,
        pin,
        block,
        bore: added[1].clone(),
        base: added[2].clone(),
    }
}

impl Setup {
    fn mount(&mut self, hole: Value, more: Value) -> Result<Value, String> {
        let mut fields = json!({"cmd": "build_mount_shaft", "component": self.pin, "hole": hole});
        for (key, value) in more.as_object().unwrap() {
            fields[key] = value.clone();
        }
        command(&mut self.doc, fields)
    }

    /// Where the pin's start and its point 50 mm along are in the design.
    fn ends(&self) -> [[f64; 3]; 2] {
        let component = self.pin.parse().unwrap();
        let occurrence = self
            .doc
            .assembly()
            .occurrences_of(component)
            .next()
            .unwrap()
            .uid;
        let at = placed(&self.doc, occurrence);
        [0.0, 50.0].map(|z| at.apply_point([0.0, 0.0, z]))
    }

    fn check(&self, want: [[f64; 3]; 2]) {
        let have = self.ends();
        for (a, b) in have.iter().zip(want) {
            assert!(
                (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6),
                "{have:?}, not {want:?}"
            );
        }
    }
}

#[test]
fn a_pin_is_mounted_on_a_hole_frame_and_follows_it() {
    let mut s = setup();
    let hole = json!({"occurrence": s.block, "geometry": s.bore});
    let mounted = s.mount(hole, json!({})).unwrap();
    all_ok(&s.doc);
    // Into the block from its face, the fit within the clearance.
    assert_eq!(mounted["warnings"], json!([]), "{mounted}");
    s.check([[20.0, 200.0, 0.0], [-30.0, 200.0, 0.0]]);
    // The joint is on both frames.
    let uid: FeatureUid = mounted["joint"].as_str().unwrap().parse().unwrap();
    let FeatureDef::Joint(joint) = &s.doc.feature(uid).unwrap().def else {
        panic!("a joint");
    };
    assert!(matches!(joint.a.geometry, GeomRef::Datum(_)));
    assert_eq!(json!(joint.b.geometry), s.bore);
    // The hole's component moved.
    let block = s.block.clone();
    run(
        &mut s.doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": block,
               "transform": [[1, 0, 0, 5], [0, 1, 0, 6], [0, 0, 1, 7]]}),
    );
    s.check([[5.0, 6.0, 27.0], [5.0, 6.0, -23.0]]);
    // The mount edited: 4 mm further in, its hole kept.
    let edited = s.mount_again(json!({"depth": 4}));
    assert_eq!(edited["joint"], mounted["joint"], "{edited}");
    s.check([[5.0, 6.0, 23.0], [5.0, 6.0, -27.0]]);
}

#[test]
fn the_hole_frame_is_named_and_another_frame_is_refused() {
    let mut s = setup();
    let block = s.block.clone();
    s.mount(json!({"occurrence": block, "frame": "bore"}), json!({}))
        .unwrap();
    s.check([[20.0, 200.0, 0.0], [-30.0, 200.0, 0.0]]);
    // The record keeps the frame's joint origin.
    let mounts = query(&s.doc, json!({"query": "build_mounts"}));
    let kept = &mounts["mounts"][0]["mount"]["hole"];
    assert_eq!(kept["geometry"], s.bore, "{mounts}");
    assert_eq!(kept["frame"], Value::Null, "{mounts}");

    let mut s = setup();
    let base = s.base.clone();
    for (hole, expected) in [
        (
            json!({"occurrence": block, "geometry": base}),
            "a shaft goes into a hole",
        ),
        (
            json!({"occurrence": block, "frame": "eye"}),
            "Block has no mount frame eye",
        ),
        (
            json!({"occurrence": block}),
            "a mount frame named by `frame`: give one of them",
        ),
    ] {
        let error = s.mount(hole, json!({})).unwrap_err();
        assert!(error.contains(expected), "{error}");
    }
}

impl Setup {
    fn mount_again(&mut self, more: Value) -> Value {
        let mut fields = json!({"cmd": "build_mount_shaft", "component": self.pin});
        for (key, value) in more.as_object().unwrap() {
            fields[key] = value.clone();
        }
        run(&mut self.doc, fields)
    }
}
