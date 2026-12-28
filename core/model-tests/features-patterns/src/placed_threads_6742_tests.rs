// SPDX-License-Identifier: MIT
//! The `threads` query where a pattern or mirror repeats a cosmetic Thread
//! feature alone (mitcad#6742), with the mock kernel: the thread goes on the
//! faces at its face's places, here the other holes of an earlier pattern of
//! the plain hole, whose names do not tell of it. The pattern keeps them, and
//! the query lists the thread on each, straight and tapering, and on the
//! copies of their body.
//!
//! The real kernel's: `tools/cli/placed-threads-test.py`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::{Axis, ConeFace, Cylinder};
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The block's top face (z = 20).
const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";
const WALL: &str = "F3:hole0.wall";
/// How far apart the four holes are along X, the first at x 8.
const APART: f64 = 12.0;

fn add(doc: &mut Document<MockKernel>, value: &Value) -> FeatureUid {
    let uid = doc
        .add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    uid
}

fn features(uids: &[&str]) -> Value {
    json!({"type": "features", "features": uids})
}

/// A Rectangular Pattern of `objects`: `quantity` along X, `distance` apart.
fn along(objects: &Value, quantity: u32, distance: f64) -> Value {
    json!({"type": "rectangular_pattern", "objects": objects,
           "direction1": {"axis": "x", "quantity": quantity, "distance": distance},
           "distance_type": "spacing"})
}

/// The Rectangular Pattern of feature `uid` alone over the four holes.
fn over_the_holes(uid: &str) -> Value {
    along(&features(&[uid]), 4, APART)
}

/// The Table Pattern of feature `uid` alone over the same places.
fn table_over_the_holes(doc: &mut Document<MockKernel>, uid: &str) -> Value {
    let rows = json!([[APART], [2.0 * APART], [3.0 * APART]]);
    let table = json!({"cmd": "set_table", "name": "Rows",
        "table": {"columns": [{"name": "X", "unit": "mm"}], "rows": rows}});
    doc.command(&table.to_string()).unwrap();
    json!({"type": "table_pattern", "objects": features(&[uid]), "table": "Rows",
           "placement": {"x": "X"}, "variables": {}})
}

/// The wall of the `k`th hole by its name: the copies are Pattern1's (F4).
fn hole(k: u32) -> String {
    if k == 0 {
        WALL.to_owned()
    } else {
        format!("F4:inst{k}({WALL})")
    }
}

fn x_of(k: u32) -> f64 {
    8.0 + APART * f64::from(k)
}

/// The cylinder `face` is: about (`x`, 20) up from z `from` to `to`.
fn wall(doc: &Document<MockKernel>, face: &str, x: f64, radius: f64, (from, to): (f64, f64)) {
    doc.kernel().face_cylinders.borrow_mut().insert(
        face.to_owned(),
        Cylinder {
            axis: Axis {
                origin: [x, 20.0, from],
                direction: [0.0, 0.0, 1.0],
            },
            radius,
            length: to - from,
            internal: true,
        },
    );
}

/// The 60 x 40 x 20 block with Hole1 (F3), `diameter` across, through it at
/// (8, 20), Pattern1 (F4) of the plain hole, four in all, and Thread1 (F5),
/// `thread`'s fields, on the first hole's wall.
fn threaded(diameter: f64, thread: &Value) -> Document<MockKernel> {
    let mut doc = block().doc;
    doc.kernel().measures_selections.set(true);
    doc.kernel().taper_takes_whole_face.set(true);
    for k in 0..4 {
        wall(&doc, &hole(k), x_of(k), diameter / 2.0, (0.0, 20.0));
    }
    add(
        &mut doc,
        &json!({"type": "hole", "diameter": diameter, "extent": {"type": "through_all"},
            "placement": {"type": "face", "body": "F2.b0", "face": TOP,
                          "points": [[8, 20, 20]]}}),
    );
    add(&mut doc, &over_the_holes("F3"));
    let mut feature = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": WALL}],
                             "location": "low_end"});
    for (key, value) in thread.as_object().unwrap() {
        feature[key] = value.clone();
    }
    assert_eq!(add(&mut doc, &feature), FeatureUid(5));
    doc
}

fn m10() -> Value {
    json!({"thread": {"designation": "M10", "class": "6H"}})
}

/// An Rc 3/4 thread, `length` long (None: over the whole face).
fn rc(length: Option<f64>) -> Value {
    let mut thread = json!({"thread": {"standard": "iso_taper", "designation": "Rc 3/4"},
                            "taper": true});
    if let Some(length) = length {
        thread["length"] = json!(length);
    }
    thread
}

/// The cosmetic threads the query lists.
fn threads(doc: &Document<MockKernel>) -> Vec<Value> {
    let query = json!({"query": "threads", "cosmetic": true}).to_string();
    serde_json::from_str(&doc.query(&query).unwrap()).unwrap()
}

