// SPDX-License-Identifier: MIT
//! A Combine that succeeds but leaves the solid geometry as it was says so
//! (mitcad#2810, GitHub mitcad/Mitcad#665), with the mock kernel: a join
//! of bodies that do not touch gathers them as separate solids in one
//! body; a cut that removes no material and an intersection whose target
//! lies wholly inside the tools leave the target unchanged, with Keep
//! Tools on and off. The notice is a remark (information in the result of
//! `add_feature` and `edit_feature`, nothing on a recompute or in the
//! timeline); the results and Keep Tools are as before.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::combine::{
    CUT_UNCHANGED, CUT_UNCHANGED_TOOLS_GONE, INTERSECT_WHOLE, INTERSECT_WHOLE_TOOLS_GONE,
    JOINED_APART,
};
use mitcad_model::ids::FeatureUid;
use mitcad_model::notice::NoticePlace;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn cube(corner: [f64; 2], size: f64) -> Value {
    json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": corner,
           "length": size, "width": size, "height": size, "operation": "new_body"})
}

/// A document with a body of each cube (`F1.b0`, `F2.b0`, … in order).
fn cubes(kernel: MockKernel, cubes: &[([f64; 2], f64)]) -> Document<MockKernel> {
    let mut doc = Document::new(kernel);
    for (corner, size) in cubes {
        doc.add_feature(&def(cube(*corner, *size)), None).unwrap();
    }
    doc
}

fn combine(target: &str, tools: &[&str], operation: &str, keep_tools: bool) -> Value {
    json!({"type": "combine", "target": target, "tools": tools,
           "operation": operation, "keep_tools": keep_tools})
}

/// Adds the feature through the JSON api: its uid and the command's result.
fn add(doc: &mut Document<MockKernel>, value: Value) -> (FeatureUid, Value) {
    let reply = command(doc, json!({"cmd": "add_feature", "def": value}));
    let uid = reply["uid"].as_str().expect("uid").parse().unwrap();
    (uid, reply)
}

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn remarks(doc: &Document<MockKernel>, uid: FeatureUid) -> Vec<String> {
    doc.remarks(uid).iter().map(|(m, _)| m.clone()).collect()
}

fn uids(doc: &Document<MockKernel>) -> Vec<String> {
    doc.bodies().iter().map(|b| b.uid.to_string()).collect()
}

