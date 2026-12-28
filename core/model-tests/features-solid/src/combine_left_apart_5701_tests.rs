// SPDX-License-Identifier: MIT
//! A Combine Join that fuses some of its tool bodies and leaves others
//! apart says which it left apart and where (mitcad#5701, GitHub
//! mitcad/Mitcad#1786: ribs standing on a funnel's wall along a line stayed
//! bodies of their own beside a tab that fused, and the preview said
//! nothing), with the mock kernel. Each kind is a remark with the boxes of
//! its pieces: tools that touch the target only along an edge, a line or
//! at a point (here: within the contact tolerance, which the mock's union
//! does not fuse), tools that do not touch it, and tools a kernel that
//! cannot measure left apart. A body that is not a tool is neither counted
//! nor painted. The result is the union's as before (mitcad#2986): a body
//! per disconnected piece, the target's piece keeping its id; Keep Tools,
//! a join kept one body (an import's) and a join that fused nothing and
//! touches nothing are as they were. The remark is information in the
//! preview and in the result of `add_feature` and `edit_feature`, nothing
//! on a recompute; Undo brings the tools back and a reopened design has the
//! same bodies.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::combine::{
    JOINED_APART, TOOL_LEFT_APART, TOOL_NOT_TOUCHING, TOOL_TOUCHING_ONLY, tools_touching_only,
};
use mitcad_model::ids::FeatureUid;
use mitcad_model::notice::NoticePlace;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// Less than the contact tolerance (1e-4 mm), more than the mock union's
/// (1e-9): cubes this far apart stay apart and count as touching.
const HAIR: f64 = 5.0e-5;

fn cube(corner: [f64; 2], size: f64) -> Value {
    json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": corner,
           "length": size, "width": size, "height": size, "operation": "new_body"})
}

/// The mock counting solids (a union fuses the cubes whose bounds meet)
/// and, with `measured`, measuring the distance of shapes by their boxes.
fn kernel(measured: bool) -> MockKernel {
    let kernel = MockKernel::default();
    kernel.counts_solids.set(true);
    kernel.measures_selections.set(measured);
    kernel
}

/// A document with a body of each cube (`F1.b0`, `F2.b0`, … in order).
fn cubes(kernel: MockKernel, cubes: &[[f64; 2]]) -> Document<MockKernel> {
    let mut doc = Document::new(kernel);
    for corner in cubes {
        doc.add_feature(&def(cube(*corner, 10.0)), None).unwrap();
    }
    doc
}

fn join(target: &str, tools: &[&str], keep_tools: bool) -> Value {
    json!({"type": "combine", "target": target, "tools": tools,
           "operation": "join", "keep_tools": keep_tools})
}

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> (FeatureUid, Value) {
    let reply = command(doc, json!({"cmd": "add_feature", "def": value}));
    let uid = reply["uid"].as_str().expect("uid").parse().unwrap();
    (uid, reply)
}

fn preview(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let report = serde_json::from_str(
        &doc.preview(&json!({"cmd": "add_feature", "def": value}).to_string())
            .unwrap(),
    )
    .unwrap();
    doc.clear_preview();
    report
}

fn uids(doc: &Document<MockKernel>) -> Vec<String> {
    doc.bodies().iter().map(|b| b.uid.to_string()).collect()
}

fn remarks(doc: &Document<MockKernel>, uid: FeatureUid) -> Vec<String> {
    doc.remarks(uid).iter().map(|(m, _)| m.clone()).collect()
}

/// The boxes a remark paints, each (min, max).
fn boxes(doc: &Document<MockKernel>, uid: FeatureUid, message: &str) -> Vec<([f64; 3], [f64; 3])> {
    doc.remarks(uid)
        .iter()
        .find(|(m, _)| m == message)
        .unwrap_or_else(|| panic!("no remark {message:?}: {:?}", doc.remarks(uid)))
        .1
        .iter()
        .map(|place| match place {
            NoticePlace::Box { min, max } => (*min, *max),
            other => panic!("not a box: {other:?}"),
        })
        .collect()
}

/// The box of a 10 mm cube at `corner`.
fn cube_box(corner: [f64; 2]) -> ([f64; 3], [f64; 3]) {
    (
        [corner[0], corner[1], 0.0],
        [corner[0] + 10.0, corner[1] + 10.0, 10.0],
    )
}

fn same_box(a: ([f64; 3], [f64; 3]), b: ([f64; 3], [f64; 3])) -> bool {
    (0..3).all(|k| (a.0[k] - b.0[k]).abs() < 1e-6 && (a.1[k] - b.1[k]).abs() < 1e-6)
}

