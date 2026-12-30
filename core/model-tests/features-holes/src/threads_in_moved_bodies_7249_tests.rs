// SPDX-License-Identifier: MIT
//! Threads in bodies that later features moved and scaled (mitcad#7249), with
//! the mock kernel: a modelled thread whose crest lies off its wall, a
//! cosmetic tapering one and a cosmetic one with an undercut, whose walls
//! are measured on the body before the thread. The `threads` query lists
//! each where its body is after a Move and after a Scale, as long as it is
//! there and at the size it has there: the size given for a scale near 1,
//! else that of a scaled copy. So it does for the copies of a tapering
//! thread, and for a hole on a body joined to another, also where the thread
//! took of its wall or the join closed some of it (mitcad#7421), and there for
//! a Thread feature's thread and for the copies of either (mitcad#7425). An
//! Extrude that closes or cuts off an end of the wall leaves the thread where
//! it was cut too, and so does an undercut there on a copy (mitcad#7427). A
//! tapering thread ends where its cone was closed or cut off (mitcad#7638).
//!
//! The block, its hole and the reported tapering thread are those of
//! `taper_thread_copies_5546_tests.rs`.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::{Axis, ConeFace, Cylinder};
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::thread_mates::ThreadProblem;
use mitcad_model_api::DocumentApi;

const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";
const WALL: &str = "F3:hole0.wall";
const BLOCK: &str = "F2.b0";

#[track_caller]
fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    let uid = doc.add_feature(&def(value), None).unwrap().uid;
    assert_eq!(doc.status(uid).cloned(), Some(FeatureStatus::Ok), "{uid}");
    uid
}

/// A 100 x 40 x 22 block (Sketch1 F1, Extrude1 F2: F2.b0) with Hole1 (F3)
/// `diameter` across through its middle (x 50, y 20), `thread` its tapped
/// thread. The mock's wall runs from z 0 to 22 along +z.
fn holed(kernel: MockKernel, diameter: f64, thread: Option<Value>) -> Document<MockKernel> {
    let mut doc = Document::new(kernel);
    let sketch = doc
        .add_sketch(mitcad_model::features::SketchPlane::Xy)
        .unwrap()
        .uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(100.0), &num(40.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 22.0, "new_body", &[]), None)
        .unwrap();
    let mut hole = json!({"type": "hole", "diameter": diameter,
        "extent": {"type": "distance", "depth": 22},
        "placement": {"type": "face", "body": BLOCK, "face": TOP, "points": [[50, 20, 22]]}});
    if let Some(thread) = thread {
        hole["thread"] = thread;
    }
    assert_eq!(add(&mut doc, hole), FeatureUid(3));
    doc
}

/// Thread1 (F4) from the low end (z 0) of the wall of a plain hole 22
/// across, with the fields of `thread`.
fn threaded(kernel: MockKernel, thread: &Value) -> Document<MockKernel> {
    let mut doc = holed(kernel, 22.0, None);
    let mut fields = json!({"type": "thread", "faces": [{"body": BLOCK, "face": WALL}],
                            "location": "low_end"});
    for (key, value) in thread.as_object().unwrap() {
        fields[key] = value.clone();
    }
    assert_eq!(add(&mut doc, fields), FeatureUid(4));
    doc
}

/// Scales `body` about the origin.
#[track_caller]
fn scale(doc: &mut Document<MockKernel>, body: &str, scale: Value) {
    add(
        doc,
        json!({"type": "scale", "bodies": [body], "scale": scale,
               "point": {"type": "fixed", "point": [0, 0, 0]}}),
    );
}

fn even(factor: f64) -> Value {
    json!({"type": "uniform", "factor": factor})
}

/// The thread the `threads` query lists on `face` of `body`.
#[track_caller]
fn thread_on(doc: &Document<MockKernel>, body: &str, face: &str) -> Value {
    let threads = doc.query(&json!({"query": "threads"}).to_string()).unwrap();
    let threads: Value = serde_json::from_str(&threads).unwrap();
    let on = |t: &&Value| t["body"] == body && t["face"] == face;
    let found: Vec<&Value> = threads.as_array().unwrap().iter().filter(on).collect();
    assert_eq!(found.len(), 1, "on {face} of {body}: {threads:#}");
    found[0].clone()
}

/// Checks a listed thread's size, its face's radius and its ends.
#[track_caller]
fn assert_thread(
    thread: &Value,
    designation: &str,
    radius: f64,
    (start, end): ([f64; 3], [f64; 3]),
) {
    assert_eq!(thread["designation"], designation, "{thread:#}");
    let near = |value: &Value, wanted: f64| {
        let value = value.as_f64().unwrap_or(f64::NAN);
        assert!((value - wanted).abs() < 1e-9, "{value}: {thread:#}");
    };
    near(&thread["radius"], radius);
    for i in 0..3 {
        near(&thread["start"][i], start[i]);
        near(&thread["end"][i], end[i]);
    }
}

