// SPDX-License-Identifier: MIT
//! A modelled thread on the copies of a body that was moved before, between
//! and after them (mitcad#7036) with the mock kernel, whose round faces move
//! with their body: the thread is where the copy is, a mirror's, a pattern's,
//! a copying Move's and a Derive's, also where nothing of it can be measured
//! (mitcad#7416); one whose copied face is not where the copier put it is
//! told, not placed. The joints with the kernel are
//! `cli.interference_modeled_threads`.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::testing::MockKernel;
use mitcad_model::thread_mates::{ResolvedThread, ThreadProblem};
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, definition: Value) {
    let command = json!({"cmd": "add_feature", "def": definition}).to_string();
    doc.command(&command)
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    let entry = doc.features().last().unwrap();
    assert_eq!(
        doc.status(entry.uid),
        Some(&FeatureStatus::Ok),
        "{}",
        entry.name
    );
}

/// A rod 10 across and 20 long (F1) with a modelled M10x1.5 Thread (F2).
fn threaded_rod() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    add(
        &mut doc,
        json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 10, "height": 20,
               "operation": "new_body"}),
    );
    add(
        &mut doc,
        json!({"type": "thread", "faces": [{"body": "F1.b0", "face": "F1:side0"}], "modeled": true,
               "thread": {"designation": "M10x1.5", "class": "6g"}}),
    );
    doc
}

fn move_body(doc: &mut Document<MockKernel>, body: &str, by: [f64; 3], copy: bool) {
    add(
        doc,
        json!({"type": "move", "bodies": [body], "copy": copy,
               "transform": {"type": "translate_xyz", "x": by[0], "y": by[1], "z": by[2]}}),
    );
}

/// Patterns the body 30 mm along X.
fn pattern(doc: &mut Document<MockKernel>, body: &str) {
    add(
        doc,
        json!({"type": "rectangular_pattern", "objects": {"type": "bodies", "bodies": [body]},
               "direction1": {"axis": "x", "quantity": 2, "distance": 30}, "distance_type": "spacing"}),
    );
}

/// The one thread of a body, nothing said of others.
fn thread_on(doc: &Document<MockKernel>, body: &str) -> ResolvedThread {
    let body: BodyUid = body.parse().unwrap();
    let known = doc.mating_threads_on(&BTreeSet::from([body]));
    assert_eq!(known.problems(body).count(), 0);
    let told: Vec<ThreadProblem> = known.modeled_problems(body).collect();
    assert!(told.is_empty(), "{body}: {told:?}");
    let threads: Vec<&ResolvedThread> = known.of(body).collect();
    assert_eq!(threads.len(), 1, "{threads:?}");
    threads[0].clone()
}

/// That each point of the thread on `body` is `place` of the point it was
/// made at.
fn is_at(
    doc: &Document<MockKernel>,
    body: &str,
    made: &ResolvedThread,
    place: impl Fn([f64; 3]) -> [f64; 3],
) {
    let thread = thread_on(doc, body);
    assert!(thread.modeled.is_some());
    assert_eq!(thread.text_with_class(), made.text_with_class());
    for (is, was) in [
        (thread.start, made.start),
        (thread.end, made.end),
        (thread.reach_start, made.reach_start),
        (thread.reach_end, made.reach_end),
    ] {
        assert!(
            mitcad_vec3::distance(is, place(was)) < 1e-9,
            "{body}: {is:?}, not {:?}",
            place(was)
        );
    }
}

#[test]
fn a_moved_bodys_copies_have_its_modelled_thread_where_they_are() {
    let mut doc = threaded_rod();
    let made = thread_on(&doc, "F1.b0");
    move_body(&mut doc, "F1.b0", [15.0, 0.0, 3.0], false);
    pattern(&mut doc, "F1.b0");
    is_at(&doc, "F1.b0", &made, |[x, y, z]| [x + 15.0, y, z + 3.0]);
    is_at(&doc, "F4.b0", &made, |[x, y, z]| [x + 45.0, y, z + 3.0]);
    // Moved between two copies, and the second one after.
    move_body(&mut doc, "F4.b0", [0.0, 40.0, 0.0], false);
    add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "bodies", "bodies": ["F4.b0"]}, "plane": "yz"}),
    );
    move_body(&mut doc, "F6.b0", [0.0, 0.0, 7.0], false);
    is_at(&doc, "F1.b0", &made, |[x, y, z]| [x + 15.0, y, z + 3.0]);
    is_at(&doc, "F4.b0", &made, |[x, y, z]| {
        [x + 45.0, y + 40.0, z + 3.0]
    });
    is_at(&doc, "F6.b0", &made, |[x, y, z]| {
        [-x - 45.0, y + 40.0, z + 10.0]
    });
}

#[test]
fn a_copying_moves_and_a_derives_copy_have_the_modelled_thread_too() {
    let mut doc = threaded_rod();
    let made = thread_on(&doc, "F1.b0");
    move_body(&mut doc, "F1.b0", [15.0, 0.0, 3.0], false);
    move_body(&mut doc, "F1.b0", [0.0, 50.0, 0.0], true);
    add(&mut doc, json!({"type": "derive", "bodies": ["F4.b0"]}));
    move_body(&mut doc, "F5.b0", [0.0, 50.0, 0.0], false);
    is_at(&doc, "F4.b0", &made, |[x, y, z]| {
        [x + 15.0, y + 50.0, z + 3.0]
    });
    is_at(&doc, "F5.b0", &made, |[x, y, z]| {
        [x + 15.0, y + 100.0, z + 3.0]
    });
}