/// The faces of the listed threads, in the order of their names.
fn faces(doc: &Document<MockKernel>) -> Vec<String> {
    let mut faces: Vec<String> = threads(doc)
        .iter()
        .map(|t| t["face"].as_str().unwrap().to_owned())
        .collect();
    faces.sort();
    faces
}

fn all_holes() -> Vec<String> {
    let mut all: Vec<String> = (0..4).map(hole).collect();
    all.sort();
    all
}

fn thread_on(doc: &Document<MockKernel>, face: &str) -> Value {
    let threads = threads(doc);
    threads
        .iter()
        .find(|t| t["face"] == face)
        .unwrap_or_else(|| panic!("no thread on {face}: {threads:?}"))
        .clone()
}

/// Checks that the thread on `face` is Thread1's, `designation`, about `x`
/// from z `from` to `to`.
fn assert_thread(
    doc: &Document<MockKernel>,
    face: &str,
    designation: &str,
    x: f64,
    (from, to): (f64, f64),
) {
    let thread = thread_on(doc, face);
    assert_eq!(thread["feature"], "F5", "{thread}");
    assert_eq!(thread["name"], "Thread1", "{thread}");
    assert_eq!(thread["designation"], designation, "{thread}");
    for (key, z) in [("start", from), ("end", to)] {
        let at: [f64; 3] = std::array::from_fn(|i| thread[key][i].as_f64().unwrap());
        assert!(
            (0..3).all(|i| (at[i] - [x, 20.0, z][i]).abs() < 1e-9),
            "{key} not at x {x}, z {z}: {thread}"
        );
    }
}

/// Checks that Thread1 is on the four holes, once each, from z `span.0` to
/// `span.1`.
fn assert_on_all(doc: &Document<MockKernel>, designation: &str, span: (f64, f64)) {
    assert_eq!(faces(doc), all_holes());
    for k in 0..4 {
        assert_thread(doc, &hole(k), designation, x_of(k), span);
    }
}

#[test]
fn a_pattern_of_a_thread_alone_lists_it_on_each_hole() {
    let mut doc = threaded(8.376, &m10());
    let first = threads(&doc);
    assert_eq!(faces(&doc), [WALL]);
    add(&mut doc, &over_the_holes("F5"));
    assert_on_all(&doc, "M10x1.5", (0.0, 20.0));
    // The original's entry is as it was.
    assert_eq!(threads(&doc)[0], first[0]);
}

#[test]
fn a_table_pattern_of_a_thread_alone_lists_it_on_each_hole() {
    let mut doc = threaded(8.376, &m10());
    let pattern = table_over_the_holes(&mut doc, "F5");
    add(&mut doc, &pattern);
    assert_on_all(&doc, "M10x1.5", (0.0, 20.0));
}

#[test]
fn a_mirror_of_a_thread_alone_lists_it_on_the_hole_there() {
    let mut doc = threaded(8.376, &m10());
    // The plane between the first hole and the second.
    add(
        &mut doc,
        &json!({"type": "mirror", "objects": features(&["F5"]),
                "plane": {"origin": [14, 0, 0], "normal": [1, 0, 0]}}),
    );
    let mut wanted = [hole(0), hole(1)];
    wanted.sort();
    assert_eq!(faces(&doc), wanted);
    assert_thread(&doc, &hole(1), "M10x1.5", x_of(1), (0.0, 20.0));
}

#[test]
fn a_patterned_threads_end_chamfers_are_the_patterns_own() {
    let mut thread = m10();
    thread["length"] = json!(8);
    thread["chamfer"] = json!("both");
    for compute in ["adjust", "optimized"] {
        let mut doc = threaded(8.376, &thread);
        let mut pattern = over_the_holes("F5");
        pattern["compute"] = json!(compute);
        add(&mut doc, &pattern);
        // The chamfer takes some of the 8 mm, on each hole alike.
        let end = thread_on(&doc, WALL)["end"][2].as_f64().unwrap();
        assert!(end < 7.9, "{compute}: {end}");
        assert_on_all(&doc, "M10x1.5", (0.0, end));
    }
}

#[test]
fn an_optimized_pattern_puts_a_thread_alone_on_each_hole_too() {
    // The thread makes no face to copy.
    let mut doc = threaded(8.376, &m10());
    let mut pattern = over_the_holes("F5");
    pattern["compute"] = json!("optimized");
    add(&mut doc, &pattern);
    assert_on_all(&doc, "M10x1.5", (0.0, 20.0));
}