/// The three threads: their fields, their end along the wall from z 0, their
/// size and the one at 1.5 times.
fn threads() -> [(Value, f64, &'static str, &'static str); 3] {
    let straight = json!({"designation": "M24x2", "class": "6H"});
    [
        (
            json!({"thread": straight, "modeled": true, "length": 10}),
            10.0,
            "M24x2",
            "M36x2",
        ),
        (
            json!({"thread": {"standard": "iso_taper", "designation": "Rc 3/4"},
                   "taper": true, "length": 20}),
            20.0,
            "Rc 3/4",
            "Rc 1",
        ),
        // (Over the whole wall, less the undercut at its end.)
        (
            json!({"thread": straight, "undercut": {"width": 4}}),
            18.0,
            "M24x2",
            "M36x2",
        ),
    ]
}

#[test]
fn a_thread_in_a_body_scaled_after_it_has_its_size_length_and_place_there() {
    for (thread, long, size, larger) in threads() {
        // Half as large again: the size a copy at 150 % has.
        let mut doc = threaded(MockKernel::default(), &thread);
        scale(&mut doc, BLOCK, even(1.5));
        let there = ([75.0, 30.0, 0.0], [75.0, 30.0, 1.5 * long]);
        assert_thread(&thread_on(&doc, BLOCK, WALL), larger, 16.5, there);

        // For a material that shrinks: the size given, on a wider wall.
        let mut doc = threaded(MockKernel::default(), &thread);
        scale(&mut doc, BLOCK, even(1.02));
        let there = ([51.0, 20.4, 0.0], [51.0, 20.4, 1.02 * long]);
        assert_thread(&thread_on(&doc, BLOCK, WALL), size, 11.22, there);

        // Along its axis alone: the size given, twice as long.
        let mut doc = threaded(MockKernel::default(), &thread);
        let along = json!({"type": "non_uniform", "x": 1, "y": 1, "z": 2});
        scale(&mut doc, BLOCK, along);
        let there = ([50.0, 20.0, 0.0], [50.0, 20.0, 2.0 * long]);
        assert_thread(&thread_on(&doc, BLOCK, WALL), size, 11.0, there);
    }
}

/// Scales count together, and one that leaves a wall oval leaves it no
/// thread of any size.
#[test]
fn scales_count_together_and_an_oval_wall_has_no_thread() {
    let [_, (thread, long, size, _), _] = threads();
    let mut doc = threaded(MockKernel::default(), &thread);
    scale(&mut doc, BLOCK, even(2.0));
    scale(&mut doc, BLOCK, even(0.5));
    let here = ([50.0, 20.0, 0.0], [50.0, 20.0, long]);
    assert_thread(&thread_on(&doc, BLOCK, WALL), size, 11.0, here);

    let across = json!({"type": "non_uniform", "x": 1.5, "y": 1, "z": 1});
    scale(&mut doc, BLOCK, across);
    let listed = doc.query(&json!({"query": "threads"}).to_string()).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&listed).unwrap(), json!([]));
}

/// The block mirrored across the plane x = 65: F5's body.
fn mirrored(doc: &mut Document<MockKernel>) -> String {
    let mirror = add(
        doc,
        json!({"type": "mirror", "objects": {"type": "bodies", "bodies": [BLOCK]},
               "plane": {"origin": [65, 0, 0], "normal": [1, 0, 0]}}),
    );
    format!("{mirror}.b0")
}