#[test]
fn a_copy_whose_threaded_face_is_elsewhere_is_told_and_not_placed() {
    let mut doc = threaded_rod();
    move_body(&mut doc, "F1.b0", [15.0, 0.0, 3.0], false);
    pattern(&mut doc, "F1.b0");
    // Where the copy would be of the rod that was not moved.
    doc.kernel().face_cylinders.borrow_mut().insert(
        "F4:inst1(F1:side0)".to_owned(),
        Cylinder {
            axis: Axis {
                origin: [30.0, 0.0, 0.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 5.0,
            length: 20.0,
            internal: false,
        },
    );
    let copy: BodyUid = "F4.b0".parse().unwrap();
    let known = doc.mating_threads_on(&BTreeSet::from([copy]));
    assert_eq!(known.of(copy).count(), 0);
    assert_eq!(known.problems(copy).count(), 0);
    let told: Vec<ThreadProblem> = known.modeled_problems(copy).collect();
    assert_eq!(told, [ThreadProblem::ModeledGone]);
}

/// A plate (F1) with a hole whose modelled thread (F2), wider than the bore,
/// leaves no round face that the mock can measure.
fn tapped_plate() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    // (The plate's top as a plane, which the holes are put on.)
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [-20, -20], "length": 40, "width": 40,
               "height": 5, "operation": "new_body"}),
    );
    add(
        &mut doc,
        json!({"type": "hole", "diameter": 8.5, "extent": {"type": "through_all"},
               "placement": {"type": "face", "body": "F1.b0", "face": "F1:top", "points": [[0, 0, 5]]},
               "thread": {"designation": "M10x1.5", "class": "6H", "modeled": true,
                          "radial_clearance": 0.1}}),
    );
    doc
}

/// A Move/Copy keeps the motion it put its copy with (mitcad#7221): the
/// thread goes there with it, also on a pattern's copy.
#[test]
fn a_copying_moves_copy_of_a_pattern_has_a_thread_that_cannot_be_measured() {
    let mut doc = tapped_plate();
    let made = thread_on(&doc, "F1.b0");
    pattern(&mut doc, "F1.b0");
    move_body(&mut doc, "F3.b0", [0.0, 50.0, 7.0], true);
    is_at(&doc, "F3.b0", &made, |[x, y, z]| [x + 30.0, y, z]);
    is_at(&doc, "F4.b0", &made, |[x, y, z]| {
        [x + 30.0, y + 50.0, z + 7.0]
    });
}

/// A copying Move and a Derive tell where they put the copy (mitcad#7246),
/// also a copy of a pattern's copy.
#[test]
fn a_thread_that_cannot_be_measured_goes_along_with_a_copying_move_and_a_derive() {
    let mut doc = tapped_plate();
    let made = thread_on(&doc, "F1.b0");
    pattern(&mut doc, "F1.b0");
    move_body(&mut doc, "F3.b0", [0.0, 60.0, 4.0], true);
    add(&mut doc, json!({"type": "derive", "bodies": ["F4.b0"]}));
    is_at(&doc, "F1.b0", &made, |point| point);
    is_at(&doc, "F3.b0", &made, |[x, y, z]| [x + 30.0, y, z]);
    for body in ["F4.b0", "F5.b0"] {
        is_at(&doc, body, &made, |[x, y, z]| [x + 30.0, y + 60.0, z + 4.0]);
    }
}

/// The history of its wall tells where it is (mitcad#7416).
#[test]
fn a_thread_that_cannot_be_measured_goes_along_with_the_moves_of_its_body() {
    let mirror = json!({"type": "mirror", "objects": {"type": "bodies", "bodies": ["F1.b0"]},
                        "plane": {"origin": [40, 0, 0], "normal": [1, 0, 0]}});
    // Another hole in the plate leaves it where it was.
    let mut doc = tapped_plate();
    let made = thread_on(&doc, "F1.b0");
    add(
        &mut doc,
        json!({"type": "hole", "diameter": 3, "extent": {"type": "through_all"},
               "placement": {"type": "face", "body": "F1.b0", "face": "F1:top",
                             "points": [[12, 0, 5]]}}),
    );
    add(&mut doc, mirror.clone());
    is_at(&doc, "F1.b0", &made, |point| point);
    is_at(&doc, "F4.b0", &made, |[x, y, z]| [80.0 - x, y, z]);
    // A Move takes it along.
    let mut doc = tapped_plate();
    move_body(&mut doc, "F1.b0", [0.0, 0.0, 9.0], false);
    add(&mut doc, mirror);
    is_at(&doc, "F1.b0", &made, |[x, y, z]| [x, y, z + 9.0]);
    is_at(&doc, "F4.b0", &made, |[x, y, z]| [80.0 - x, y, z + 9.0]);
}
