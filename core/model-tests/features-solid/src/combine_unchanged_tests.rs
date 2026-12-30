// SPDX-License-Identifier: MIT
//! A Combine that succeeds but leaves the solid geometry as it was says so
//! (mitcad#2810, GitHub mitcad/Mitcad#665), with the mock kernel: a join of
//! bodies that do not touch leaves them separate bodies, one per disconnected
//! piece (mitcad#2986), and features on the pieces resolve after a recompute;
//! an intersection whose target lies wholly inside the tools leaves the
//! target unchanged, with Keep Tools on and off. The notice is a remark
//! (information in the result of `add_feature` and `edit_feature`, nothing
//! on a recompute or in the
//! timeline); the results and Keep Tools are as before. An intersection
//! that leaves nothing because a surface body took a solid's place says so,
//! the bodies as they were (mitcad#7493).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::combine::{
    INTERSECT_WHOLE, INTERSECT_WHOLE_TOOLS_GONE, JOINED_APART, JOINED_APART_ONE_BODY,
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

/// The first remark paints one place, the box from `min` to `max`.
#[track_caller]
fn assert_painted(doc: &Document<MockKernel>, uid: FeatureUid, min: [f64; 3], max: [f64; 3]) {
    let near = |a: &[f64; 3], b: &[f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
    let places = &doc.remarks(uid)[0].1;
    assert!(
        matches!(places.as_slice(), [NoticePlace::Box { min: from, max: to }]
            if near(from, &min) && near(to, &max)),
        "{places:?}, expected {min:?} .. {max:?}"
    );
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

fn counting() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.counts_solids.set(true);
    kernel
}

#[test]
fn a_join_of_bodies_apart_says_they_stay_separate_bodies() {
    // Two cubes 10 mm apart: two bodies right after the join (mitcad#2986),
    // and said. The target keeps its cube; the tool's cube is a body of
    // the combine (F3.b0), the tool itself consumed or kept.
    for keep in [false, true] {
        let mut doc = cubes(counting(), &[([0.0, 0.0], 10.0), ([20.0, 0.0], 10.0)]);
        let (uid, reply) = add(&mut doc, combine("F1.b0", &["F2.b0"], "join", keep));
        assert_told_once(&mut doc, uid, &reply, JOINED_APART);
        let target = doc.body_shape("F1.b0".parse().unwrap()).unwrap();
        assert!(target.history.starts_with("box(F1:"), "{}", target.history);
        assert!(target.parts.is_empty(), "{target:?}");
        let piece = doc.body_shape("F3.b0".parse().unwrap()).unwrap();
        assert!(piece.history.starts_with("box(F2:"), "{}", piece.history);
        let expected: &[&str] = if keep {
            &["F1.b0", "F2.b0", "F3.b0"]
        } else {
            &["F1.b0", "F3.b0"]
        };
        assert_eq!(uids(&doc), expected);
    }

    // Overlapping cubes, cubes that touch at a face and a tool inside the
    // target: one body, as before, and no notice. (A join that fuses some
    // of its tools and leaves others apart: combine_left_apart_5701_tests.)
    for bodies in [
        [([0.0, 0.0], 10.0), ([5.0, 0.0], 10.0)],
        [([0.0, 0.0], 10.0), ([10.0, 0.0], 10.0)],
        [([0.0, 0.0], 10.0), ([2.0, 2.0], 2.0)],
    ] {
        let mut doc = cubes(counting(), &bodies);
        let (uid, reply) = add(&mut doc, combine("F1.b0", &["F2.b0"], "join", false));
        assert!(remarks(&doc, uid).is_empty(), "{bodies:?}: {reply}");
        assert!(reply.get("remarks").is_none(), "{reply}");
        assert_eq!(uids(&doc), ["F1.b0"], "{bodies:?}");
        let joined = doc.body_shape("F1.b0".parse().unwrap()).unwrap();
        assert!(joined.history.starts_with("unite("), "{}", joined.history);
        assert!(joined.parts.is_empty(), "{joined:?}");
    }

    // An equal volume alone proves nothing: the tool inside the target
    // measures as the target (the mock measures the bounds), but the union
    // is one solid.
    let kernel = counting();
    kernel.measures.set(true);
    let mut doc = cubes(kernel, &[([0.0, 0.0], 10.0), ([2.0, 2.0], 2.0)]);
    let (uid, _) = add(&mut doc, combine("F1.b0", &["F2.b0"], "join", false));
    assert!(remarks(&doc, uid).is_empty());

    // A kernel that cannot count solids says nothing, and its union stays
    // one body.
    let mut doc = cubes(
        MockKernel::default(),
        &[([0.0, 0.0], 10.0), ([20.0, 0.0], 10.0)],
    );
    let (uid, _) = add(&mut doc, combine("F1.b0", &["F2.b0"], "join", false));
    assert!(remarks(&doc, uid).is_empty());
    assert_eq!(uids(&doc), ["F1.b0"]);
}

#[test]
fn a_join_kept_one_body_holds_its_pieces_apart_in_the_target() {
    // `one_body` (an importer's join, as the files keep it; mitcad#2986):
    // two cubes 10 mm apart are one body of two solids, said so; a recompute
    // keeps it.
    let mut doc = cubes(counting(), &[([0.0, 0.0], 10.0), ([20.0, 0.0], 10.0)]);
    let mut def = combine("F1.b0", &["F2.b0"], "join", false);
    def["one_body"] = json!(true);
    let (uid, reply) = add(&mut doc, def);
    assert_told_once(&mut doc, uid, &reply, JOINED_APART_ONE_BODY);
    assert_eq!(uids(&doc), ["F1.b0"]);
    let joined = doc.body_shape("F1.b0".parse().unwrap()).unwrap();
    assert!(joined.history.starts_with("unite("), "{}", joined.history);
    assert_eq!(joined.parts.len(), 2, "{joined:?}");
    // The definition keeps the flag.
    let saved: Value = serde_json::from_str(
        &doc.query(&format!(r#"{{"query": "feature", "uid": "{uid}"}}"#))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(saved["def"]["one_body"], true, "{saved}");
}

/// The feature with `uid` is built without a warning.
fn assert_ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
}

#[test]
fn features_on_the_pieces_of_a_join_apart_resolve_after_recompute() {
    // Two cubes 10 mm apart joined (mitcad#2986): F1.b0 keeps the first,
    // F3.b0 is the second. A fillet on each piece names that piece's
    // faces; the pieces are measured, so their ids are remembered.
    let kernel = counting();
    kernel.measures.set(true);
    let mut doc = cubes(kernel, &[([0.0, 0.0], 10.0), ([20.0, 0.0], 10.0)]);
    let (join, _) = add(&mut doc, combine("F1.b0", &["F2.b0"], "join", false));
    assert_eq!(uids(&doc), ["F1.b0", "F3.b0"]);
    let (on_target, _) = add(
        &mut doc,
        json!({"type": "fillet", "body": "F1.b0", "edges": ["E{F1:top|F1:side0}"], "radius": 1}),
    );
    let (on_piece, _) = add(
        &mut doc,
        json!({"type": "fillet", "body": "F3.b0", "edges": ["E{F2:top|F2:side0}"], "radius": 1}),
    );
    let check = |doc: &Document<MockKernel>| {
        for uid in [join, on_target, on_piece] {
            assert_ok(doc, uid);
        }
        assert_eq!(uids(doc), ["F1.b0", "F3.b0"]);
        let target = &doc.body_shape("F1.b0".parse().unwrap()).unwrap().history;
        assert!(target.starts_with("fillet(box(F1:"), "{target}");
        let piece = &doc.body_shape("F3.b0".parse().unwrap()).unwrap().history;
        assert!(piece.starts_with("fillet(box(F2:"), "{piece}");
    };
    check(&doc);

    // A recompute of everything gives each piece its id again.
    command(&mut doc, json!({"cmd": "recompute", "all": true}));
    check(&doc);

    // An upstream edit that moves the target's cube beyond the tool's (so
    // the target's piece no longer matches the one remembered for it): the
    // piece holding the target keeps its id, the tool's piece its own.
    let first: FeatureUid = "F1".parse().unwrap();
    doc.edit_feature(first, &def(cube([40.0, 0.0], 10.0)))
        .unwrap();
    check(&doc);
    command(&mut doc, json!({"cmd": "recompute", "all": true}));
    check(&doc);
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
        assert_painted(&doc, uid, [2.0, 2.0, 0.0], [4.0, 4.0, 2.0]);
    }

    // A target partly inside the tool changes: no notice.
    let mut doc = cubes(bounded(), &[([0.0, 0.0], 10.0), ([8.0, 8.0], 4.0)]);
    let (uid, reply) = add(&mut doc, combine("F2.b0", &["F1.b0"], "intersect", true));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(remarks(&doc, uid).is_empty(), "{reply}");

    // A target the tool misses, or touches at a face only, is still refused
    // as before (also by this kernel, which cannot count solids).
    for x in [30.0, 10.0] {
        let mut doc = cubes(bounded(), &[([0.0, 0.0], 10.0), ([x, 0.0], 2.0)]);
        let uid = doc
            .add_feature(&def(combine("F2.b0", &["F1.b0"], "intersect", true)), None)
            .unwrap()
            .uid;
        assert!(
            matches!(doc.status(uid), Some(FeatureStatus::Failed(m)) if m.contains("do not intersect")),
            "{x}: {:?}",
            doc.status(uid)
        );
        assert!(remarks(&doc, uid).is_empty());
    }
}

/// The bodies' uids and what they are made of.
fn shapes(doc: &Document<MockKernel>) -> Vec<(String, String)> {
    doc.bodies()
        .iter()
        .map(|b| {
            let shape = doc.body_shape(b.uid).expect("a shape");
            (b.uid.to_string(), shape.history.clone())
        })
        .collect()
}

/// The feature failed with a message, what a person reads, that holds `text`.
#[track_caller]
fn assert_failed(doc: &Document<MockKernel>, uid: FeatureUid, text: &str) {
    assert!(
        matches!(doc.status(uid), Some(FeatureStatus::Failed(e)) if e.message.contains(text)),
        "{:?}, expected {text:?}",
        doc.status(uid)
    );
}

#[test]
fn an_intersection_with_a_surface_body_names_it_and_leaves_the_bodies() {
    // Body2 and Body3 are surface bodies, the others solids; all but Body5
    // overlap.
    let kernel = counting();
    kernel.intersects_by_bounds.set(true);
    kernel.surface_boxes.borrow_mut().extend(["F2", "F3"]);
    let mut doc = cubes(
        kernel,
        &[
            ([0.0, 0.0], 10.0),
            ([5.0, 0.0], 10.0),
            ([5.0, 5.0], 10.0),
            ([2.0, 2.0], 10.0),
            ([50.0, 0.0], 10.0),
        ],
    );
    let before = shapes(&doc);
    let one = "Body2 is a surface body, which has no volume; Intersect needs solid bodies";
    let several = "these are surface bodies, which have no volume: Body2, Body3. ";
    // Agents read the detail, with the surface bodies' ids.
    let (one_id, ids) = ("no volume (F2.b0)", "no volume (F2.b0, F3.b0)");
    let miss = "do not intersect";
    let cases: [(&str, &[&str], &str, &str); 6] = [
        // The surface as the tool, as the target, and as the target of a
        // solid and a surface.
        ("F1.b0", &["F2.b0"], one, one_id),
        ("F2.b0", &["F1.b0"], one, one_id),
        ("F2.b0", &["F1.b0", "F3.b0"], one, one_id),
        // Tools without a solid, and no solid at all.
        ("F1.b0", &["F2.b0", "F3.b0"], several, ids),
        ("F2.b0", &["F3.b0"], several, ids),
        // A solid among the tools that misses the target.
        ("F5.b0", &["F1.b0", "F2.b0"], miss, miss),
    ];
    for keep in [false, true] {
        for (target, tools, expected, detail) in cases {
            let value = combine(target, tools, "intersect", keep);
            let preview: Value = serde_json::from_str(
                &doc.preview(&json!({"cmd": "add_feature", "def": value}).to_string())
                    .unwrap(),
            )
            .unwrap();
            assert_eq!(preview["status"], "error", "{preview}");
            let said = preview["notices"][0]["message"].as_str();
            assert!(
                said.is_some_and(|m| m.contains(expected)),
                "{target} {tools:?}: {preview}"
            );
            let agents = preview["error"].as_str();
            assert!(
                agents.is_some_and(|m| m.contains(detail)),
                "{target} {tools:?}: {preview}"
            );
            let (uid, _) = add(&mut doc, value);
            assert_failed(&doc, uid, expected);
            command(&mut doc, json!({"cmd": "recompute", "all": true}));
            assert_failed(&doc, uid, expected);
            assert_eq!(shapes(&doc), before, "{target} {tools:?}");
            command(&mut doc, json!({"cmd": "undo"}));
        }
    }

    // A solid among the tools that meets the target: built, the surface
    // beside it unsaid. Edited to the surface alone it says so.
    let (uid, _) = add(
        &mut doc,
        combine("F1.b0", &["F2.b0", "F4.b0"], "intersect", true),
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid.to_string(),
               "def": combine("F1.b0", &["F2.b0"], "intersect", true)}),
    );
    assert_failed(&doc, uid, one);
    assert_eq!(shapes(&doc), before);

    // The kernel's own reason for a failure stands.
    let target = before[0].1.clone();
    doc.kernel()
        .boolean_fail_targets
        .borrow_mut()
        .insert(target);
    command(&mut doc, json!({"cmd": "recompute", "all": true}));
    assert_failed(&doc, uid, "target Boolean failed");
}