/// The copy of a tapering thread on a part of its wall, its body scaled by
/// 1.5 after it was copied: read from the original, which was not.
#[test]
fn a_tapering_threads_copy_in_a_scaled_body_spans_its_cone() {
    let [_, (thread, long, size, larger), _] = threads();
    let mut doc = threaded(MockKernel::default(), &thread);
    let copy = mirrored(&mut doc);
    scale(&mut doc, &copy, even(1.5));
    // What the cones left of the walls: from z 20 to 22, and that scaled.
    let kernel = doc.kernel();
    let body: BodyUid = BLOCK.parse().unwrap();
    let history = doc.body_shape(body).unwrap().history.clone();
    kernel
        .face_spans
        .borrow_mut()
        .insert((history, WALL.to_owned()), (20.0, 22.0));
    let face = format!("F5:inst1({WALL})");
    kernel.face_cylinders.borrow_mut().insert(
        face.clone(),
        Cylinder {
            axis: Axis {
                origin: [120.0, 30.0, 30.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 16.5,
            length: 3.0,
            internal: true,
        },
    );
    let here = ([50.0, 20.0, 0.0], [50.0, 20.0, long]);
    assert_thread(&thread_on(&doc, BLOCK, WALL), size, 11.0, here);
    let there = ([120.0, 30.0, 0.0], [120.0, 30.0, 1.5 * long]);
    assert_thread(&thread_on(&doc, &copy, &face), larger, 16.5, there);
}

/// The same of a thread that took its whole wall: by the cones.
#[test]
fn a_whole_tapering_threads_copy_in_a_scaled_body_is_listed_by_its_cone() {
    let kernel = MockKernel::default();
    kernel.taper_takes_whole_face.set(true);
    let rc = json!({"thread": {"standard": "iso_taper", "designation": "Rc 3/4"}, "taper": true});
    let mut doc = threaded(kernel, &rc);
    let copy = mirrored(&mut doc);
    scale(&mut doc, &copy, even(1.5));
    let cone = format!("F4:thread_taper({WALL})#1");
    for (face, apex) in [
        (cone.clone(), [50.0, 20.0, 421.0]),
        (format!("F5:inst1({cone})"), [120.0, 30.0, 631.5]),
    ] {
        doc.kernel().face_cones.borrow_mut().insert(
            face,
            ConeFace {
                apex,
                axis: [0.0, 0.0, -1.0],
                half_angle: (1.0_f64 / 32.0).atan(),
                internal: true,
            },
        );
    }
    let listed = thread_on(&doc, &copy, &format!("F5:inst1({WALL})"));
    let there = ([120.0, 30.0, 0.0], [120.0, 30.0, 33.0]);
    assert_thread(&listed, "Rc 1", 16.5, there);
}

/// A tapped hole on a body joined to another has the scales of its own body
/// before that, and those of the joined one after it.
#[test]
fn a_joined_bodys_thread_has_the_scales_of_the_body_it_was_on() {
    let tapped = json!({"designation": "M12", "class": "6H"});
    for (scaled, after, size) in [
        (BLOCK, 1.0, "M24x3"),
        ("F4.b0", 1.0, "M12x1.75"),
        ("F4.b0", 2.0, "M24x3"),
    ] {
        let mut doc = holed(MockKernel::default(), 10.2, Some(tapped.clone()));
        let other = add(
            &mut doc,
            json!({"type": "box", "plane": "xy", "corner": [100, 0], "length": 50, "width": 40,
                   "height": 22, "operation": "new_body"}),
        );
        assert_eq!(other, FeatureUid(4));
        scale(&mut doc, scaled, even(2.0));
        add(
            &mut doc,
            json!({"type": "combine", "target": "F4.b0", "tools": [BLOCK], "operation": "join"}),
        );
        if after != 1.0 {
            scale(&mut doc, "F4.b0", even(after));
        }
        let listed = thread_on(&doc, "F4.b0", WALL);
        assert_eq!(listed["designation"], size, "{listed:#}");
    }
}

/// Another box beside the block, which the block is joined to; its body.
fn joined(doc: &mut Document<MockKernel>) -> String {
    let other = add(
        doc,
        json!({"type": "box", "plane": "xy", "corner": [105, 0], "length": 50, "width": 40,
               "height": 22, "operation": "new_body"}),
    );
    let other = format!("{other}.b0");
    add(
        doc,
        json!({"type": "combine", "target": other, "tools": [BLOCK], "operation": "join"}),
    );
    other
}

/// Thread features' threads on a body joined to another, which is the
/// target: with the moves of their own body before the join and the scale of
/// the joined one after it (mitcad#7252).
#[test]
fn a_thread_is_listed_on_the_body_its_own_was_joined_to() {
    for (thread, long, _, larger) in threads() {
        let mut doc = threaded(MockKernel::default(), &thread);
        add(
            &mut doc,
            json!({"type": "move", "bodies": [BLOCK],
                   "transform": {"type": "translate_xyz", "x": 5, "y": 6, "z": 7}}),
        );
        let body = joined(&mut doc);
        scale(&mut doc, &body, even(1.5));
        let there = ([82.5, 39.0, 10.5], [82.5, 39.0, 10.5 + 1.5 * long]);
        assert_thread(&thread_on(&doc, &body, WALL), larger, 16.5, there);
    }
}

/// A thread that failed is told of on the body its own was joined to
/// (mitcad#7252).
#[test]
fn a_failed_thread_is_told_of_on_the_body_its_own_was_joined_to() {
    let mut doc = holed(MockKernel::default(), 22.0, None);
    let thread = json!({"type": "thread", "faces": [{"body": BLOCK, "face": "F3:hole7.wall"}],
                        "thread": {"designation": "M24x2", "class": "6H"}});
    let failed = doc.add_feature(&def(thread), None).unwrap().uid;
    assert!(matches!(doc.status(failed), Some(FeatureStatus::Failed(_))));
    let body: BodyUid = joined(&mut doc).parse().unwrap();
    let known = doc.mating_threads_on(&BTreeSet::from([body]));
    let told: Vec<ThreadProblem> = known.problems(body).collect();
    assert_eq!(told, [ThreadProblem::Failed]);
}

/// Moves `body`, the block or a copy of it, by (5, 6, 7) and joins it and a
/// box beside it, `body` as the target or as the tool; the joined body.
fn move_into_a_join(doc: &mut Document<MockKernel>, body: &str, target: bool) -> String {
    add(
        doc,
        json!({"type": "move", "bodies": [body],
               "transform": {"type": "translate_xyz", "x": 5, "y": 6, "z": 7}}),
    );
    let other = add(
        doc,
        json!({"type": "box", "plane": "xy", "corner": [105, 6], "length": 50, "width": 40,
               "height": 22, "operation": "new_body"}),
    );
    let other = format!("{other}.b0");
    let (target, tool) = if target {
        (body.to_owned(), other)
    } else {
        (other, body.to_owned())
    };
    add(
        doc,
        json!({"type": "combine", "target": target, "tools": [tool], "operation": "join"}),
    );
    target
}

/// What a join or a thread left of the wall `face` on `body` as that is now:
/// `length` up from `origin`.
fn left_of_wall(
    doc: &Document<MockKernel>,
    (body, face): (&str, &str),
    origin: [f64; 3],
    (radius, length): (f64, f64),
) {
    let body: BodyUid = body.parse().unwrap();
    let history = doc.body_shape(body).unwrap().history.clone();
    let left = Cylinder {
        axis: Axis {
            origin,
            direction: [0.0, 0.0, 1.0],
        },
        radius,
        length,
        internal: true,
    };
    let on = (history, face.to_owned());
    doc.kernel().shape_cylinders.borrow_mut().insert(on, left);
}

/// A tapped hole's thread that is measured on its wall as that was: a
/// tapering one, one with an undercut, one on a part of the wall, of which
/// the join closes the lowest millimetre, and a modelled one whose crest lies
/// off the wall. Listed and compared on the joined body, whichever of the two
/// that is, scaled after the join (mitcad#7421).
#[test]
fn a_tapped_holes_thread_goes_with_its_body_into_a_join_and_on() {
    let threads = [
        (
            json!({"standard": "iso_taper", "designation": "Rc 3/4", "taper": true, "length": 20}),
            (2.0, 22.0),
            "Rc 1",
        ),
        (
            json!({"designation": "M24x2", "class": "6H", "undercut": {"width": 4}}),
            (0.0, 18.0),
            "M36x2",
        ),
        (
            json!({"designation": "M24x2", "class": "6H", "length": 10}),
            (1.0, 10.0),
            "M36x2",
        ),
        (
            json!({"designation": "M24x2", "class": "6H", "modeled": true,
                   "radial_clearance": 0.1}),
            (0.0, 22.0),
            "M36x2",
        ),
    ];
    for (thread, (from, to), size) in threads {
        for target in [false, true] {
            let mut doc = holed(MockKernel::default(), 22.0, Some(thread.clone()));
            let radius = thread_on(&doc, BLOCK, WALL)["radius"].as_f64().unwrap();
            let body = move_into_a_join(&mut doc, BLOCK, target);
            scale(&mut doc, &body, even(1.5));
            let at = |z: f64| [82.5, 39.0, 1.5 * (7.0 + z)];
            if from == 1.0 {
                left_of_wall(&doc, (&body, WALL), at(from), (1.5 * radius, 1.5 * 21.0));
            }
            let listed = thread_on(&doc, &body, WALL);
            assert_thread(&listed, size, 1.5 * radius, (at(from), at(to)));
            if listed["modeled"] == false {
                let body: BodyUid = body.parse().unwrap();
                let compared = doc.mating_threads_on(&BTreeSet::from([body]));
                let sizes: Vec<&str> = compared
                    .of(body)
                    .map(|thread| thread.designation.as_str())
                    .collect();
                assert_eq!(sizes, [size], "{listed:#}");
            }
        }
    }
}

/// A straight cosmetic thread along the lowest 10 mm of its wall stays where it
/// was cut when a join closes the end of the wall it is measured from
/// (mitcad#7425): a Thread feature's on the body that another was joined into;
/// its and a tapped hole's mirrored copy, on whichever of the joined bodies;
/// one with an end chamfer that a mirror of the features cut anew; and the
/// copy of a body that was joined before it was copied.
#[test]
fn a_part_of_a_wall_is_threaded_where_it_was_when_a_join_closes_its_start() {
    let straight = json!({"designation": "M24x2", "class": "6H"});
    let by_feature = || {
        let thread = json!({"thread": straight, "length": 10});
        threaded(MockKernel::default(), &thread)
    };
    let tapped = || {
        let mut thread = straight.clone();
        thread["length"] = json!(10);
        holed(MockKernel::default(), 22.0, Some(thread))
    };
    // Moves and joins `body`, whose wall `face` is about (`x`, 20) up from
    // z 0, scales it by 1.5, and has the join close the lowest `closed` mm.
    let check = |mut doc: Document<MockKernel>,
                 (body, face): (&str, &str),
                 (x, radius): (f64, f64),
                 target: bool,
                 closed: f64| {
        let body = move_into_a_join(&mut doc, body, target);
        scale(&mut doc, &body, even(1.5));
        let at = |z: f64| [1.5 * (x + 5.0), 39.0, 1.5 * (7.0 + z)];
        let left = (1.5 * radius, 1.5 * (22.0 - closed));
        left_of_wall(&doc, (&body, face), at(closed), left);
        let listed = thread_on(&doc, &body, face);
        assert_thread(&listed, "M36x2", 1.5 * radius, (at(closed), at(10.0)));
    };

    check(by_feature(), (BLOCK, WALL), (50.0, 11.0), true, 1.0);
    for target in [false, true] {
        for mut doc in [by_feature(), tapped()] {
            let radius = thread_on(&doc, BLOCK, WALL)["radius"].as_f64().unwrap();
            let copy = mirrored(&mut doc);
            let face = copy.replace(".b0", &format!(":inst1({WALL})"));
            check(doc, (&copy, &face), (80.0, radius), target, 1.0);
        }
    }

    // The chamfer takes the lowest millimetre of the wall, the join another.
    let chamfered = json!({"thread": straight, "length": 10, "chamfer": "start",
                           "chamfer_angle": "45 deg", "chamfer_diameter": 24});
    let mut doc = threaded(MockKernel::default(), &chamfered);
    add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "features", "features": ["F3", "F4"]},
               "plane": {"origin": [65, 0, 0], "normal": [1, 0, 0]}}),
    );
    let anew = format!("F5:inst1({WALL})");
    left_of_wall(&doc, (BLOCK, &anew), [80.0, 20.0, 1.0], (11.0, 21.0));
    check(doc, (BLOCK, &anew), (80.0, 11.0), true, 2.0);

    let mut doc = by_feature();
    move_into_a_join(&mut doc, BLOCK, true);
    let copy = mirrored(&mut doc);
    let face = copy.replace(".b0", &format!(":inst1({WALL})"));
    left_of_wall(&doc, (&copy, &face), [75.0, 26.0, 8.0], (11.0, 21.0));
    let there = ([75.0, 26.0, 8.0], [75.0, 26.0, 17.0]);
    assert_thread(&thread_on(&doc, &copy, &face), "M24x2", 11.0, there);
}