/// Built without a warning, and a recompute does not say the remark again.
fn assert_quiet_on_recompute(doc: &mut Document<MockKernel>, uid: FeatureUid, message: &str) {
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
    let again = command(doc, json!({"cmd": "recompute", "all": true}));
    assert!(!again.to_string().contains(message), "{again}");
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
}

#[test]
fn a_join_that_leaves_a_tool_apart_says_so_in_the_preview_and_on_apply() {
    // The target, a tool overlapping it and a tool 20 mm away.
    let bodies = [[0.0, 0.0], [5.0, 0.0], [30.0, 0.0]];
    let mut doc = cubes(kernel(true), &bodies);
    let definition = join("F1.b0", &["F2.b0", "F3.b0"], false);

    // The panel's preview says it, with the piece's box.
    let report = preview(&mut doc, definition.clone());
    assert_eq!(report["status"], "ok", "{report}");
    assert_eq!(report["remarks"], json!([TOOL_NOT_TOUCHING]), "{report}");
    let notice = report["notices"]
        .as_array()
        .expect("notices")
        .iter()
        .find(|n| n["message"] == TOOL_NOT_TOUCHING)
        .expect("the remark's notice")
        .clone();
    assert_eq!(notice["level"], "info", "{notice}");
    assert_eq!(
        notice["places"].as_array().map(Vec::len),
        Some(1),
        "{notice}"
    );
    assert_eq!(uids(&doc), ["F1.b0", "F2.b0", "F3.b0"]);

    // Applied: said once, the target's piece keeps its id, the cube apart
    // is a body of the combine, the tools consumed.
    let (uid, reply) = add(&mut doc, definition.clone());
    assert_eq!(reply["remarks"], json!([TOOL_NOT_TOUCHING]), "{reply}");
    assert_eq!(uids(&doc), ["F1.b0", "F4.b0"]);
    let apart = doc.body_shape("F4.b0".parse().unwrap()).unwrap();
    assert!(apart.history.starts_with("box(F3:"), "{}", apart.history);
    let painted = boxes(&doc, uid, TOOL_NOT_TOUCHING);
    assert_eq!(painted.len(), 1);
    assert!(same_box(painted[0], cube_box([30.0, 0.0])), "{painted:?}");

    // Reopened: the same bodies.
    let mut reopened = Document::from_json(&doc.to_json(), kernel(true)).unwrap();
    reopened.recompute();
    assert_eq!(uids(&reopened), ["F1.b0", "F4.b0"]);
    assert_eq!(reopened.status(uid), Some(&FeatureStatus::Ok));

    // Undo brings the tools back.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(uids(&doc), ["F1.b0", "F2.b0", "F3.b0"]);

    // Applied again: a recompute keeps the bodies and does not say it.
    let (uid, _) = add(&mut doc, definition);
    assert_quiet_on_recompute(&mut doc, uid, TOOL_NOT_TOUCHING);
    assert_eq!(uids(&doc), ["F1.b0".to_owned(), format!("{uid}.b0")]);
}

#[test]
fn tools_touching_the_target_only_along_an_edge_stay_apart_with_words_that_say_why() {
    // The target, a tool overlapping it (the joined piece spans x 0..15),
    // and tools a hair beyond the piece's faces, as ribs standing on a wall
    // along a line: three of them picked, the fourth (F6) not.
    let bodies = [
        [0.0, 0.0],
        [5.0, 0.0],
        [15.0 + HAIR, 0.0],
        [0.0, 10.0 + HAIR],
        [-10.0 - HAIR, 0.0],
        [0.0, -10.0 - HAIR],
    ];
    let mut doc = cubes(kernel(true), &bodies);
    let four = join("F1.b0", &["F2.b0", "F3.b0", "F4.b0", "F5.b0"], false);
    let report = preview(&mut doc, four.clone());
    assert_eq!(
        report["remarks"],
        json!([tools_touching_only(3)]),
        "{report}"
    );
    let (uid, reply) = add(&mut doc, four);
    assert_eq!(reply["remarks"], json!([tools_touching_only(3)]), "{reply}");
    // The target's piece and the three tools apart; the body not picked as
    // a tool stays as it was, not counted and not painted.
    assert_eq!(uids(&doc), ["F1.b0", "F6.b0", "F7.b0", "F7.b1", "F7.b2"]);
    let painted = boxes(&doc, uid, &tools_touching_only(3));
    assert_eq!(painted.len(), 3, "{painted:?}");
    for corner in [bodies[2], bodies[3], bodies[4]] {
        assert!(
            painted.iter().any(|b| same_box(*b, cube_box(corner))),
            "{corner:?}: {painted:?}"
        );
    }
    assert!(
        !painted.iter().any(|b| same_box(*b, cube_box(bodies[5]))),
        "{painted:?}"
    );
    assert_quiet_on_recompute(&mut doc, uid, &tools_touching_only(3));

    // All five picked: four apart.
    let five = join(
        "F1.b0",
        &["F2.b0", "F3.b0", "F4.b0", "F5.b0", "F6.b0"],
        false,
    );
    let reply = command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid.to_string(), "def": five}),
    );
    assert_eq!(reply["remarks"], json!([tools_touching_only(4)]), "{reply}");
    let mut after = uids(&doc);
    after.sort();
    assert_eq!(after, ["F1.b0", "F7.b0", "F7.b1", "F7.b2", "F7.b3"]);
    assert_eq!(boxes(&doc, uid, &tools_touching_only(4)).len(), 4);

    // One tool alone, touching along an edge and fusing nothing: said as a
    // touch (not as bodies that do not touch).
    let mut doc = cubes(kernel(true), &[[0.0, 0.0], [10.0 + HAIR, 0.0]]);
    let (uid, reply) = add(&mut doc, join("F1.b0", &["F2.b0"], false));
    assert_eq!(reply["remarks"], json!([TOOL_TOUCHING_ONLY]), "{reply}");
    assert_eq!(uids(&doc), ["F1.b0", "F3.b0"]);
    assert_eq!(boxes(&doc, uid, TOOL_TOUCHING_ONLY).len(), 1);
}

