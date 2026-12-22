// SPDX-License-Identifier: MIT
//! A thread's fit to its face (mitcad#1262), with the mock kernel: a size
//! far from the face's diameter and a modelled thread that cuts through
//! the wall behind its face are warnings on the result, which is kept.
//! The material behind the faces is the mock's tube
//! (`MockKernel::tube_bore`): a bore about the rod's axis.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

/// The rod's round face: circle c1 extruded by Extrude1 (F2).
const SIDE: &str = "F2:side(c1)";
/// The wall of Hole1 (F3) through the rod.
const BORE: &str = "F3:hole0.wall";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn status(doc: &Document<MockKernel>, uid: u64) -> FeatureStatus {
    doc.status(FeatureUid(uid)).cloned().expect("recomputed")
}

fn warnings(doc: &Document<MockKernel>, uid: u64) -> Vec<String> {
    doc.warnings(FeatureUid(uid)).to_vec()
}

/// The rod's shape history: the thread's result kept in it.
fn history(doc: &Document<MockKernel>) -> String {
    doc.body_shape(BodyUid::new(FeatureUid(2), 0))
        .unwrap()
        .history
        .clone()
}

/// A rod of `diameter` 9 long (Sketch1 F1, Extrude1 F2), with a hole of
/// `hole` through it (Hole1 F3) when given.
fn rod(diameter: f64, hole: Option<f64>) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": diameter}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1}"}],
               "extent": {"type": "distance", "distance": 9}, "operation": "new_body"}}),
    );
    if let Some(hole) = hole {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "hole",
                   "placement": {"type": "plane", "plane": "xy", "points": [[0, 0, 0]]},
                   "diameter": hole, "flip": true,
                   "extent": {"type": "distance", "depth": 9}}}),
        );
        assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    }
    doc
}

/// Adds a thread of `thread` on `face`, `modeled` or cosmetic: its uid.
fn add_thread(doc: &mut Document<MockKernel>, face: &str, thread: Value, modeled: bool) -> u64 {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "thread",
               "faces": [{"body": "F2.b0", "face": face}],
               "thread": thread, "modeled": modeled}}),
    );
    let uid = added["uid"]
        .as_str()
        .and_then(|u| u.strip_prefix('F'))
        .and_then(|u| u.parse().ok())
        .unwrap_or_else(|| panic!("no uid in {added}"));
    assert_eq!(status(doc, uid), FeatureStatus::Ok, "{added}");
    uid
}

#[test]
fn a_thread_far_from_its_face_that_cuts_through_the_wall_warns_and_is_kept() {
    // The ticket's ring: Ø87.1 outside, a Ø80.1 bore, a wall of 3.5 mm.
    // M80x2 cuts the face down to its profile, its root (Ø77.835) inside
    // the bore: the ring is gone along the thread, and the thread says so.
    let mut doc = rod(87.1, None);
    doc.kernel().tube_bore.set(Some(80.1 / 2.0));
    let uid = add_thread(
        &mut doc,
        SIDE,
        json!({"designation": "M80x2", "class": "6g"}),
        true,
    );
    let on_face = "M80x2 (Ø80 mm) on face F2:side(c1) (Ø87.1 mm)";
    assert_eq!(
        warnings(&doc, uid),
        [
            format!(
                "{on_face}: the face's diameter is 7.1 mm larger than the thread's major diameter"
            ),
            format!("{on_face}: the thread cut through the 3.5 mm wall behind the face"),
        ]
    );
    // The result is kept.
    assert_eq!(doc.kernel().count("thread"), 1);
    assert!(history(&doc).starts_with("thread("), "{}", history(&doc));
}

#[test]
fn a_thread_that_fits_its_face_and_wall_does_not_warn() {
    // M80x2 on a Ø80 face with a Ø70 bore: a 5 mm wall, the thread 1.08 mm
    // deep.
    let mut doc = rod(80.0, None);
    doc.kernel().tube_bore.set(Some(35.0));
    let uid = add_thread(
        &mut doc,
        SIDE,
        json!({"designation": "M80x2", "class": "6g"}),
        true,
    );
    assert!(warnings(&doc, uid).is_empty(), "{:?}", warnings(&doc, uid));
    assert!(history(&doc).starts_with("thread("), "{}", history(&doc));
}

#[test]
fn an_internal_thread_through_a_thin_outer_wall_warns() {
    // A Ø8.5 hole (about M10x1.5's minor diameter, Ø8.376) in a Ø9.8 rod:
    // the wall to the outside is 0.65 mm, the thread cuts 0.75 mm out to
    // its major diameter.
    let mut doc = rod(9.8, Some(8.5));
    doc.kernel().tube_bore.set(Some(8.5 / 2.0));
    let uid = add_thread(
        &mut doc,
        BORE,
        json!({"designation": "M10x1.5", "class": "6H"}),
        true,
    );
    assert_eq!(
        warnings(&doc, uid),
        [
            "M10x1.5 (Ø10 mm, minor Ø8.376 mm) on face F3:hole0.wall (Ø8.5 mm): the thread cut \
          through the 0.65 mm wall behind the face"
        ]
    );
    assert!(history(&doc).starts_with("thread("), "{}", history(&doc));
    // In a Ø12 rod the 1.75 mm wall holds.
    let mut doc = rod(12.0, Some(8.5));
    doc.kernel().tube_bore.set(Some(8.5 / 2.0));
    let uid = add_thread(
        &mut doc,
        BORE,
        json!({"designation": "M10x1.5", "class": "6H"}),
        true,
    );
    assert!(warnings(&doc, uid).is_empty(), "{:?}", warnings(&doc, uid));
}