/// Extrudes a 24 x 24 square about (`x`, 20) `height` up from z 0 on `body`.
#[track_caller]
fn extrude_on(doc: &mut Document<MockKernel>, body: &str, x: f64, how: &str, height: f64) {
    let plane = mitcad_model::features::SketchPlane::Xy;
    let sketch = doc.add_sketch(plane).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [x - 12.0, 8.0], &num(24.0), &num(24.0))
        .unwrap()
        .region;
    let on: BodyUid = body.parse().unwrap();
    let extrusion = extrude(sketch, &[&region], height, how, &[on]);
    let uid = doc.add_feature(&extrusion, None).unwrap().uid;
    assert_eq!(doc.status(uid).cloned(), Some(FeatureStatus::Ok), "{how}");
}

/// A straight cosmetic thread along the lowest 10 mm of its wall, a Thread
/// feature's and a tapped hole's, stays where it was cut, less what is gone of
/// the wall, when an Extrude joins a millimetre over the end it is measured
/// from or cuts two off there (mitcad#7427): on its own body, on a mirrored
/// one, and on the copy of a body that was changed before it was copied.
#[test]
fn a_part_of_a_wall_is_threaded_where_it_was_when_an_extrude_changes_its_start() {
    let straight = json!({"designation": "M24x2", "class": "6H"});
    for (how, gone) in [("join", 1.0), ("cut", 2.0)] {
        for tapped in [false, true] {
            let fresh = || {
                if tapped {
                    let mut thread = straight.clone();
                    thread["length"] = json!(10);
                    holed(MockKernel::default(), 22.0, Some(thread))
                } else {
                    let thread = json!({"thread": straight, "length": 10});
                    threaded(MockKernel::default(), &thread)
                }
            };
            let radius = thread_on(&fresh(), BLOCK, WALL)["radius"].as_f64().unwrap();
            // The wall about (`x`, 20) has lost its lowest `gone` mm.
            let check = |doc: &Document<MockKernel>, (body, face): (&str, &str), x: f64| {
                left_of_wall(doc, (body, face), [x, 20.0, gone], (radius, 22.0 - gone));
                let there = ([x, 20.0, gone], [x, 20.0, 10.0]);
                assert_thread(&thread_on(doc, body, face), "M24x2", radius, there);
            };

            let mut doc = fresh();
            extrude_on(&mut doc, BLOCK, 50.0, how, gone);
            check(&doc, (BLOCK, WALL), 50.0);
            let copy = mirrored(&mut doc);
            let face = copy.replace(".b0", &format!(":inst1({WALL})"));
            check(&doc, (&copy, &face), 80.0);

            let mut doc = fresh();
            let copy = mirrored(&mut doc);
            extrude_on(&mut doc, &copy, 80.0, how, gone);
            let face = copy.replace(".b0", &format!(":inst1({WALL})"));
            check(&doc, (&copy, &face), 80.0);
        }
    }
}