/// The notice is information in the command's result, the feature built
/// without a warning, and neither a recompute nor the timeline repeats it.
fn assert_told_once(doc: &mut Document<MockKernel>, uid: FeatureUid, reply: &Value, message: &str) {
    assert_eq!(reply["remarks"], json!([message]), "{reply}");
    let notices = reply["notices"].as_array().expect("notices");
    assert!(
        notices
            .iter()
            .any(|n| n["level"] == "info" && n["message"] == message),
        "{reply}"
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
    let again = command(doc, json!({"cmd": "recompute", "all": true}));
    assert!(!again.to_string().contains(message), "{again}");
    let timeline: Value =
        serde_json::from_str(&doc.query(r#"{"query": "timeline"}"#).unwrap()).unwrap();
    let feature = timeline["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid.to_string())
        .expect("the combine in the timeline")
        .clone();
    assert_eq!(feature["status"], "ok", "{feature}");
    assert_eq!(feature["level"], Value::Null, "{feature}");
}

#[test]
fn a_join_of_bodies_apart_says_they_are_separate_solids_in_one_body() {
    let counting = || {
        let kernel = MockKernel::default();
        kernel.counts_solids.set(true);
        kernel
    };
    // Two cubes 10 mm apart: one body of two solids, as before, and said.
    for keep in [false, true] {
        let mut doc = cubes(counting(), &[([0.0, 0.0], 10.0), ([20.0, 0.0], 10.0)]);
        let (uid, reply) = add(&mut doc, combine("F1.b0", &["F2.b0"], "join", keep));
        assert_told_once(&mut doc, uid, &reply, JOINED_APART);
        let joined = doc.body_shape("F1.b0".parse().unwrap()).unwrap();
        assert!(joined.history.starts_with("unite("), "{}", joined.history);
        let expected: &[&str] = if keep {
            &["F1.b0", "F2.b0"]
        } else {
            &["F1.b0"]
        };
        assert_eq!(uids(&doc), expected);
    }

    // Overlapping cubes, cubes that touch at a face, a tool inside the
    // target and a mixed join that fuses two of three bodies: no notice.
    for (bodies, tools) in [
        (vec![([0.0, 0.0], 10.0), ([5.0, 0.0], 10.0)], vec!["F2.b0"]),
        (vec![([0.0, 0.0], 10.0), ([10.0, 0.0], 10.0)], vec!["F2.b0"]),
        (vec![([0.0, 0.0], 10.0), ([2.0, 2.0], 2.0)], vec!["F2.b0"]),
        (
            vec![([0.0, 0.0], 10.0), ([5.0, 0.0], 10.0), ([30.0, 0.0], 10.0)],
            vec!["F2.b0", "F3.b0"],
        ),
    ] {
        let mut doc = cubes(counting(), &bodies);
        let (uid, reply) = add(&mut doc, combine("F1.b0", &tools, "join", false));
        assert!(remarks(&doc, uid).is_empty(), "{bodies:?}: {reply}");
        assert!(reply.get("remarks").is_none(), "{reply}");
    }

    // An equal volume alone proves nothing: the tool inside the target
    // measures as the target (the mock measures the bounds), but the union
    // is one solid.
    let kernel = counting();
    kernel.measures.set(true);
    let mut doc = cubes(kernel, &[([0.0, 0.0], 10.0), ([2.0, 2.0], 2.0)]);
    let (uid, _) = add(&mut doc, combine("F1.b0", &["F2.b0"], "join", false));
    assert!(remarks(&doc, uid).is_empty());

    // A kernel that cannot count solids says nothing.
    let mut doc = cubes(
        MockKernel::default(),
        &[([0.0, 0.0], 10.0), ([20.0, 0.0], 10.0)],
    );
    let (uid, _) = add(&mut doc, combine("F1.b0", &["F2.b0"], "join", false));
    assert!(remarks(&doc, uid).is_empty());
}

#[test]
fn a_cut_that_removes_no_material_says_the_target_is_unchanged() {
    // A cut touches only a target whose bounds overlap the tool's by
    // volume (a tool beside the target, or one touching its face only).
    let bounded = || {
        let kernel = MockKernel::default();
        kernel.cuts_by_bounds.set(true);
        kernel
    };
    for (keep, message) in [(true, CUT_UNCHANGED), (false, CUT_UNCHANGED_TOOLS_GONE)] {
        let mut doc = cubes(bounded(), &[([0.0, 0.0], 10.0), ([20.0, 0.0], 2.0)]);
        let before = doc.body_shape("F1.b0".parse().unwrap()).unwrap().clone();
        let (uid, reply) = add(&mut doc, combine("F1.b0", &["F2.b0"], "cut", keep));
        assert_told_once(&mut doc, uid, &reply, message);
        // The target as it was; the tool kept or consumed as Keep Tools says.
        let after = doc.body_shape("F1.b0".parse().unwrap()).unwrap();
        assert_eq!(after.history, before.history);
        let expected: &[&str] = if keep {
            &["F1.b0", "F2.b0"]
        } else {
            &["F1.b0"]
        };
        assert_eq!(uids(&doc), expected);
        // The target's box is the notice's place.
        assert_eq!(
            doc.remarks(uid)[0].1,
            [NoticePlace::Box {
                min: [0.0, 0.0, 0.0],
                max: [10.0, 10.0, 10.0]
            }]
        );
        // Said again when an edit leaves it so.
        let edited = command(
            &mut doc,
            json!({"cmd": "edit_feature", "uid": uid.to_string(),
                   "def": combine("F1.b0", &["F2.b0"], "cut", keep)}),
        );
        assert_eq!(edited["remarks"], json!([message]), "{edited}");
    }

    // A cut that removes material: no notice.
    let mut doc = cubes(bounded(), &[([0.0, 0.0], 10.0), ([8.0, 0.0], 4.0)]);
    let (uid, reply) = add(&mut doc, combine("F1.b0", &["F2.b0"], "cut", false));
    assert!(remarks(&doc, uid).is_empty(), "{reply}");
    let cut = doc.body_shape("F1.b0".parse().unwrap()).unwrap();
    assert!(cut.history.starts_with("cut("), "{}", cut.history);
}

#[test]
fn an_intersection_with_its_target_inside_the_tools_says_the_target_is_unchanged() {
    let bounded = || {
        let kernel = MockKernel::default();
        kernel.measures.set(true);
        kernel.intersects_by_bounds.set(true);
        kernel
    };
    // A 2 x 2 x 2 box inside a 10 x 10 x 10 one, as the smaller the target.
    for (keep, message) in [(true, INTERSECT_WHOLE), (false, INTERSECT_WHOLE_TOOLS_GONE)] {
        let mut doc = cubes(bounded(), &[([0.0, 0.0], 10.0), ([2.0, 2.0], 2.0)]);
        let (uid, reply) = add(&mut doc, combine("F2.b0", &["F1.b0"], "intersect", keep));
        assert_told_once(&mut doc, uid, &reply, message);
        let common = doc.body_shape("F2.b0".parse().unwrap()).unwrap();
        assert!(
            common.history.starts_with("common(box(F2:"),
            "{}",
            common.history
        );
        let expected: &[&str] = if keep {
            &["F1.b0", "F2.b0"]
        } else {
            &["F2.b0"]
        };
        assert_eq!(uids(&doc), expected);
        assert_eq!(
            doc.remarks(uid)[0].1,
            [NoticePlace::Box {
                min: [2.0, 2.0, 0.0],
                max: [4.0, 4.0, 2.0]
            }]
        );
    }

    // A target partly inside the tool changes: no notice.
    let mut doc = cubes(bounded(), &[([0.0, 0.0], 10.0), ([8.0, 8.0], 4.0)]);
    let (uid, reply) = add(&mut doc, combine("F2.b0", &["F1.b0"], "intersect", true));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(remarks(&doc, uid).is_empty(), "{reply}");

    // A target the tool misses is still refused as before.
    let mut doc = cubes(bounded(), &[([0.0, 0.0], 10.0), ([30.0, 0.0], 2.0)]);
    let uid = doc
        .add_feature(&def(combine("F2.b0", &["F1.b0"], "intersect", true)), None)
        .unwrap()
        .uid;
    assert!(
        matches!(doc.status(uid), Some(FeatureStatus::Failed(m)) if m.contains("do not intersect"))
    );
    assert!(remarks(&doc, uid).is_empty());
}
