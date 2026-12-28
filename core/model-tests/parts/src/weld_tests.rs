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
//! occurrence when it moves (mitcad#2745); grooves along a rolled tube's own
//! seam, open and closed, and across the gap between two plates
//! (mitcad#6562). The volumes, and a weld along a
//! spline edge, are checked with OCCT in `cli.weld`
//! (`tools/cli/tests/weld.json`).

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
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

/// A body's name in the `bodies` query.
fn name_of(doc: &Document<MockKernel>, uid: &str) -> String {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == uid)
        .unwrap_or_else(|| panic!("no body {uid}"))["name"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_fillets_two_legs_and_penetration() {
    // The reported fillet (mitcad#6571): z1 = 6 up the stem, z2 = 4 along
    // the wall, s = 1 under the stem.
    let mut doc = tee();
    let uid = add(
        &mut doc,
        weld("fillet", 6.0, json!({"leg2": 4, "penetration": 1})),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let row = &welds(&doc)["welds"][0];
    assert_eq!(row["size"], 6.0);
    assert_eq!(row["leg2"], 4.0);
    assert_eq!(row["penetration"], 1.0);
    assert!(near(row["corner"].as_f64().unwrap(), 90.0), "{row}");
    // A triangle 4 + 1 wide and 6 high, on both sides of the stem.
    assert!(near(row["section"].as_f64().unwrap(), 15.0), "{row}");
    assert!(near(row["volume"].as_f64().unwrap(), 3000.0), "{row}");
    // What reaches under the stem is taken out of it; the wall stays.
    assert!(history(&doc, "F2.b0").starts_with("cut(box(F2"));
    assert!(history(&doc, "F1.b0").starts_with("box(F1"));
    assert_eq!(body_uids(&doc), ["F1.b0", "F2.b0", "F3.b0"]);

    // Without a penetration the parts are as they were; a cosmetic bead
    // never changes them.
    for more in [
        json!({"leg2": 4}),
        json!({"leg2": 4, "penetration": 1, "bead": "cosmetic"}),
    ] {
        let mut doc = tee();
        let uid = add(&mut doc, weld("fillet", 6.0, more)).unwrap();
        assert_eq!(status(&doc, uid), FeatureStatus::Ok);
        assert!(history(&doc, "F2.b0").starts_with("box(F2"));
    }

    // Through the stem, 10 thick: refused in words.
    let mut doc = tee();
    let deep = add(
        &mut doc,
        weld(
            "fillet",
            6.0,
            json!({"penetration": 11, "edges": ["E{F2:side0|F2:side1}"]}),
        ),
    )
    .unwrap();
    assert_eq!(
        error(&doc, deep),
        "the weld's penetration reaches out of the part"
    );
}

#[test]
fn a_weld_saved_with_one_leg_or_an_included_angle_reads_as_before() {
    let mut doc = tee();
    add(&mut doc, weld("fillet", 5.0, json!({}))).unwrap();
    let row = &welds(&doc)["welds"][0];
    assert_eq!(
        (&row["leg2"], &row["penetration"]),
        (&json!(5.0), &json!(0.0))
    );
    assert!(near(row["section"].as_f64().unwrap(), 12.5), "{row}");
    // Its definition gets no new fields.
    let feature = query(&doc, json!({"query": "feature", "uid": "F3"}));
    for key in [
        "leg2",
        "penetration",
        "bevel1",
        "bevel2",
        "root_gap1",
        "root_gap2",
    ] {
        assert!(!feature.to_string().contains(key), "{key}: {feature}");
    }
    // A groove saved with its included angle: half of it in each part.
    let mut doc = boxes(&[
        ([0.0, -50.0], [100.0, 100.0, 10.0]),
        ([-100.0, -50.0], [100.0, 100.0, 10.0]),
    ]);
    add(
        &mut doc,
        weld(
            "groove",
            6.0,
            json!({"edges": ["E{F2:side1|F2:top}"], "angle": "90 deg"}),
        ),
    )
    .unwrap();
    let row = &welds(&doc)["welds"][0];
    for (key, degrees) in [("angle", 90.0), ("bevel1", 45.0), ("bevel2", 45.0)] {
        assert!(near(row[key].as_f64().unwrap(), degrees), "{key}: {row}");
    }
    // An even V 6 deep and 12 wide.
    assert!(near(row["section"].as_f64().unwrap(), 36.0), "{row}");
}

#[test]
fn a_solid_welds_body_is_named_weld_body() {
    let mut doc = tee();
    // A cosmetic bead makes no body and takes no number.
    add(&mut doc, weld("fillet", 5.0, json!({"bead": "cosmetic"}))).unwrap();
    add(
        &mut doc,
        weld("fillet", 5.0, json!({"edges": ["E{F2:side0|F2:side1}"]})),
    )
    .unwrap();
    add(
        &mut doc,
        weld("fillet", 5.0, json!({"edges": ["E{F2:side1|F2:side2}"]})),
    )
    .unwrap();
    add(
        &mut doc,
        json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [500, 0],
               "length": 10, "width": 10, "height": 10, "operation": "new_body"}),
    )
    .unwrap();
    // The beads and the other bodies are numbered together.
    let names = |doc: &Document<MockKernel>| {
        body_uids(doc)
            .iter()
            .map(|uid| name_of(doc, uid))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&doc),
        ["Body1", "Body2", "WeldBody3", "WeldBody4", "Body5"]
    );
    // A renamed one keeps its name, and so do the others.
    command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": "F4.b0", "name": "Seam"}),
    );
    assert_eq!(name_of(&doc, "F4.b0"), "Seam");
    assert_eq!(name_of(&doc, "F5.b0"), "WeldBody4");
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
    // Half of it on each side of the joint (mitcad#6702).
    assert_eq!([&row["root_gap1"], &row["root_gap2"]], [1.0, 1.0]);
    assert_eq!(row["bevel1"], row["bevel2"]);
    assert!(near(row["bevel1"].as_f64().unwrap(), 30.0), "{row}");
    // The reported groove (mitcad#6571): 8 deep, 30 degrees in the plate
    // whose edge is welded and 15 in the other.
    let mut doc = boxes(&[
        ([0.0, -50.0], [100.0, 100.0, 10.0]),
        ([-100.0, -50.0], [100.0, 100.0, 10.0]),
    ]);
    let uid = add(
        &mut doc,
        weld(
            "groove",
            8.0,
            json!({"edges": ["E{F2:side1|F2:top}"], "bevel1": "30 deg", "bevel2": "15 deg"}),
        ),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let section = 8.0 * (30f64.to_radians().tan() + 15f64.to_radians().tan()) * 8.0 / 2.0;
    let row = &welds(&doc)["welds"][0];
    assert!(near(row["section"].as_f64().unwrap(), section), "{row}");
    assert!(near(row["angle"].as_f64().unwrap(), 45.0), "{row}");
    assert!(near(row["bevel1"].as_f64().unwrap(), 30.0), "{row}");
    assert!(near(row["bevel2"].as_f64().unwrap(), 15.0), "{row}");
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

/// The butt joint of the groove tests with a groove weld on it: the only
/// extrusion's text (its section and place) and the weld's row.
fn butt_groove(size: f64, more: Value) -> (String, Value) {
    let mut doc = boxes(&[
        ([0.0, -50.0], [100.0, 100.0, 10.0]),
        ([-100.0, -50.0], [100.0, 100.0, 10.0]),
    ]);
    let mut def = weld("groove", size, more);
    def["edges"] = json!(["E{F2:side1|F2:top}"]);
    let uid = add(&mut doc, def).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert!(history(&doc, "F1.b0").starts_with("cut(box(F1"));
    assert!(history(&doc, "F2.b0").starts_with("cut(box(F2"));
    let extrusions = specs(&doc);
    assert_eq!(extrusions.len(), 1, "{extrusions:?}");
    let row = welds(&doc)["welds"][0].clone();
    (extrusions[0].clone(), row)
}

#[test]
fn a_grooves_root_gaps_on_each_side_of_the_joint() {
    // The reported sizes (mitcad#6702): 8 deep, 30 and 15 degrees, g1 = 1
    // and g2 = 2: the root 3 wide.
    let bevels = json!({"bevel1": "30 deg", "bevel2": "15 deg", "root_gap1": 1, "root_gap2": 2});
    let (_, row) = butt_groove(8.0, bevels);
    let opens = 8.0 * (30f64.to_radians().tan() + 15f64.to_radians().tan());
    let section = (3.0 + opens + 3.0) / 2.0 * 8.0;
    assert!(near(row["section"].as_f64().unwrap(), section), "{row}");
    assert_eq!(row["root_gap"], 3.0);
    assert_eq!([&row["root_gap1"], &row["root_gap2"]], [1.0, 2.0]);
    // One side only.
    let (_, row) = butt_groove(8.0, json!({"root_gap2": 2}));
    assert_eq!([&row["root_gap1"], &row["root_gap2"]], [0.0, 2.0]);
    // A design saved with one root gap of 2 has the same bead and
    // preparation as g1 = g2 = 1.
    let (old, old_row) = butt_groove(6.0, json!({"root_gap": 2}));
    let (new, new_row) = butt_groove(6.0, json!({"root_gap1": 1, "root_gap2": 1}));
    assert_eq!(old, new);
    assert_eq!(old_row, new_row);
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
            weld(
                "groove",
                5.0,
                json!({"bevel1": "90 deg", "bevel2": "30 deg"}),
            ),
            "each bevel angle of the groove must be from 0 to 85 degrees",
        ),
        (
            weld("groove", 5.0, json!({"root_gap1": 1, "root_gap2": -1})),
            "the groove's root gap must not be negative",
        ),
        (
            weld("groove", 5.0, json!({"root_gap1": 600, "root_gap2": 600})),
            "the groove's root gap must be at most 1000 mm",
        ),
        (
            weld("fillet", 5.0, json!({"root_gap1": 1})),
            "only a groove weld has a root gap",
        ),
        (
            weld("groove", 5.0, json!({"root_gap": 2, "root_gap1": 1})),
            "a groove weld has either one root gap or a root gap on each side",
        ),
        (
            weld("fillet", 5.0, json!({"leg2": 0})),
            "the weld's second leg must be greater than zero",
        ),
        (
            weld("fillet", 5.0, json!({"penetration": -1})),
            "the weld's penetration must be from 0 to 1000 mm",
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

// Grooves along a seam and across a gap (mitcad#6562).

/// A square tube 40 x 40 with a 4 mm wall, 100 long, rolled of sheet: open
/// along the middle of its top (y = 40) between two lips `mouth` apart
/// outside and `bore` inside. Returns the document (the tube F2.b0) and its
/// edges at the mouth, on the left lip and on the right.
fn rolled(mouth: f64, bore: f64) -> (Document<MockKernel>, [String; 2]) {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().prism_profiles.set(true);
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let (m, b) = (mouth / 2.0, bore / 2.0);
    // Counter-clockwise from the right lip's outer corner.
    let corners = [
        [20.0 + m, 40.0],
        [20.0 + b, 36.0],
        [36.0, 36.0],
        [36.0, 4.0],
        [4.0, 4.0],
        [4.0, 36.0],
        [20.0 - b, 36.0],
        [20.0 - m, 40.0],
        [0.0, 40.0],
        [0.0, 0.0],
        [40.0, 0.0],
        [40.0, 40.0],
    ];
    let n = corners.len();
    let mut points: Vec<Value> = vec![json!(corners[0])];
    let mut lines: Vec<String> = Vec::new();
    for i in 0..n {
        let end = if i + 1 < n {
            json!(corners[i + 1])
        } else {
            points[0].clone()
        };
        let made = command(
            &mut doc,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": points[i], "end": end}),
        );
        // The new points in order, then the line.
        let ids = made["entities"].as_array().unwrap().clone();
        if i == 0 {
            points[0] = ids[0].clone();
        }
        if i + 1 < n {
            points.push(ids[ids.len() - 2].clone());
        }
        lines.push(ids[ids.len() - 1].as_str().unwrap().to_owned());
    }
    let sketch = query(&doc, json!({"query": "sketch", "uid": "F1"}));
    assert_eq!(sketch["regions"].as_array().unwrap().len(), 1, "{sketch}");
    add(
        &mut doc,
        json!({"type": "extrude",
               "profiles": [{"sketch": "F1", "region": sketch["regions"][0]["key"]}],
               "extent": {"type": "distance", "distance": 100}, "operation": "new_body"}),
    )
    .unwrap();
    doc.kernel().specs.borrow_mut().clear();
    let side = |i: usize| {
        let (before, after) = (&lines[(i + n - 1) % n], &lines[(i + 1) % n]);
        format!("F2:side({}[{before},{after}])", lines[i])
    };
    let edge = |i: usize, j: usize| {
        let name: EdgeName = format!("E{{{}|{}}}", side(i), side(j)).parse().unwrap();
        EdgeName::new(name.faces()[0].clone(), name.faces()[1].clone()).to_string()
    };
    (doc, [edge(6, 7), edge(11, 0)])
}

/// A groove along the tube's own seam, with `more`.
fn seam(size: f64, more: Value) -> Value {
    let mut def = json!({"type": "weld", "kind": "groove", "body": "F2.b0", "other": "F2.b0",
                         "size": size});
    for (key, value) in more.as_object().unwrap() {
        def[key] = value.clone();
    }
    def
}

/// The area of a 60° groove `depth` deep whose root is `root` wide.
fn vee(depth: f64, root: f64) -> f64 {
    (root + depth * 30f64.to_radians().tan()) * depth
}

#[test]
fn a_rolled_tubes_open_seam_is_welded_across_its_gap() {
    // The lips 4 apart, then opening outwards as a round tube's do, a little
    // and so much that a line square to one passes over the other's edge.
    for (mouth, bore) in [
        (4.0, 4.0),
        (4.05, 4.0),
        (4.2424, 4.0),
        (6.0, 4.0),
        (7.0, 4.0),
    ] {
        let (mut doc, [left, _]) = rolled(mouth, bore);
        let uid = add(&mut doc, seam(4.0, json!({}))).unwrap();
        assert_eq!(status(&doc, uid), FeatureStatus::Ok, "{mouth}");
        // One bead along the tube, a body of its own, its preparation cut
        // from the tube once.
        let extrusions = specs(&doc);
        assert_eq!(extrusions.len(), 1, "{extrusions:?}");
        assert!(extrusions[0].contains("distance 100 taper 0"));
        assert_eq!(body_uids(&doc), ["F2.b0", "F3.b0"]);
        assert!(history(&doc, "F2.b0").starts_with("cut(prism(F2"));
        // Found on the outside, not in the bore, its root as wide as the
        // lips are apart at the groove's depth.
        let row = &welds(&doc)["welds"][0];
        assert_eq!(row["edges"], json!([left]), "{row}");
        assert_eq!(row["parts"].as_array().unwrap().len(), 1, "{row}");
        assert!(near(row["length"].as_f64().unwrap(), 100.0), "{row}");
        let section = vee(4.0, 4.0);
        assert!(
            (row["section"].as_f64().unwrap() - section).abs() < 1e-5,
            "{row}"
        );
        assert!(
            (row["volume"].as_f64().unwrap() - 100.0 * section).abs() < 1e-3,
            "{row}"
        );
    }
}

#[test]
fn a_seams_groove_stands_midway_and_reaches_into_both_lips() {
    let (mut doc, _) = rolled(4.0, 4.0);
    let uid = add(&mut doc, seam(4.0, json!({"bead": "cosmetic"}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // The outline's lines along the tube: the mouth's corners 2 + 4 tan 30°
    // either side of the seam's middle (x = 20), the root's at the lips.
    let runs = doc.feature_inputs(uid).unwrap().weld.clone().unwrap();
    let mut corners: Vec<[f64; 2]> = runs
        .bead
        .iter()
        .filter(|line| line.len() == 2)
        .map(|line| [line[0][0], line[0][1]])
        .collect();
    corners.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mouth = 2.0 + 4.0 * 30f64.to_radians().tan();
    let expected = [
        [20.0 - mouth, 40.0],
        [18.0, 36.0],
        [22.0, 36.0],
        [20.0 + mouth, 40.0],
    ];
    assert_eq!(corners.len(), 4, "{corners:?}");
    for (got, wanted) in corners.iter().zip(&expected) {
        assert!(
            near(got[0], wanted[0]) && near(got[1], wanted[1]),
            "{corners:?}"
        );
    }
    // The tube as it was.
    assert!(history(&doc, "F2.b0").starts_with("prism(F2"));
}

#[test]
fn a_closed_seam_is_a_plain_v() {
    let (mut doc, [left, _]) = rolled(0.01, 0.01);
    let uid = add(&mut doc, seam(3.0, json!({}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert!(history(&doc, "F2.b0").starts_with("cut(prism(F2"));
    let row = &welds(&doc)["welds"][0];
    assert_eq!(row["edges"], json!([left]), "{row}");
    assert!(
        near(row["section"].as_f64().unwrap(), vee(3.0, 0.01)),
        "{row}"
    );
}

#[test]
fn a_seams_picks_sides_and_root_gap() {
    // Picked on both its lips, as a person marks a seam: one weld.
    let (mut doc, [left, right]) = rolled(4.0, 4.0);
    let uid = add(&mut doc, seam(4.0, json!({"edges": [right, left]}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let row = &welds(&doc)["welds"][0];
    assert_eq!(row["edges"], json!([right]), "{row}");
    assert!(near(row["section"].as_f64().unwrap(), vee(4.0, 4.0)));
    // Both sides: a V from the outside and one from the bore.
    let (mut doc, _) = rolled(4.0, 4.0);
    let uid = add(&mut doc, seam(2.0, json!({"side": "both"}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let row = &welds(&doc)["welds"][0];
    assert_eq!(row["joints"], 2, "{row}");
    assert!(near(row["section"].as_f64().unwrap(), vee(2.0, 4.0)));
    // A root gap wider than the seam opens the groove to it.
    let (mut doc, _) = rolled(4.0, 4.0);
    let uid = add(&mut doc, seam(4.0, json!({"root_gap": 6}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let row = &welds(&doc)["welds"][0];
    assert!(near(row["section"].as_f64().unwrap(), vee(4.0, 6.0)));
    // Root gaps that differ on the two sides (mitcad#6702): the root as wide
    // as both, or as the seam where that is wider.
    for (gap1, gap2, root) in [(2, 4, 6.0), (0, 6, 6.0), (1, 2, 4.0)] {
        let (mut doc, _) = rolled(4.0, 4.0);
        let gaps = json!({"root_gap1": gap1, "root_gap2": gap2});
        let uid = add(&mut doc, seam(4.0, gaps)).unwrap();
        assert_eq!(status(&doc, uid), FeatureStatus::Ok);
        let row = &welds(&doc)["welds"][0];
        assert!(
            near(row["section"].as_f64().unwrap(), vee(4.0, root)),
            "{row}"
        );
    }
    // A square groove as wide as the gap fills it and cuts nothing.
    let (mut doc, _) = rolled(4.0, 4.0);
    let uid = add(&mut doc, seam(4.0, json!({"angle": 0}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let row = &welds(&doc)["welds"][0];
    assert!(near(row["section"].as_f64().unwrap(), 16.0), "{row}");
    assert!(history(&doc, "F2.b0").starts_with("prism(F2"));
}

#[test]
fn one_part_is_refused_without_a_seam_and_by_the_other_kinds() {
    // A plain plate has no seam.
    let mut doc = tee();
    let uid = add(&mut doc, seam(5.0, json!({}))).unwrap();
    assert_eq!(error(&doc, uid), "no seam of the part fits this groove");
    let uid = add(
        &mut doc,
        seam(5.0, json!({"edges": ["E{F2:side0|F2:side1}"]})),
    )
    .unwrap();
    assert_eq!(
        error(&doc, uid),
        "no face of the part faces the edge across a seam"
    );
    // A groove deeper than the wall.
    let (mut doc, _) = rolled(4.0, 4.0);
    let uid = add(&mut doc, seam(5.0, json!({}))).unwrap();
    assert_eq!(
        error(&doc, uid),
        "no seam of the part fits this groove: the groove is deeper than the parts"
    );
    // The other kinds need two parts, also on a part with a seam.
    for kind in ["fillet", "spot", "stake"] {
        let refused = add(
            &mut doc,
            json!({"type": "weld", "kind": kind, "body": "F2.b0", "other": "F2.b0", "size": 3}),
        )
        .expect_err(kind);
        let words = "the weld needs two different parts";
        assert!(refused.to_string().contains(words), "{kind}: {refused}");
    }
}

/// Two plates 100 x 100 x 10 end to end, `gap` apart.
fn plates_apart(gap: f64) -> Document<MockKernel> {
    boxes(&[
        ([gap, -50.0], [100.0, 100.0, 10.0]),
        ([-100.0, -50.0], [100.0, 100.0, 10.0]),
    ])
}

#[test]
fn plates_apart_by_a_root_gap_are_welded_across_it() {
    let mut doc = plates_apart(3.0);
    let uid = add(&mut doc, weld("groove", 6.0, json!({}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert!(history(&doc, "F1.b0").starts_with("cut(box(F1"));
    assert!(history(&doc, "F2.b0").starts_with("cut(box(F2"));
    let row = &welds(&doc)["welds"][0];
    assert_eq!(row["parts"].as_array().unwrap().len(), 2, "{row}");
    assert!(near(row["length"].as_f64().unwrap(), 100.0), "{row}");
    assert!(
        near(row["section"].as_f64().unwrap(), vee(6.0, 3.0)),
        "{row}"
    );
    // A fillet still needs the parts to meet.
    let mut doc = plates_apart(3.0);
    let uid = add(&mut doc, weld("fillet", 5.0, json!({}))).unwrap();
    assert_eq!(
        error(&doc, uid),
        "no edge of the part lies on the other part where this weld fits"
    );
    // Out of line, the welded plate 1 higher: nothing of the other plate
    // faces its top edge.
    let mut doc = boxes(&[
        ([3.0, -50.0], [100.0, 100.0, 10.0]),
        ([-100.0, -50.0], [100.0, 100.0, 11.0]),
    ]);
    let edges = json!(["E{F2:side1|F2:top}"]);
    let uid = add(&mut doc, weld("groove", 6.0, json!({"edges": edges}))).unwrap();
    assert_eq!(error(&doc, uid), "the edge does not lie on the other part");
    // Far apart: only across a root gap as wide.
    let edges = json!(["E{F2:side1|F2:top}"]);
    let mut doc = plates_apart(20.0);
    let uid = add(&mut doc, weld("groove", 6.0, json!({"edges": edges}))).unwrap();
    assert_eq!(
        error(&doc, uid),
        "the gap at the edge is too wide for this groove; to weld across it, make the root gap \
         as wide as the gap"
    );
    let mut doc = plates_apart(20.0);
    let wide = json!({"edges": edges, "root_gap": 20});
    let uid = add(&mut doc, weld("groove", 6.0, wide)).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let row = &welds(&doc)["welds"][0];
    assert!(near(row["section"].as_f64().unwrap(), vee(6.0, 20.0)));
}

/// Two plates as [`plates_apart`], each the body of a component of its own:
/// the right one (F1.b0) placed at x = `gap`, the left one (F2.b0) at
/// x = -100. Returns the document and the right and the left occurrence.
fn plates_placed(gap: f64) -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.copies_by_bounds.set(true);
    let mut placed = Vec::new();
    for (name, x) in [("Right", gap), ("Left", -100.0)] {
        let made = command(
            &mut doc,
            json!({"cmd": "create_component", "name": name,
                   "transform": {"translation": [x, 0, 0]}}),
        );
        placed.push(made["occurrence"].as_str().unwrap().to_owned());
        add(
            &mut doc,
            json!({"type": "box", "plane": {"type": "origin", "plane": "xy"},
                   "corner": [0, -50], "length": 100, "width": 100, "height": 10,
                   "operation": "new_body"}),
        )
        .unwrap();
        command(
            &mut doc,
            json!({"cmd": "activate_component", "component": "C0"}),
        );
    }
    let left = placed.pop().unwrap();
    let right = placed.pop().unwrap();
    (doc, right, left)
}

#[test]
fn a_square_groove_fills_the_gap_between_two_components() {
    let (mut doc, right, left) = plates_placed(3.0);
    let links = json!({"F2.b0": {"source": left}, "F1.b0": {"source": right}});
    let square = json!({"angle": 0, "root_gap": 3, "links": links});
    let uid = add(&mut doc, weld("groove", 6.0, square)).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let section = |doc: &Document<MockKernel>| {
        let row = &welds(doc)["welds"][0];
        assert!(near(row["length"].as_f64().unwrap(), 100.0), "{row}");
        row["section"].as_f64().unwrap()
    };
    assert!(near(section(&doc), 18.0), "{}", section(&doc));
    // Its bead is a body, and the plates are as they were.
    assert!(body_uids(&doc).contains(&format!("{uid}.b0")));
    for plate in ["F1.b0", "F2.b0"] {
        assert!(history(&doc, plate).starts_with("box("), "{plate}");
    }
    // The plates farther apart: the bead fills the wider gap.
    let place = |doc: &mut Document<MockKernel>, x: f64| {
        command(
            doc,
            json!({"cmd": "set_occurrence_transform", "occurrence": right,
                   "transform": {"translation": [x, 0, 0]}}),
        );
    };
    place(&mut doc, 4.0);
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert!(near(section(&doc), 24.0), "{}", section(&doc));
    // Nearer than the root gap it would cut into them.
    let words = "a solid groove weld cuts its preparation into both parts, so both must be parts \
                 of the weld's own component";
    place(&mut doc, 2.0);
    assert_eq!(error(&doc, uid), words);
    // Without a root gap of its own it is as wide as they are apart, nearer
    // too (mitcad#7511); where they meet there is nothing to fill.
    let follows = weld("groove", 6.0, json!({"angle": 0, "links": links}));
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": follows}),
    );
    assert!(near(section(&doc), 12.0), "{}", section(&doc));
    place(&mut doc, 1.0);
    assert!(near(section(&doc), 6.0), "{}", section(&doc));
    place(&mut doc, 0.0);
    let none = "no edge of the part lies on the other part where this weld fits: a square groove \
                (an angle of 0) needs a root gap";
    assert_eq!(error(&doc, uid), none);
    // So does a V, which is drawn only.
    let (mut doc, right, left) = plates_placed(3.0);
    let links = json!({"F2.b0": {"source": left}, "F1.b0": {"source": right}});
    let vee = json!({"root_gap": 3, "links": links});
    let uid = add(&mut doc, weld("groove", 6.0, vee.clone())).unwrap();
    assert_eq!(error(&doc, uid), words);
    let mut drawn = vee;
    drawn["bead"] = json!("cosmetic");
    let uid = add(&mut doc, weld("groove", 6.0, drawn)).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
}