/// The copy of a thread along the lowest 10 mm of its wall with an undercut 4
/// wide at the start of it has the place and length of the original's
/// (mitcad#7427), in a design that joins nothing: of a mirrored body, and of a
/// mirror of the features, which cuts the thread anew.
#[test]
fn a_copys_thread_starts_past_its_undercut_as_the_originals_does() {
    let thread = json!({"thread": {"designation": "M24x2", "class": "6H"}, "length": 10,
                        "undercut": {"width": 4, "ends": "start"}});
    let at = |x: f64| ([x, 20.0, 4.0], [x, 20.0, 10.0]);
    for anew in [false, true] {
        let mut doc = threaded(MockKernel::default(), &thread);
        let face = format!("F5:inst1({WALL})");
        let copy = if anew {
            // The copy's wall before the mirror cuts the thread into it.
            let wall = Cylinder {
                axis: Axis {
                    origin: [80.0, 20.0, 0.0],
                    direction: [0.0, 0.0, 1.0],
                },
                radius: 11.0,
                length: 22.0,
                internal: true,
            };
            let kernel = doc.kernel();
            kernel
                .face_cylinders
                .borrow_mut()
                .insert(face.clone(), wall);
            add(
                &mut doc,
                json!({"type": "mirror",
                       "objects": {"type": "features", "features": ["F3", "F4"]},
                       "plane": {"origin": [65, 0, 0], "normal": [1, 0, 0]}}),
            );
            BLOCK.to_owned()
        } else {
            mirrored(&mut doc)
        };
        // The groove took the lowest 4 mm of the copy's wall.
        left_of_wall(&doc, (&copy, &face), [80.0, 20.0, 4.0], (11.0, 18.0));
        assert_thread(&thread_on(&doc, BLOCK, WALL), "M24x2", 11.0, at(50.0));
        assert_thread(&thread_on(&doc, &copy, &face), "M24x2", 11.0, at(80.0));
    }
}

