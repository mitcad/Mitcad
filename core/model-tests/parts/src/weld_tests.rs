// SPDX-License-Identifier: MIT
//! Weld (mitcad#2644) in documents with the mock kernel, whose boxes have
//! their faces, edges, normals, distances and crossings on their bounds:
//! each kind on two plates (a fillet on a tee, both its sides found, a
//! picked edge and the other side; a groove on a butt joint cutting its
//! preparation; spots on a lap joint; a stake weld through a flange) and a
//! frame of square bars welded all round each rail's end, its corners
//! wrapped. What reaches the kernel, the bead as a new body, the parts
//! left as they were, the `welds` query's lengths, volumes and masses, the
//! lists' welds, a cosmetic bead's curves, the refusals in words and an
//! edit followed; a weld in the root between members of two components
//! placed by occurrences, read through links, following the rail's
//! occurrence when it moves (mitcad#2745). The volumes, and a weld along a
//! spline edge, are checked with OCCT in `cli.weld`
//! (`tools/cli/tests/weld.json`).

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, ModelError};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> Result<FeatureUid, ModelError> {
    doc.add_feature(&def(value), None).map(|added| added.uid)
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

/// What a person reads of a failure.
fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(message) => message.message.clone(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// A document whose boxes the mock kernel measures on their bounds.
fn boxes(boxes: &[([f64; 2], [f64; 3])]) -> Document<MockKernel> {
    let placed: Vec<([f64; 2], [f64; 3], bool)> =
        boxes.iter().map(|(c, s)| (*c, *s, false)).collect();
    boxes_about(&placed)
}

/// As [`boxes`], a box's height both ways about the plane when marked.
fn boxes_about(boxes: &[([f64; 2], [f64; 3], bool)]) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.copies_by_bounds.set(true);
    for (corner, size, symmetric) in boxes {
        add(
            &mut doc,
            json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": corner,
                   "length": size[0], "width": size[1], "height": size[2],
                   "symmetric": symmetric, "operation": "new_body"}),
        )
        .unwrap();
    }
    doc.kernel().specs.borrow_mut().clear();
    doc
}

/// A tee: the wall Box1 (F1.b0) 10 thick from x = 0, 200 across (y from
/// -100) and 100 high; the stem Box2 (F2.b0) 80 long to x = 0, 10 thick (y
/// from -5 to 5) and 100 high, its end face side1 against the wall.
fn tee() -> Document<MockKernel> {
    boxes(&[
        ([0.0, -100.0], [10.0, 200.0, 100.0]),
        ([-80.0, -5.0], [80.0, 10.0, 100.0]),
    ])
}

/// A weld of `kind` from the stem (F2.b0) to the wall (F1.b0), with `more`.
fn weld(kind: &str, size: f64, more: Value) -> Value {
    let mut def = json!({"type": "weld", "kind": kind, "body": "F2.b0", "other": "F1.b0",
                         "size": size});
    for (key, value) in more.as_object().unwrap() {
        def[key] = value.clone();
    }
    def
}

/// The extrusions and revolves that reached the kernel, one line each.
fn specs(doc: &Document<MockKernel>) -> Vec<String> {
    doc.kernel().specs.borrow().clone()
}

fn welds(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "welds"}))
}

fn body_uids(doc: &Document<MockKernel>) -> Vec<String> {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["uid"].as_str().unwrap().to_owned())
        .collect()
}

fn history(doc: &Document<MockKernel>, uid: &str) -> String {
    doc.body_shape(uid.parse().unwrap())
        .unwrap()
        .history
        .clone()
}