#[test]
fn touching_and_distant_tools_are_told_apart() {
    // One tool overlapping, one a hair away, one 20 mm away.
    let mut doc = cubes(
        kernel(true),
        &[[0.0, 0.0], [5.0, 0.0], [15.0 + HAIR, 0.0], [40.0, 0.0]],
    );
    let (uid, reply) = add(&mut doc, join("F1.b0", &["F2.b0", "F3.b0", "F4.b0"], false));
    assert_eq!(
        reply["remarks"],
        json!([TOOL_TOUCHING_ONLY, TOOL_NOT_TOUCHING]),
        "{reply}"
    );
    assert!(same_box(
        boxes(&doc, uid, TOOL_TOUCHING_ONLY)[0],
        cube_box([15.0 + HAIR, 0.0])
    ));
    assert!(same_box(
        boxes(&doc, uid, TOOL_NOT_TOUCHING)[0],
        cube_box([40.0, 0.0])
    ));

    // Fully disjoint (nothing fused, nothing touching): said as before.
    let mut doc = cubes(kernel(true), &[[0.0, 0.0], [20.0, 0.0], [40.0, 0.0]]);
    let (_, reply) = add(&mut doc, join("F1.b0", &["F2.b0", "F3.b0"], false));
    assert_eq!(reply["remarks"], json!([JOINED_APART]), "{reply}");
    assert_eq!(uids(&doc), ["F1.b0", "F4.b0", "F4.b1"]);

    // Fully joined: one body, nothing said.
    let mut doc = cubes(kernel(true), &[[0.0, 0.0], [5.0, 0.0], [5.0, 5.0]]);
    let (uid, reply) = add(&mut doc, join("F1.b0", &["F2.b0", "F3.b0"], false));
    assert!(reply.get("remarks").is_none(), "{reply}");
    assert!(remarks(&doc, uid).is_empty());
    assert_eq!(uids(&doc), ["F1.b0"]);
}

#[test]
fn a_kernel_that_does_not_measure_says_the_tools_left_apart_without_how() {
    let mut doc = cubes(kernel(false), &[[0.0, 0.0], [5.0, 0.0], [30.0, 0.0]]);
    let (uid, reply) = add(&mut doc, join("F1.b0", &["F2.b0", "F3.b0"], false));
    assert_eq!(reply["remarks"], json!([TOOL_LEFT_APART]), "{reply}");
    assert_eq!(boxes(&doc, uid, TOOL_LEFT_APART).len(), 1);
    // The two fused are the target's one body; the piece apart is the
    // third cube as it was.
    assert_eq!(uids(&doc), ["F1.b0", "F4.b0"]);
    let joined = doc.body_shape("F1.b0".parse().unwrap()).unwrap();
    assert!(joined.history.starts_with("unite("), "{}", joined.history);
    assert!(joined.parts.is_empty(), "{joined:?}");
    let apart = doc.body_shape("F4.b0".parse().unwrap()).unwrap();
    assert!(apart.history.starts_with("box(F3:"), "{}", apart.history);
}