#[test]
fn a_pattern_of_a_taper_thread_alone_lists_it_as_its_cones_were_cut() {
    for table in [false, true] {
        for (length, to) in [(None, 20.0), (Some(8.0), 8.0)] {
            let mut doc = threaded(22.0, &rc(length));
            let pattern = if table {
                table_over_the_holes(&mut doc, "F5")
            } else {
                over_the_holes("F5")
            };
            add(&mut doc, &pattern);
            // What the cones leave of the copies' walls lies past them.
            for k in 1..4 {
                wall(&doc, &hole(k), x_of(k), 11.0, (8.0, 20.0));
            }
            assert_on_all(&doc, "Rc 3/4", (0.0, to));
            for thread in threads(&doc) {
                assert_eq!(thread["taper_from_end"], false, "{thread}");
            }
        }
    }
}

#[test]
fn the_copies_of_the_body_have_the_patterned_threads() {
    let mut doc = threaded(8.376, &m10());
    add(&mut doc, &over_the_holes("F5"));
    let body = json!({"type": "bodies", "bodies": ["F2.b0"]});
    add(&mut doc, &along(&body, 2, 100.0));
    let mut wanted = all_holes();
    wanted.extend((0..4).map(|k| format!("F7:inst1({})", hole(k))));
    wanted.sort();
    assert_eq!(faces(&doc), wanted);

    // The holes patterned again without the thread: plain ones.
    doc.undo();
    add(&mut doc, &along(&features(&["F4"]), 2, 5.0));
    assert_eq!(faces(&doc), all_holes());
}

#[test]
fn a_moved_copy_and_a_derive_of_the_body_have_the_patterned_threads() {
    // As they have a Thread feature's own (mitcad#6635).
    let mut doc = threaded(8.376, &m10());
    add(&mut doc, &over_the_holes("F5"));
    add(
        &mut doc,
        &json!({"type": "move", "bodies": ["F2.b0"], "copy": true,
                "transform": {"type": "translate_xyz", "x": 100, "y": 0, "z": 0}}),
    );
    add(&mut doc, &json!({"type": "derive", "bodies": ["F7.b0"]}));
    let moved = |k: u32| format!("F7:inst1({})", hole(k));
    let mut wanted = all_holes();
    wanted.extend((0..4).map(moved));
    wanted.extend((0..4).map(|k| format!("F8:inst1({})", moved(k))));
    wanted.sort();
    assert_eq!(faces(&doc), wanted);
}

#[test]
fn a_copied_body_has_the_patterned_taper_thread_on_its_copied_cone() {
    let mut doc = threaded(22.0, &rc(None));
    add(&mut doc, &over_the_holes("F5"));
    let body = json!({"type": "bodies", "bodies": ["F2.b0"]});
    add(&mut doc, &along(&body, 2, 100.0));
    // The second hole's cone, 421 below its apex at z 0, and its copy.
    let cut = format!("F6:thread_taper({})#1", hole(1));
    for (face, x) in [
        (cut.clone(), x_of(1)),
        (format!("F7:inst1({cut})"), 100.0 + x_of(1)),
    ] {
        doc.kernel().face_cones.borrow_mut().insert(
            face,
            ConeFace {
                apex: [x, 20.0, 421.0],
                axis: [0.0, 0.0, -1.0],
                half_angle: (1.0_f64 / 32.0).atan(),
                internal: true,
            },
        );
    }
    let copy = format!("F7:inst1({})", hole(1));
    assert_thread(&doc, &copy, "Rc 3/4", 100.0 + x_of(1), (0.0, 20.0));
}

#[test]
fn a_thread_already_on_a_hole_is_listed_there_once() {
    // Pattern2 (F6) of the hole and its thread, a copy 6 along, then the
    // thread alone over the same places: listed as before.
    let mut doc = threaded(8.376, &m10());
    let copy = format!("F6:inst1({WALL})");
    wall(&doc, &copy, 14.0, 4.188, (0.0, 20.0));
    add(&mut doc, &along(&features(&["F3", "F5"]), 2, 6.0));
    let before = threads(&doc);
    assert_eq!(faces(&doc), [WALL.to_owned(), copy]);
    add(&mut doc, &along(&features(&["F5"]), 2, 6.0));
    assert_eq!(threads(&doc), before);
}

/// The four are listed on another body that the block was joined to, where
/// they were (mitcad#7252).
#[test]
fn threads_a_pattern_placed_are_listed_on_the_body_theirs_was_joined_to() {
    for (diameter, thread) in [(8.376, m10()), (22.0, rc(Some(8.0)))] {
        let mut doc = threaded(diameter, &thread);
        add(&mut doc, &over_the_holes("F5"));
        let mut before = threads(&doc);
        assert_eq!(before.len(), 4);
        let other = add(
            &mut doc,
            &json!({"type": "box", "plane": "xy", "corner": [60, 0], "length": 20, "width": 40,
                    "height": 20, "operation": "new_body"}),
        );
        let body = format!("{other}.b0");
        add(
            &mut doc,
            &json!({"type": "combine", "target": body, "tools": ["F2.b0"], "operation": "join"}),
        );
        for thread in &mut before {
            thread["body"] = json!(body);
        }
        assert_eq!(threads(&doc), before);
    }
}