/// The mirrored copy of a tapering thread whose original was moved and joined
/// to another body after it was copied (mitcad#7421): of a tapped hole's over
/// its whole wall, by the cones, and of a Thread feature's on a part, by what
/// the cones left of the walls, and by the cones where the join closed some of
/// that.
#[test]
fn a_tapering_threads_copy_keeps_its_thread_when_the_original_is_joined() {
    let cone = |doc: &Document<MockKernel>, face: &str, apex: [f64; 3], up: f64| {
        let cone = ConeFace {
            apex,
            axis: [0.0, 0.0, up],
            half_angle: (1.0_f64 / 32.0).atan(),
            internal: true,
        };
        doc.kernel()
            .face_cones
            .borrow_mut()
            .insert(face.to_owned(), cone);
    };

    let kernel = MockKernel::default();
    kernel.taper_takes_whole_face.set(true);
    let rc = json!({"standard": "iso_taper", "designation": "Rc 3/4", "taper": true});
    let mut doc = holed(kernel, 22.0, Some(rc));
    let copy = mirrored(&mut doc);
    move_into_a_join(&mut doc, BLOCK, false);
    // It starts at the hole's start, z 22, 421 from the apex.
    let own = format!("F3:thread_taper({WALL})#1");
    cone(&doc, &own, [55.0, 26.0, -392.0], 1.0);
    cone(&doc, &format!("F4:inst1({own})"), [80.0, 20.0, -399.0], 1.0);
    let listed = thread_on(&doc, &copy, &format!("F4:inst1({WALL})"));
    let there = ([80.0, 20.0, 0.0], [80.0, 20.0, 22.0]);
    assert_thread(&listed, "Rc 3/4", 11.0, there);
    assert_eq!(listed["taper_from_end"], true, "{listed:#}");

    let [_, (thread, long, size, _), _] = threads();
    for left in [2.0, 1.0] {
        let mut doc = threaded(MockKernel::default(), &thread);
        let copy = mirrored(&mut doc);
        let body = move_into_a_join(&mut doc, BLOCK, false);
        // The cones took the walls from z 0 to 20.
        left_of_wall(&doc, (&body, WALL), [55.0, 26.0, 27.0], (11.0, left));
        let face = format!("F5:inst1({WALL})");
        left_of_wall_copy(&doc, &face);
        let own = format!("F4:thread_taper({WALL})");
        cone(&doc, &own, [55.0, 26.0, 428.0], -1.0);
        cone(&doc, &format!("F5:inst1({own})"), [80.0, 20.0, 421.0], -1.0);
        let listed = thread_on(&doc, &copy, &face);
        let there = ([80.0, 20.0, 0.0], [80.0, 20.0, long]);
        assert_thread(&listed, size, 11.0, there);
        assert_eq!(listed["taper_from_end"], false, "{listed:#}");
    }
}