#[test]
fn keep_tools_and_a_join_kept_one_body_are_as_before() {
    let bodies = [[0.0, 0.0], [5.0, 0.0], [15.0 + HAIR, 0.0]];
    // Keep Tools: the same words, the tools kept.
    let mut doc = cubes(kernel(true), &bodies);
    let (_, reply) = add(&mut doc, join("F1.b0", &["F2.b0", "F3.b0"], true));
    assert_eq!(reply["remarks"], json!([TOOL_TOUCHING_ONLY]), "{reply}");
    assert_eq!(uids(&doc), ["F1.b0", "F2.b0", "F3.b0", "F4.b0"]);

    // A join kept one body (an import's, mitcad#2986): one body of the
    // pieces, and no remark of tools apart.
    let mut doc = cubes(kernel(true), &bodies);
    let mut one = join("F1.b0", &["F2.b0", "F3.b0"], false);
    one["one_body"] = json!(true);
    let (uid, reply) = add(&mut doc, one);
    assert!(reply.get("remarks").is_none(), "{reply}");
    assert!(remarks(&doc, uid).is_empty());
    assert_eq!(uids(&doc), ["F1.b0"]);
}

/// How often the join of the first cube with the others asked the kernel
/// for a union, for whether a piece touches the target's and for an exact
/// distance.
fn join_work(bodies: &[[f64; 2]]) -> [usize; 3] {
    let mut doc = cubes(kernel(true), bodies);
    let tools: Vec<String> = (2..=bodies.len()).map(|i| format!("F{i}.b0")).collect();
    let tools: Vec<&str> = tools.iter().map(String::as_str).collect();
    let counts = |doc: &Document<MockKernel>| {
        ["unite", "touch_within", "measure_between"].map(|op| doc.kernel().count(op))
    };
    let before = counts(&doc);
    let (uid, _) = add(&mut doc, join("F1.b0", &tools, false));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let after = counts(&doc);
    std::array::from_fn(|i| after[i] - before[i])
}

/// The union is the longest step of a join of many bodies (a machine of 257
/// bodies, six pieces of it apart, opened with two of them and with exact
/// distances, mitcad#6061): where the tools left apart do not touch
/// the target, the join makes it once, as a join that leaves none apart
/// does, and asks only whether each piece touches. Only a tool that touches
/// has the target joined again without it (mitcad#5717).
#[test]
fn tools_that_do_not_touch_cost_no_second_union_and_no_distance() {
    let joined = join_work(&[[0.0, 0.0], [5.0, 0.0]]);
    assert!(joined[0] > 0, "{joined:?}");
    assert_eq!(joined[1..], [0, 0]);

    let apart = join_work(&[[0.0, 0.0], [5.0, 0.0], [30.0, 0.0], [60.0, 0.0]]);
    assert_eq!(apart[0], joined[0], "{apart:?}");
    assert!(apart[1] > 0, "{apart:?}");
    assert_eq!(apart[2], 0, "{apart:?}");

    let touching = join_work(&[[0.0, 0.0], [5.0, 0.0], [15.0 + HAIR, 0.0]]);
    assert_eq!(touching[0], 2 * joined[0], "{touching:?}");
    assert_eq!(touching[2], 0, "{touching:?}");

    // One of them touches: the target is made again, as before.
    let both = join_work(&[[0.0, 0.0], [5.0, 0.0], [15.0 + HAIR, 0.0], [60.0, 0.0]]);
    assert_eq!(both[0], 2 * joined[0], "{both:?}");
}

/// Without a second union the bodies are the same: the target's piece holds
/// the target and the tool that fused, each tool apart is the body it was.
#[test]
fn tools_that_do_not_touch_stay_the_bodies_they_were() {
    let mut doc = cubes(
        kernel(true),
        &[[0.0, 0.0], [5.0, 0.0], [30.0, 0.0], [60.0, 0.0]],
    );
    let (uid, _) = add(&mut doc, join("F1.b0", &["F2.b0", "F3.b0", "F4.b0"], false));
    assert_eq!(uids(&doc), ["F1.b0", "F5.b0", "F5.b1"]);
    let bounds = |doc: &Document<MockKernel>, body: &str| {
        let b = doc.body_shape(body.parse().unwrap()).unwrap().bounds;
        let b = b.expect("bounds");
        (b.min, b.max)
    };
    let target = ([0.0, 0.0, 0.0], [15.0, 10.0, 10.0]);
    assert!(same_box(bounds(&doc, "F1.b0"), target));
    assert!(same_box(bounds(&doc, "F5.b0"), cube_box([30.0, 0.0])));
    assert!(same_box(bounds(&doc, "F5.b1"), cube_box([60.0, 0.0])));
    for (body, feature) in [("F5.b0", "box(F3:"), ("F5.b1", "box(F4:")] {
        let shape = doc.body_shape(body.parse().unwrap()).unwrap();
        assert!(shape.history.starts_with(feature), "{}", shape.history);
    }
    assert_quiet_on_recompute(&mut doc, uid, TOOL_NOT_TOUCHING);
}