#[test]
fn a_fillet_welds_both_sides_of_a_tee_as_a_new_body() {
    let mut doc = tee();
    let uid = add(&mut doc, weld("fillet", 5.0, json!({"process": "135"}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // The stem's two upright edges on the wall, each bead its triangle
    // along the edge; the edges at its top and bottom have no wall under
    // their toes.
    let extrusions = specs(&doc);
    assert_eq!(extrusions.len(), 2, "{extrusions:?}");
    for spec in &extrusions {
        assert!(
            spec.contains("along [0.0, 0.0, 1.0] from offset 0: distance 100 taper 0"),
            "{spec}"
        );
    }
    // The bead is a body of its own; the parts are as they were.
    assert_eq!(body_uids(&doc), ["F1.b0", "F2.b0", "F3.b0"]);
    assert!(history(&doc, "F1.b0").starts_with("box(F1"));
    assert!(history(&doc, "F2.b0").starts_with("box(F2"));
    let all = welds(&doc);
    assert_eq!(all["count"], 1);
    let row = &all["welds"][0];
    assert_eq!(row["name"], "Weld1");
    assert_eq!(row["kind"], "fillet");
    assert_eq!(row["status"], "ok");
    assert_eq!(row["joints"], 2);
    assert_eq!(row["welds"], 2);
    assert_eq!(row["all_around"], false);
    assert_eq!(row["process"], "135");
    assert!(near(row["length"].as_f64().unwrap(), 200.0), "{row}");
    // Two beads of half 5 squared along 100.
    assert!(near(row["section"].as_f64().unwrap(), 12.5), "{row}");
    assert!(near(row["volume"].as_f64().unwrap(), 2500.0), "{row}");
    // Of steel, the parts' default: 2500 mm³ of 7.85 g/cm³.
    assert_eq!(row["material"], "Steel");
    assert!(near(row["mass"].as_f64().unwrap(), 0.019625), "{row}");
    assert!(near(all["length"].as_f64().unwrap(), 200.0));
    assert!(near(all["mass"].as_f64().unwrap(), 0.019625));
}

#[test]
fn a_picked_edge_its_other_side_or_both() {
    let edge = "E{F2:side0|F2:side1}";
    for (side, expected) in [
        ("arrow", vec!["E{F2:side0|F2:side1}"]),
        ("other", vec!["E{F2:side1|F2:side2}"]),
        ("both", vec!["E{F2:side0|F2:side1}", "E{F2:side1|F2:side2}"]),
    ] {
        let mut doc = tee();
        let uid = add(
            &mut doc,
            weld("fillet", 5.0, json!({"edges": [edge], "side": side})),
        )
        .unwrap();
        assert_eq!(status(&doc, uid), FeatureStatus::Ok, "{side}");
        let row = &welds(&doc)["welds"][0];
        assert_eq!(row["edges"], json!(expected), "{side}: {row}");
        assert_eq!(row["side"], side);
        assert_eq!(specs(&doc).len(), expected.len(), "{side}");
    }
}

#[test]
fn an_intermittent_fillet_is_welds_at_its_pitch() {
    let mut doc = tee();
    let uid = add(
        &mut doc,
        weld(
            "fillet",
            4.0,
            json!({"edges": ["E{F2:side0|F2:side1}"], "length": 30, "pitch": 50}),
        ),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // 30 long at 50 along 100: two, from 10 and from 60.
    let extrusions = specs(&doc);
    assert_eq!(extrusions.len(), 2, "{extrusions:?}");
    assert!(extrusions.iter().all(|s| s.contains("distance 30 taper 0")));
    let row = &welds(&doc)["welds"][0];
    assert_eq!(row["welds"], 2);
    assert_eq!(row["weld_length"], 30.0);
    assert_eq!(row["pitch"], 50.0);
    assert!(near(row["length"].as_f64().unwrap(), 60.0), "{row}");
    assert!(near(row["volume"].as_f64().unwrap(), 8.0 * 60.0), "{row}");
}

#[test]
fn a_groove_cuts_its_preparation_and_fills_it() {
    // A butt joint: plates 100 x 100 x 10 end to end at x = 0.
    let mut doc = boxes(&[
        ([0.0, -50.0], [100.0, 100.0, 10.0]),
        ([-100.0, -50.0], [100.0, 100.0, 10.0]),
    ]);
    let uid = add(
        &mut doc,
        weld(
            "groove",
            6.0,
            json!({"edges": ["E{F2:side1|F2:top}"], "root_gap": 2}),
        ),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let extrusions = specs(&doc);
    assert_eq!(extrusions.len(), 1, "{extrusions:?}");
    assert!(
        extrusions[0].contains("along [0.0, 1.0, 0.0] from offset 0: distance 100 taper 0"),
        "{extrusions:?}"
    );
    // Both plates lose the preparation; the bead fills it.
    assert!(history(&doc, "F1.b0").starts_with("cut(box(F1"));
    assert!(history(&doc, "F2.b0").starts_with("cut(box(F2"));
    assert_eq!(body_uids(&doc), ["F1.b0", "F2.b0", "F3.b0"]);
    // A 60° V 6 deep opened by 2: 2 (1 + 6 tan 30°) wide at the top, 2 at
    // the root.
    let top = 2.0 * (1.0 + 6.0 * 30f64.to_radians().tan());
    let section = (top + 2.0) / 2.0 * 6.0;
    let row = &welds(&doc)["welds"][0];
    assert!(near(row["section"].as_f64().unwrap(), section), "{row}");
    assert!(
        near(row["volume"].as_f64().unwrap(), section * 100.0),
        "{row}"
    );
    assert!(near(row["angle"].as_f64().unwrap(), 60.0), "{row}");
    assert_eq!(row["root_gap"], 2.0);
    // Deeper than the plates: refused in words, the plates as they were.
    let mut doc = boxes(&[
        ([0.0, -50.0], [100.0, 100.0, 10.0]),
        ([-100.0, -50.0], [100.0, 100.0, 10.0]),
    ]);
    let deep = add(
        &mut doc,
        weld("groove", 12.0, json!({"edges": ["E{F2:side1|F2:top}"]})),
    )
    .unwrap();
    assert_eq!(error(&doc, deep), "the groove is deeper than the parts");
    assert!(history(&doc, "F1.b0").starts_with("box(F1"));
    assert!(history(&doc, "F2.b0").starts_with("box(F2"));
}

#[test]
fn spots_on_a_lap_joint_are_spaced_along_it() {
    // The plate Box1 2 thick (x 0 to 2), y 0 to 100; Box2 against its face
    // from y = 50 on: they overlap from y = 50 to 100.
    let mut doc = boxes(&[
        ([0.0, 0.0], [2.0, 100.0, 100.0]),
        ([2.0, 50.0], [2.0, 100.0, 100.0]),
    ]);
    let uid = add(&mut doc, weld("spot", 5.0, json!({}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // Along the overlap's edge 100 long, 20 apart (four diameters) and at
    // least 5 from its ends: 5 spots, each a nugget 5 across and 2.5 high
    // across the faying face.
    let extrusions = specs(&doc);
    assert_eq!(extrusions.len(), 5, "{extrusions:?}");
    for spec in &extrusions {
        assert!(
            spec.contains("along [-1.0, 0.0, 0.0] from offset -1.25: distance 2.5 taper 0"),
            "{spec}"
        );
    }
    let row = &welds(&doc)["welds"][0];
    assert_eq!(row["spots"], 5);
    assert_eq!(row["pitch"], 20.0);
    // Spots lay no filler.
    assert_eq!(row["volume"], 0.0);
    assert_eq!(row["mass"], 0.0);
}

#[test]
fn a_stake_weld_goes_through_the_flange_into_the_web() {
    let mut doc = tee();
    let uid = add(&mut doc, weld("stake", 3.0, json!({}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // Along the joint's longest edge (100), through the wall's 10 and 3
    // into the stem, 3 wide in the middle of its 10.
    let extrusions = specs(&doc);
    assert_eq!(extrusions.len(), 1, "{extrusions:?}");
    assert!(
        extrusions[0].contains("along [0.0, 0.0, 1.0] from offset 0: distance 100 taper 0"),
        "{extrusions:?}"
    );
    let row = &welds(&doc)["welds"][0];
    assert!(near(row["section"].as_f64().unwrap(), 3.0 * 13.0), "{row}");
    assert!(near(row["length"].as_f64().unwrap(), 100.0), "{row}");
    assert_eq!(row["volume"], 0.0);
}

/// A frame of 40 x 40 posts 500 high (z from -250 to 250) at x = 0 and
/// x = 460 and a 30 x 30 rail between them (x 40 to 460, y 5 to 35, z 0
/// to 30), inside the posts' faces all round: Box1 F1, Box2 F2, the rail
/// Box3 F3.
fn frame() -> Document<MockKernel> {
    boxes_about(&[
        ([0.0, 0.0], [40.0, 40.0, 500.0], true),
        ([460.0, 0.0], [40.0, 40.0, 500.0], true),
        ([40.0, 5.0], [420.0, 30.0, 30.0], false),
    ])
}

#[test]
fn a_frames_rail_is_welded_all_round_each_end() {
    let mut doc = frame();
    for post in ["F1.b0", "F2.b0"] {
        let uid = add(
            &mut doc,
            json!({"type": "weld", "kind": "fillet", "body": "F3.b0", "other": post, "size": 4}),
        )
        .unwrap();
        assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    }
    // Each end: its four edges extruded 30 and its four corners revolved a
    // quarter turn.
    let all = specs(&doc);
    let extruded = all
        .iter()
        .filter(|s| s.contains("distance 30 taper 0"))
        .count();
    let revolved = all.iter().filter(|s| s.starts_with("revolve")).count();
    assert_eq!((extruded, revolved), (8, 8), "{all:?}");
    let answer = welds(&doc);
    assert_eq!(answer["count"], 2);
    // Per end: 4 x 30 of half 4 squared, and four quarters of a cone 4
    // across and 4 high.
    let one = 8.0 * 120.0 + std::f64::consts::PI * 64.0 / 3.0;
    for row in answer["welds"].as_array().unwrap() {
        assert_eq!(row["joints"], 4, "{row}");
        assert_eq!(row["all_around"], true, "{row}");
        assert!(near(row["length"].as_f64().unwrap(), 120.0), "{row}");
        assert!(near(row["volume"].as_f64().unwrap(), one), "{row}");
    }
    assert!(near(answer["length"].as_f64().unwrap(), 240.0));
    assert!(near(answer["volume"].as_f64().unwrap(), 2.0 * one));
    // The lists carry the welds when asked.
    let parts = query(&doc, json!({"query": "parts_list", "welds": true}));
    assert_eq!(parts["welds"].as_array().unwrap().len(), 2, "{parts}");
    let plain = query(&doc, json!({"query": "parts_list"}));
    assert!(plain.get("welds").is_none());
    let cut = query(&doc, json!({"query": "build_cut_list", "welds": true}));
    assert_eq!(cut["welds"].as_array().unwrap().len(), 2, "{cut}");
}

#[test]
fn the_weld_follows_the_parts_when_they_change() {
    let mut doc = tee();
    let uid = add(&mut doc, weld("fillet", 5.0, json!({}))).unwrap();
    assert!(near(
        welds(&doc)["welds"][0]["length"].as_f64().unwrap(),
        200.0
    ));
    // The stem made 60 high, lower than the wall (100): its upright edges
    // 60 long, and its top edge now has the wall under its toe too, so the
    // fillet goes over the stem's top as well: 60 + 60 + 10.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": {"type": "box",
               "plane": {"type": "origin", "plane": "xy"}, "corner": [-80, -5],
               "length": 80, "width": 10, "height": 60, "operation": "new_body"}}),
    );
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let row = &welds(&doc)["welds"][0];
    assert_eq!(row["joints"], 3, "{row}");
    assert!(near(row["length"].as_f64().unwrap(), 130.0), "{row}");
}

#[test]
fn a_cosmetic_bead_is_its_runs_drawn_and_no_body() {
    let mut doc = tee();
    let uid = add(&mut doc, weld("fillet", 5.0, json!({"bead": "cosmetic"}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert!(specs(&doc).is_empty());
    assert_eq!(body_uids(&doc), ["F1.b0", "F2.b0"]);
    let curves = doc.feature_curves();
    assert_eq!(curves.len(), 1);
    assert_eq!(curves[0].curve.len(), 2);
    // Its volume is its section along its length.
    let row = &welds(&doc)["welds"][0];
    assert_eq!(row["bead"], "cosmetic");
    assert!(near(row["volume"].as_f64().unwrap(), 2500.0), "{row}");
    // Its outline for drawings (mitcad#2745): on each of its two joint
    // edges the two toes along it and the section at both ends.
    let runs = doc.feature_inputs(uid).unwrap().weld.clone().unwrap();
    assert_eq!(runs.bead.len(), 8, "{:?}", runs.bead);
    // The toes 5 from the edge at y = -5 on the wall, 100 high.
    let toes: Vec<&Vec<[f64; 3]>> = runs.bead.iter().filter(|l| l.len() == 2).collect();
    assert_eq!(toes.len(), 4, "{toes:?}");
    assert!(toes.iter().all(|l| near((l[1][2] - l[0][2]).abs(), 100.0)));
    assert!(
        toes.iter()
            .any(|l| near(l[0][0], 0.0) && near(l[0][1], -10.0)),
        "{toes:?}"
    );
    assert!(
        toes.iter()
            .any(|l| near(l[0][0], -5.0) && near(l[0][1], -5.0)),
        "{toes:?}"
    );
}

#[test]
fn welds_that_do_not_fit_are_refused_in_words() {
    let mut doc = tee();
    // The stem's top edge has no wall under the toe.
    let uid = add(
        &mut doc,
        weld("fillet", 5.0, json!({"edges": ["E{F2:side1|F2:top}"]})),
    )
    .unwrap();
    assert_eq!(
        error(&doc, uid),
        "the other part's face does not reach under the weld's toe; a fillet weld needs a \
         corner between the parts"
    );
    // An edge of the stem away from the wall.
    let uid = add(
        &mut doc,
        weld("fillet", 5.0, json!({"edges": ["E{F2:side0|F2:side3}"]})),
    )
    .unwrap();
    assert_eq!(error(&doc, uid), "the edge does not lie on the other part");
    // Parts that do not meet.
    let mut apart = boxes(&[
        ([0.0, -100.0], [10.0, 200.0, 100.0]),
        ([-90.0, -5.0], [80.0, 10.0, 100.0]),
    ]);
    let uid = add(&mut apart, weld("fillet", 5.0, json!({}))).unwrap();
    assert_eq!(
        error(&apart, uid),
        "no edge of the part lies on the other part where this weld fits"
    );
    // Definitions refused before they are added.
    for (bad, words) in [
        (
            weld("fillet", 0.0, json!({})),
            "the weld's size must be greater than zero",
        ),
        (
            weld("fillet", 5.0, json!({"angle": 1.0})),
            "only a groove weld has an angle",
        ),
        (
            weld("groove", 5.0, json!({"angle": 0})),
            "a square groove (an angle of 0) needs a root gap",
        ),
        (
            weld("fillet", 5.0, json!({"length": 50, "pitch": 40})),
            "must be more than each weld's length",
        ),
        (
            weld("spot", 5.0, json!({"side": "both"})),
            "a spot or stake weld has no other side",
        ),
        (
            json!({"type": "weld", "kind": "fillet", "body": "F2.b0", "other": "F2.b0", "size": 5}),
            "the weld needs two different parts",
        ),
    ] {
        let refused = add(&mut doc, bad.clone()).expect_err(&bad.to_string());
        assert!(refused.to_string().contains(words), "{refused} for {bad}");
    }
}

/// Two members, each the body of a component of its own placed by an
/// occurrence (mitcad#2745): the post Box1 (F1.b0, 40 x 40 and 500 high
/// about its own z = 0) placed at x = 100, and the rail Box2 (F2.b0, x 0
/// to 420, y 5 to 35, z 0 to 30 in its own coordinates) placed at x = 140,
/// its end against the post's face. Returns the document and the post's
/// and the rail's occurrences.
fn members() -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.copies_by_bounds.set(true);
    let member = |doc: &mut Document<MockKernel>, name: &str, x: f64, the_box: Value| {
        let occurrence = command(
            doc,
            json!({"cmd": "create_component", "name": name,
                   "transform": {"translation": [x, 0, 0]}}),
        )["occurrence"]
            .as_str()
            .unwrap()
            .to_owned();
        add(doc, the_box).unwrap();
        command(doc, json!({"cmd": "activate_component", "component": "C0"}));
        occurrence
    };
    let post = member(
        &mut doc,
        "Post",
        100.0,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
               "length": 40, "width": 40, "height": 500, "symmetric": true,
               "operation": "new_body"}),
    );
    let rail = member(
        &mut doc,
        "Rail",
        140.0,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 5],
               "length": 420, "width": 30, "height": 30, "operation": "new_body"}),
    );
    doc.kernel().specs.borrow_mut().clear();
    (doc, post, rail)
}

/// The middles of a weld's welds, in the weld's component's coordinates.
fn middles(doc: &Document<MockKernel>, uid: FeatureUid) -> Vec<[f64; 3]> {
    doc.feature_inputs(uid)
        .and_then(|inputs| inputs.weld.as_ref())
        .map(|runs| runs.pieces.iter().map(|p| p.at).collect())
        .unwrap_or_default()
}

#[test]
fn a_weld_between_members_of_two_occurrences_follows_them() {
    let (mut doc, post, rail) = members();
    // In the root, the members read through their occurrences.
    let uid = add(
        &mut doc,
        json!({"type": "weld", "kind": "fillet", "body": "F2.b0", "other": "F1.b0", "size": 4,
               "links": {"F2.b0": {"source": rail}, "F1.b0": {"source": post}}}),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // The rail's end welded all round where its occurrence places it: four
    // edges of 30 at x = 140, z from 0 to 30, their corners wrapped.
    let row = &welds(&doc)["welds"][0];
    assert_eq!(row["joints"], 4, "{row}");
    assert_eq!(row["all_around"], true, "{row}");
    assert!(near(row["length"].as_f64().unwrap(), 120.0), "{row}");
    let one = 8.0 * 120.0 + std::f64::consts::PI * 64.0 / 3.0;
    assert!(near(row["volume"].as_f64().unwrap(), one), "{row}");
    let at = middles(&doc, uid);
    assert_eq!(at.len(), 4, "{at:?}");
    assert!(
        at.iter()
            .all(|p| near(p[0], 140.0) && p[2] > -1e-6 && p[2] < 30.0 + 1e-6)
    );
    // The members are as they were.
    assert!(history(&doc, "F1.b0").starts_with("box(F1"));
    assert!(history(&doc, "F2.b0").starts_with("box(F2"));

    // The rail's occurrence moved 100 up the post: the weld follows it,
    // as long.
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": rail,
               "transform": {"translation": [140, 0, 100]}}),
    );
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let row = &welds(&doc)["welds"][0];
    assert!(near(row["length"].as_f64().unwrap(), 120.0), "{row}");
    let moved = middles(&doc, uid);
    assert_eq!(moved.len(), 4, "{moved:?}");
    assert!(
        moved
            .iter()
            .all(|p| near(p[0], 140.0) && p[2] > 100.0 - 1e-6 && p[2] < 130.0 + 1e-6),
        "{moved:?}"
    );
    let mut lifted: Vec<[f64; 3]> = at.iter().map(|p| [p[0], p[1], p[2] + 100.0]).collect();
    let key = |p: &[f64; 3]| (p[1] * 1e3).round() as i64 * 1_000_000 + (p[2] * 1e3).round() as i64;
    lifted.sort_by_key(key);
    let mut sorted = moved.clone();
    sorted.sort_by_key(key);
    for (a, b) in lifted.iter().zip(&sorted) {
        assert!((0..3).all(|i| near(a[i], b[i])), "{lifted:?} {sorted:?}");
    }

    // Moved 10 off the post's face: the members no longer meet.
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": rail,
               "transform": {"translation": [150, 0, 0]}}),
    );
    assert_eq!(
        error(&doc, uid),
        "no edge of the part lies on the other part where this weld fits"
    );
}