/// What the cone left of the wall's mirrored copy `face`: from z 20 to 22.
fn left_of_wall_copy(doc: &Document<MockKernel>, face: &str) {
    doc.kernel().face_cylinders.borrow_mut().insert(
        face.to_owned(),
        Cylinder {
            axis: Axis {
                origin: [80.0, 20.0, 20.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 11.0,
            length: 2.0,
            internal: true,
        },
    );
}

/// A cosmetic thread that takes nothing of its wall sets no body: how the
/// wall lies to an uneven scale is read from the body the thread is on
/// (mitcad#7423).
#[test]
fn a_plain_cosmetic_thread_is_listed_in_a_body_scaled_more_along_it() {
    let straight = json!({"thread": {"designation": "M24x2", "class": "6H"}});
    let mut doc = threaded(MockKernel::default(), &straight);
    let here = ([50.0, 20.0, 0.0], [50.0, 20.0, 22.0]);
    assert_thread(&thread_on(&doc, BLOCK, WALL), "M24x2", 11.0, here);

    let more_along = json!({"type": "non_uniform", "x": 1.5, "y": 1.5, "z": 2});
    scale(&mut doc, BLOCK, more_along);
    doc.kernel().face_cylinders.borrow_mut().insert(
        WALL.to_owned(),
        Cylinder {
            axis: Axis {
                origin: [75.0, 30.0, 0.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 16.5,
            length: 44.0,
            internal: true,
        },
    );
    let there = ([75.0, 30.0, 0.0], [75.0, 30.0, 44.0]);
    assert_thread(&thread_on(&doc, BLOCK, WALL), "M36x2", 16.5, there);
}

/// What is left of the face `face`, a tapering thread's cone or the wall past
/// it, on `body` as that is now: from `from` to `to` mm past where the thread
/// was cut from, `start`, `into` the wall (±z). The cone narrows that way.
fn left_of_cone(
    doc: &Document<MockKernel>,
    (body, face): (&str, &str),
    (start, into): ([f64; 3], f64),
    (from, to): (f64, f64),
) {
    const APEX: f64 = 421.0;
    let body: BodyUid = body.parse().unwrap();
    let history = doc.body_shape(body).unwrap().history.clone();
    let cone = ConeFace {
        apex: [start[0], start[1], start[2] + into * APEX],
        axis: [0.0, 0.0, -into],
        half_angle: (1.0_f64 / 32.0).atan(),
        internal: true,
    };
    let left = (cone, [APEX - to, APEX - from]);
    let on = (history, face.to_owned());
    doc.kernel().shape_cones.borrow_mut().insert(on, left);
}

/// A tapering cosmetic thread along 20 mm of its wall, a Thread feature's from
/// z 0 up and a tapped hole's from z 22 down, is listed and compared as long as
/// what is left of its cone (mitcad#7638), with the diameters it has where it
/// starts now: when a join or an Extrude closes its first millimetre, and when
/// an Extrude cuts its last five off; on its own body, on the copy of a body
/// that was changed before, and on a copy changed itself. The copy keeps its
/// thread when nothing is left of the original's.
#[test]
fn a_tapering_thread_is_as_long_as_what_is_left_of_its_cone() {
    let rc = json!({"standard": "iso_taper", "designation": "Rc 3/4"});
    for tapped in [false, true] {
        let (by, bottom, into) = if tapped {
            ("F3", 22.0, -1.0)
        } else {
            ("F4", 0.0, 1.0)
        };
        let cone = format!("{by}:thread_taper({WALL})");
        let made = [50.0, 20.0, bottom];
        let fresh = || {
            let doc = if tapped {
                let mut thread = rc.clone();
                thread["taper"] = json!(true);
                thread["length"] = json!(20);
                holed(MockKernel::default(), 22.0, Some(thread))
            } else {
                let thread = json!({"thread": rc, "taper": true, "length": 20});
                threaded(MockKernel::default(), &thread)
            };
            left_of_cone(&doc, (BLOCK, &cone), (made, into), (0.0, 20.0));
            doc
        };
        let was = thread_on(&fresh(), BLOCK, WALL);
        // The thread on `face` of `body`, which was cut from `start`, runs from
        // `from` to `to` mm past that.
        let check = |doc: &Document<MockKernel>,
                     (body, face): (&str, &str),
                     start: [f64; 3],
                     (from, to): (f64, f64)| {
            let at = |along: f64| [start[0], start[1], start[2] + into * along];
            let ends = if tapped {
                (at(to), at(from))
            } else {
                (at(from), at(to))
            };
            let listed = thread_on(doc, body, face);
            assert_thread(&listed, "Rc 3/4", was["radius"].as_f64().unwrap(), ends);
            assert_eq!(listed["taper_from_end"], tapped, "{listed:#}");
            for (key, of) in [
                ("start_major_diameter", "start_major_diameter"),
                ("start_minor_diameter", "start_minor_diameter"),
                ("gauge_major_diameter", "start_major_diameter"),
            ] {
                let wanted = was[of].as_f64().unwrap() - from / 16.0;
                let value = listed[key].as_f64().unwrap();
                assert!((value - wanted).abs() < 1e-9, "{key} {wanted}: {listed:#}");
            }
            let body: BodyUid = body.parse().unwrap();
            let compared = doc.mating_threads_on(&BTreeSet::from([body]));
            let compared: Vec<_> = compared.of(body).collect();
            assert_eq!(compared.len(), 1, "{listed:#}");
            let long = (compared[0].end[2] - compared[0].start[2]).abs();
            assert!((long - (to - from)).abs() < 1e-9, "{compared:?}");
            assert!((compared[0].start_gone - from).abs() < 1e-9, "{compared:?}");
        };
        let copied = |copy: &str, face: &str| copy.replace(".b0", &format!(":inst1({face})"));

        for (how, left) in [
            ("combine", (1.0, 20.0)),
            ("join", (1.0, 20.0)),
            ("cut", (0.0, 15.0)),
        ] {
            // Changes `body`, whose thread was cut from `start`, and tells where
            // that is then.
            let change = |doc: &mut Document<MockKernel>, body: &str, start: [f64; 3]| {
                if how == "combine" {
                    move_into_a_join(doc, body, true);
                    [start[0] + 5.0, start[1] + 6.0, start[2] + 7.0]
                } else {
                    extrude_on(doc, body, start[0], how, 1.0);
                    start
                }
            };
            let mut doc = fresh();
            let start = change(&mut doc, BLOCK, made);
            left_of_cone(&doc, (BLOCK, &cone), (start, into), left);
            check(&doc, (BLOCK, WALL), start, left);
            let copy = mirrored(&mut doc);
            let there = [130.0 - start[0], start[1], start[2]];
            let on_copy = copied(&copy, &cone);
            left_of_cone(&doc, (&copy, &on_copy), (there, into), left);
            check(&doc, (&copy, &copied(&copy, WALL)), there, left);

            let mut doc = fresh();
            let copy = mirrored(&mut doc);
            let there = change(&mut doc, &copy, [80.0, 20.0, bottom]);
            let on_copy = copied(&copy, &cone);
            left_of_cone(&doc, (&copy, &on_copy), (there, into), left);
            check(&doc, (&copy, &copied(&copy, WALL)), there, left);
            check(&doc, (BLOCK, WALL), made, (0.0, 20.0));
        }

        // The cone takes nothing of the wall past 12 mm, where that is wider: a
        // cut that ends the wall at 16 ends the thread there.
        let mut doc = fresh();
        left_of_cone(&doc, (BLOCK, &cone), (made, into), (0.0, 12.0));
        left_of_cone(&doc, (BLOCK, WALL), (made, into), (12.0, 22.0));
        extrude_on(&mut doc, BLOCK, 50.0, "cut", 1.0);
        left_of_cone(&doc, (BLOCK, &cone), (made, into), (0.0, 12.0));
        left_of_cone(&doc, (BLOCK, WALL), (made, into), (12.0, 16.0));
        check(&doc, (BLOCK, WALL), made, (0.0, 16.0));

        // The original's cone is closed whole; some of the wall past it stays.
        let mut doc = fresh();
        let copy = mirrored(&mut doc);
        let gone = cone.parse().unwrap();
        doc.kernel().lose.borrow_mut().push(gone);
        extrude_on(&mut doc, BLOCK, 50.0, "join", 20.0);
        let (there, on_copy) = ([80.0, 20.0, bottom], copied(&copy, &cone));
        left_of_cone(&doc, (&copy, &on_copy), (there, into), (0.0, 20.0));
        check(&doc, (&copy, &copied(&copy, WALL)), there, (0.0, 20.0));
        let listed = doc.query(&json!({"query": "threads"}).to_string()).unwrap();
        let listed: Value = serde_json::from_str(&listed).unwrap();
        assert_eq!(listed.as_array().map(Vec::len), Some(1), "{listed:#}");
    }
}