#[test]
fn a_hole_far_from_the_threads_minor_diameter_warns_even_when_cosmetic() {
    // M8x1.25 in a Ø5 hole (M6x1's): a cosmetic thread changes no
    // geometry, but the size does not suit the hole.
    let mut doc = rod(20.0, Some(5.0));
    let uid = add_thread(
        &mut doc,
        BORE,
        json!({"designation": "M8x1.25", "class": "6H"}),
        false,
    );
    assert_eq!(
        warnings(&doc, uid),
        [
            "M8x1.25 (Ø8 mm, minor Ø6.647 mm) on face F3:hole0.wall (Ø5 mm): the hole's diameter \
          is 1.647 mm smaller than the thread's minor diameter"
        ]
    );
    // M6x1 (minor Ø4.917) suits it.
    let mut doc = rod(20.0, Some(5.0));
    let uid = add_thread(
        &mut doc,
        BORE,
        json!({"designation": "M6x1", "class": "6H"}),
        false,
    );
    assert!(warnings(&doc, uid).is_empty(), "{:?}", warnings(&doc, uid));
}

/// A modelled thread whose hole a parameter made wider than its size
/// (mitcad#3358: a screw's diameter raised from 12 to 14 mm under an M12
/// thread): the thread fails, and its message says in words that its size
/// is its own and no longer fits the hole.
#[test]
fn a_modelled_thread_in_a_hole_wider_than_its_size_says_so_in_words() {
    // A Ø10.2 hole (M12x1.75's tap drill) of the parameter screw_d in a
    // Ø30 rod (Sketch1 F1, Extrude1 F2, Hole1 F3), tapped M12x1.75.
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "screw_d", "expression": "10.2 mm"}),
    );
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 30}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1}"}],
               "extent": {"type": "distance", "distance": 9}, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "hole",
               "placement": {"type": "plane", "plane": "xy", "points": [[0, 0, 0]]},
               "diameter": "screw_d", "flip": true,
               "extent": {"type": "distance", "depth": 9}}}),
    );
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    doc.kernel().tube_bore.set(Some(10.2 / 2.0));
    let uid = add_thread(
        &mut doc,
        BORE,
        json!({"designation": "M12x1.75", "class": "6H"}),
        true,
    );
    // The hole made Ø14: the thread's size stays M12x1.75.
    doc.set_parameter("screw_d", 14.0).unwrap();
    assert_eq!(status(&doc, 3), FeatureStatus::Ok);
    let FeatureStatus::Failed(error) = status(&doc, uid) else {
        panic!("the thread was made: {:?}", status(&doc, uid));
    };
    assert_eq!(
        error.message,
        "the thread's size M12x1.75 does not fit its hole: the hole is Ø14 mm, not narrower than \
         the size's major diameter Ø12 mm; the size does not follow the hole, so choose one that \
         fits"
    );
}

/// The G sizes of the older British Standard Pipe series that pipe fitting
/// catalogues list beside ISO 228-1's (mitcad#3569, GitHub
/// mitcad/Mitcad#1204): each one cosmetic on a shaft of its major
/// diameter, on the wall of a bore of its basic minor diameter, and as a
/// tapped hole's thread, whose bore it sets to that minor diameter.
#[test]
fn the_older_g_pipe_sizes_thread_shafts_bores_and_tapped_holes() {
    for (designation, major, minor) in [
        ("G 1 3/8", 44.323, 41.365853),
        ("G 3 1/4", 93.98, 91.022853),
        ("G 3 3/4", 106.68, 103.722853),
        // Derived from a supplier's chart, no standard (mitcad#3676).
        ("G 2 3/8", 69.397, 66.439853),
    ] {
        let thread = json!({"standard": "whitworth", "designation": designation, "class": "A"});
        // On a shaft, Modeled unchecked: no warning, the thread kept.
        let mut doc = rod(major, None);
        let uid = add_thread(&mut doc, SIDE, thread.clone(), false);
        assert!(
            warnings(&doc, uid).is_empty(),
            "{designation}: {:?}",
            warnings(&doc, uid)
        );
        // In a bore of its minor diameter.
        let mut doc = rod(major + 20.0, Some(minor));
        let uid = add_thread(&mut doc, BORE, thread.clone(), false);
        assert!(
            warnings(&doc, uid).is_empty(),
            "{designation}: {:?}",
            warnings(&doc, uid)
        );
        // A tapped hole (Hole1 F3) of the size in a rod 20 mm larger.
        let mut doc = rod(major + 20.0, None);
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "hole",
                   "placement": {"type": "plane", "plane": "xy", "points": [[0, 0, 0]]},
                   "diameter": 10, "flip": true,
                   "extent": {"type": "distance", "depth": 9}, "thread": thread}}),
        );
        assert_eq!(status(&doc, 3), FeatureStatus::Ok, "{designation}");
        let spec = doc
            .kernel()
            .specs
            .borrow()
            .iter()
            .rev()
            .find(|s| s.starts_with("hole "))
            .cloned()
            .unwrap_or_default();
        assert!(
            spec.contains(&format!("diameter {minor:.6}")),
            "{designation}: {spec}"
        );
        assert!(
            warnings(&doc, 3).is_empty(),
            "{designation}: {:?}",
            warnings(&doc, 3)
        );
    }
}
