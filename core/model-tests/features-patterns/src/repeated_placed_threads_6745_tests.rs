// SPDX-License-Identifier: MIT
//! A mirror or pattern of a hole, its pattern, a Thread feature on the first
//! hole and the thread's own pattern (mitcad#6745), with the mock kernel: the
//! copied holes are named by the hole's pattern, the threads' copies by the
//! thread's, so a copy of the thread whose face no body has by its name goes
//! on the face at its place, and the `threads` query lists it there.
//!
//! The real kernel's: `tools/cli/repeated-placed-threads-test.py`.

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
/// Where the mirror's plane lies along X: the copies fall between the holes.
const PLANE: f64 = 29.0;
/// How far along X the outer pattern's copy is.
const ALONG: f64 = 6.0;

fn add(doc: &mut Document<MockKernel>, value: &Value) -> FeatureUid {
    let uid = doc
        .add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    uid
}

/// A Rectangular Pattern of the features: `quantity` along X, `distance`
/// apart.
fn along(uids: &[&str], quantity: u32, distance: f64) -> Value {
    json!({"type": "rectangular_pattern", "objects": {"type": "features", "features": uids},
           "direction1": {"axis": "x", "quantity": quantity, "distance": distance},
           "distance_type": "spacing"})
}

/// The mirror of the four features about the plane x = [`PLANE`].
fn mirror() -> Value {
    json!({"type": "mirror",
           "objects": {"type": "features", "features": ["F3", "F4", "F5", "F6"]},
           "plane": {"origin": [PLANE, 0, 0], "normal": [1, 0, 0]}})
}

/// The wall of the `k`th hole by its name: the copies are Pattern1's (F4).
fn hole(k: u32) -> String {
    if k == 0 {
        WALL.to_owned()
    } else {
        format!("F4:inst{k}({WALL})")
    }
}

/// The wall of its copy that the mirror or the outer pattern (F7) makes.
fn copy(k: u32) -> String {
    format!("F7:inst1({})", hole(k))
}

fn x_of(k: u32) -> f64 {
    8.0 + APART * f64::from(k)
}

/// Where the mirror puts the hole at `x`.
fn mirrored(x: f64) -> f64 {
    2.0 * PLANE - x
}

/// Where the outer pattern puts it.
fn moved(x: f64) -> f64 {
    x + ALONG
}

/// The cylinder `face` is: about (`x`, 20) up from z `from` to 20.
fn wall(doc: &Document<MockKernel>, face: &str, x: f64, radius: f64, from: f64) {
    doc.kernel().face_cylinders.borrow_mut().insert(
        face.to_owned(),
        Cylinder {
            axis: Axis {
                origin: [x, 20.0, from],
                direction: [0.0, 0.0, 1.0],
            },
            radius,
            length: 20.0 - from,
            internal: true,
        },
    );
}

/// The 60 x 40 x 20 block with Hole1 (F3), `diameter` across, through it at
/// (8, 20), Pattern1 (F4) of the hole, four in all, Thread1 (F5), `thread`'s
/// fields, on the first hole's wall, and Pattern2 (F6) of the thread alone
/// over the same places. The copies F7 will make lie where `to` puts them.
fn four_features(diameter: f64, thread: &Value, to: fn(f64) -> f64) -> Document<MockKernel> {
    let mut doc = block().doc;
    doc.kernel().measures_selections.set(true);
    doc.kernel().taper_takes_whole_face.set(true);
    for k in 0..4 {
        wall(&doc, &hole(k), x_of(k), diameter / 2.0, 0.0);
        wall(&doc, &copy(k), to(x_of(k)), diameter / 2.0, 0.0);
    }
    add(
        &mut doc,
        &json!({"type": "hole", "diameter": diameter, "extent": {"type": "through_all"},
            "placement": {"type": "face", "body": "F2.b0", "face": TOP,
                          "points": [[8, 20, 20]]}}),
    );
    add(&mut doc, &along(&["F3"], 4, APART));
    let mut feature = json!({"type": "thread", "faces": [{"body": "F2.b0", "face": WALL}],
                             "location": "low_end"});
    for (key, value) in thread.as_object().unwrap() {
        feature[key] = value.clone();
    }
    assert_eq!(add(&mut doc, &feature), FeatureUid(5));
    assert_eq!(add(&mut doc, &along(&["F5"], 4, APART)), FeatureUid(6));
    doc
}

fn m10() -> Value {
    json!({"thread": {"designation": "M10", "class": "6H"}})
}

/// Adds F7, which must leave no copy of a feature out.
fn repeat(doc: &mut Document<MockKernel>, value: &Value) {
    let uid = add(doc, value);
    assert_eq!(uid, FeatureUid(7));
    let left_out: Vec<&String> = doc
        .warnings(uid)
        .iter()
        .filter(|w| w.contains("is not repeated"))
        .collect();
    assert!(left_out.is_empty(), "{left_out:?}");
}

/// The cosmetic threads the query lists.
fn threads(doc: &Document<MockKernel>) -> Vec<Value> {
    let query = json!({"query": "threads", "cosmetic": true}).to_string();
    serde_json::from_str(&doc.query(&query).unwrap()).unwrap()
}

/// Checks that the query lists Thread1, `designation`, on the four holes and
/// their four copies, once each, from z 0 to `up`, about each hole's axis.
fn assert_on_all(doc: &Document<MockKernel>, designation: &str, up: f64, to: fn(f64) -> f64) {
    let threads = threads(doc);
    let mut listed: Vec<&str> = threads
        .iter()
        .map(|t| t["face"].as_str().unwrap())
        .collect();
    listed.sort_unstable();
    let mut wanted: Vec<String> = (0..4).flat_map(|k| [hole(k), copy(k)]).collect();
    wanted.sort();
    assert_eq!(listed, wanted);
    for k in 0..4 {
        for (face, x) in [(hole(k), x_of(k)), (copy(k), to(x_of(k)))] {
            let thread = threads.iter().find(|t| t["face"] == *face).unwrap();
            assert_eq!(thread["feature"], "F5", "{thread}");
            assert_eq!(thread["designation"], designation, "{thread}");
            for (key, z) in [("start", 0.0), ("end", up)] {
                let at: [f64; 3] = std::array::from_fn(|i| thread[key][i].as_f64().unwrap());
                assert!(
                    (0..3).all(|i| (at[i] - [x, 20.0, z][i]).abs() < 1e-9),
                    "{key} not at x {x}, z {z}: {thread}"
                );
            }
        }
    }
}

#[test]
fn a_mirror_of_a_hole_its_pattern_its_thread_and_the_threads_pattern_threads_every_copy() {
    // (Optimized copies the holes and puts the thread on them after that: it
    // makes no faces to copy.)
    for compute in ["adjust", "identical", "optimized"] {
        let mut doc = four_features(8.376, &m10(), mirrored);
        let mut value = mirror();
        value["compute"] = json!(compute);
        repeat(&mut doc, &value);
        assert_on_all(&doc, "M10x1.5", 20.0, mirrored);
    }
}

#[test]
fn a_pattern_of_the_four_features_threads_every_copy() {
    let mut doc = four_features(8.376, &m10(), moved);
    repeat(&mut doc, &along(&["F3", "F4", "F5", "F6"], 2, ALONG));
    assert_on_all(&doc, "M10x1.5", 20.0, moved);
}

#[test]
fn a_mirror_of_the_four_features_cuts_a_taper_threads_cone_into_every_copy() {
    // Over the whole face, whose cone takes all of it, and 8 mm of it.
    for (length, up) in [(None, 20.0), (Some(8.0), 8.0)] {
        let mut thread = json!({"thread": {"standard": "iso_taper", "designation": "Rc 3/4"},
                                "taper": true});
        if let Some(length) = length {
            thread["length"] = json!(length);
        }
        let mut doc = four_features(22.0, &thread, mirrored);
        repeat(&mut doc, &mirror());
        // The first hole's cone, its apex 421 above z 0, and its copy's.
        let first = format!("F7:thread_taper({})#1", copy(0));
        for (face, x) in [
            (format!("F5:thread_taper({WALL})#1"), x_of(0)),
            (first, mirrored(x_of(0))),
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
        // What the cones leave of the walls lies past them.
        for k in 1..4 {
            wall(&doc, &hole(k), x_of(k), 11.0, 8.0);
            wall(&doc, &copy(k), mirrored(x_of(k)), 11.0, 8.0);
        }
        assert_on_all(&doc, "Rc 3/4", up, mirrored);
    }
}

#[test]
fn a_mirror_of_the_four_features_cuts_a_modelled_thread_into_every_copy() {
    let mut thread = m10();
    thread["modeled"] = json!(true);
    let mut doc = four_features(8.376, &thread, mirrored);
    let before = doc.kernel().specs.borrow().len();
    repeat(&mut doc, &mirror());
    let specs = doc.kernel().specs.borrow();
    let made: Vec<&String> = specs[before..]
        .iter()
        .filter(|s| s.starts_with("thread "))
        .collect();
    let mut cut: Vec<&str> = made
        .iter()
        .filter_map(|s| s["thread ".len()..].split_once(" pitch "))
        .flat_map(|(faces, _)| faces.split(','))
        .collect();
    cut.sort_unstable();
    let mut wanted: Vec<String> = (0..4).map(copy).collect();
    wanted.sort();
    assert_eq!(cut, wanted, "{made:?}");
    // A mirror's image of a modelled thread turns the other way.
    assert!(made.iter().all(|s| s.contains("right false")), "{made:?}");
}
