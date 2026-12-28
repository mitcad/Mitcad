// SPDX-License-Identifier: MIT
//! A modelled thread in a body that was scaled after it, moved or joined to
//! another one (mitcad#7416), with the mock kernel: a rod with an M10x1.5
//! whose crests lie under its face, so that the thread leaves nothing of the
//! face to measure. The interference check finds it at the size, the place
//! and the length it has there and compares it with a cosmetic one that
//! mates. So it does with the threads, cosmetic and modelled, of a linked
//! rod and of one made with options (mitcad#7418), and with a cosmetic one of
//! the design's own (mitcad#7420).

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::testing::MockKernel;
use mitcad_model::thread_mates::{ResolvedThread, ThreadProblem};
use mitcad_model::{Document, FeatureStatus, FileFormat};
use mitcad_model_api::DocumentApi;

const ROD: &str = "F1.b0";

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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_interferences.set(true);
    kernel.rings_take_overlaps.set(true);
    // (A plate's top as a plane, which its hole is put on.)
    kernel.box_faces.set(true);
    kernel
}

/// A rod 10 across and 20 long (F1) with a modelled M10x1.5 Thread (F2). The
/// mock's axis of it is the middle of its box: x 2.5, y 2.5.
fn threaded_rod() -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    add_rod(&mut doc, json!(20), true);
    doc
}

fn add_rod(doc: &mut Document<MockKernel>, height: Value, modeled: bool) {
    add(
        doc,
        json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 10,
               "height": height, "operation": "new_body"}),
    );
    let mut thread = json!({"type": "thread", "faces": [{"body": ROD, "face": "F1:side0"}],
                            "thread": {"designation": "M10x1.5", "class": "6g"}});
    if modeled {
        thread["modeled"] = json!(true);
        thread["radial_clearance"] = json!(0.1);
    }
    add(doc, thread);
}

/// The rod from a design of its own, taken into the root: linked, or made
/// 20 long with `options`. Its body there.
fn rod_from_elsewhere(options: bool, modeled: bool) -> (Document<MockKernel>, String) {
    let run = |doc: &mut Document<MockKernel>, command: Value| {
        let text = command.to_string();
        doc.command(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    };
    let dir = mitcad_model::testing::unique_temp_dir("threads-7418");
    std::fs::create_dir_all(&dir).unwrap();
    let mut design = Document::new(kernel());
    let length = if options { 30 } else { 20 };
    run(
        &mut design,
        json!({"cmd": "add_parameter", "name": "Length", "value": length}),
    );
    add_rod(&mut design, json!("Length"), modeled);
    design
        .save_file(&dir.join("rod.mitcad"), FileFormat::Auto)
        .unwrap();

    let mut doc = Document::new(kernel());
    let mut insert = json!({"cmd": "insert_component", "path": "rod.mitcad", "link": true,
                            "base": dir.to_string_lossy()});
    if options {
        insert["parameters"] = json!({"Length": "20 mm"});
    }
    run(&mut doc, insert);
    let body = doc.bodies()[0].uid.to_string();
    run(
        &mut doc,
        json!({"cmd": "transfer_bodies", "bodies": [body], "destination": {"component": "C0"}}),
    );
    (doc, body)
}

/// Moves the rod and joins it to a plate at (90, -10), 4 thick; the plate's
/// body.
fn move_into_a_join(doc: &mut Document<MockKernel>, rod: &str) -> String {
    let base = move_onto_a_plate(doc, rod);
    join(doc, &base, rod);
    base
}

/// Moves the rod into a plate at (90, -10), 4 thick; the plate's body.
fn move_onto_a_plate(doc: &mut Document<MockKernel>, rod: &str) -> String {
    move_body(doc, rod, [100.0, 0.0, 3.0]);
    add(
        doc,
        json!({"type": "box", "plane": "xy", "corner": [90, -10], "length": 30, "width": 30,
               "height": 4, "operation": "new_body"}),
    );
    format!("{}.b0", doc.features().last().unwrap().uid)
}

/// Joins the body `tool` into the body `target`.
fn join(doc: &mut Document<MockKernel>, target: &str, tool: &str) {
    add(
        doc,
        json!({"type": "combine", "target": target, "tools": [tool], "operation": "join"}),
    );
}

/// Scales a body about the origin.
fn scale(doc: &mut Document<MockKernel>, body: &str, factors: [f64; 3]) {
    let [x, y, z] = factors;
    add(
        doc,
        json!({"type": "scale", "bodies": [body], "point": {"type": "fixed", "point": [0, 0, 0]},
               "scale": {"type": "non_uniform", "x": x, "y": y, "z": z}}),
    );
}

fn move_body(doc: &mut Document<MockKernel>, body: &str, by: [f64; 3]) {
    add(
        doc,
        json!({"type": "move", "bodies": [body],
               "transform": {"type": "translate_xyz", "x": by[0], "y": by[1], "z": by[2]}}),
    );
}

/// The one thread of a body, nothing said of others.
fn thread_on(doc: &Document<MockKernel>, body: &str) -> ResolvedThread {
    let body: BodyUid = body.parse().unwrap();
    let known = doc.mating_threads_on(&BTreeSet::from([body]));
    let told: Vec<ThreadProblem> = known
        .problems(body)
        .chain(known.modeled_problems(body))
        .collect();
    assert!(told.is_empty(), "{body}: {told:?}");
    let threads: Vec<&ResolvedThread> = known.of(body).collect();
    assert_eq!(threads.len(), 1, "{threads:?}");
    threads[0].clone()
}

/// Checks that the thread of `body`, the rod's at twice its size, `modeled`
/// as a modelled one with the crest it was cut with twice as wide, runs along
/// Z at `at` between two heights, and that a cosmetic M20x2.5 hole in a plate
/// 5 thick there is a threaded joint with it.
#[track_caller]
fn assert_mates(
    mut doc: Document<MockKernel>,
    body: &str,
    modeled: bool,
    at: [f64; 2],
    z: [f64; 2],
) {
    let thread = thread_on(&doc, body);
    assert_eq!(thread.text_with_class(), "M20x2.5 6g");
    let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
    for (end, z) in [(thread.start, z[0]), (thread.end, z[1])] {
        let there = [at[0], at[1], z];
        assert!((0..3).all(|i| close(end[i], there[i])), "{thread:?}");
    }
    let crest = thread.modeled.as_ref().map(|cut| cut.crest);
    assert_eq!(crest.is_some(), modeled, "{thread:?}");
    assert!(crest.is_none_or(|crest| close(crest, 19.6)), "{thread:?}");
    assert!(close(thread.face_diameter, 20.0), "{thread:?}");

    add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [at[0] - 20.0, at[1] - 20.0],
               "length": 40, "width": 40, "height": 5, "operation": "new_body"}),
    );
    let plate = doc.features().last().unwrap().uid;
    add(
        &mut doc,
        json!({"type": "hole", "diameter": 17.5, "extent": {"type": "through_all"},
               "participants": [format!("{plate}.b0")],
               "placement": {"type": "face", "body": format!("{plate}.b0"),
                             "face": format!("{plate}:top"), "points": [[at[0], at[1], 5]]},
               "thread": {"designation": "M20x2.5", "class": "6H"}}),
    );
    let answer = query(&doc, json!({"query": "interference"}));
    let pairs = answer["pairs"].as_array().unwrap();
    assert_eq!(pairs.len(), 1, "{answer:#}");
    assert_eq!(pairs[0]["kind"], "thread", "{answer:#}");
    let relation = &pairs[0]["threads"][0];
    assert_eq!(relation["status"], "matching", "{answer:#}");
    assert_eq!(relation["external"]["body"], body, "{answer:#}");
    assert_eq!(
        relation["external"]["modeled"] == json!(true),
        modeled,
        "{answer:#}"
    );
}

#[test]
fn a_modelled_thread_of_a_scaled_body_mates_at_the_size_it_has_there() {
    let mut doc = threaded_rod();
    scale(&mut doc, ROD, [2.0; 3]);
    // As the `threads` query lists it.
    let listed = query(&doc, json!({"query": "threads"}));
    let (listed, thread) = (&listed[0], thread_on(&doc, ROD));
    assert_eq!(listed["designation"], json!(thread.designation));
    for (end, there) in [("start", thread.start), ("end", thread.end)] {
        let at = |i: usize| listed[end][i].as_f64().unwrap();
        assert!((0..3).all(|i| (at(i) - there[i]).abs() < 1e-9), "{listed}");
    }
    assert_mates(doc, ROD, true, [5.0, 5.0], [0.0, 40.0]);
}

#[test]
fn a_modelled_thread_goes_with_its_body_into_a_join_and_on() {
    let mut doc = threaded_rod();
    let base = move_into_a_join(&mut doc, ROD);
    scale(&mut doc, &base, [2.0; 3]);
    move_body(&mut doc, &base, [0.0, 0.0, -7.0]);
    // From 3 to 23 at x 102.5, twice that, and 7 down.
    assert_mates(doc, &base, true, [205.0, 5.0], [-1.0, 39.0]);
}

/// The threads of a linked rod and of one made with options, cosmetic and
/// modelled: in the scaled body, and in the one it was joined to.
#[test]
fn a_thread_made_elsewhere_goes_with_its_body_into_scales_and_joins() {
    for (options, modeled) in [(false, false), (false, true), (true, false), (true, true)] {
        let (mut doc, rod) = rod_from_elsewhere(options, modeled);
        scale(&mut doc, &rod, [2.0; 3]);
        assert_mates(doc, &rod, modeled, [5.0, 5.0], [0.0, 40.0]);

        let (mut doc, rod) = rod_from_elsewhere(options, modeled);
        let base = move_into_a_join(&mut doc, &rod);
        scale(&mut doc, &base, [2.0; 3]);
        move_body(&mut doc, &base, [0.0, 0.0, -7.0]);
        assert_mates(doc, &base, modeled, [205.0, 5.0], [-1.0, 39.0]);
    }
}

/// A scale that leaves the thread oval, and one that no size of its series is
/// small enough for, are told of the body it was joined to.
#[test]
fn a_thread_made_elsewhere_that_a_scale_left_without_a_size_is_told() {
    for (modeled, factors) in [
        (false, [1.5, 1.0, 1.0]),
        (true, [1.5, 1.0, 1.0]),
        (false, [0.05; 3]),
        (true, [0.05; 3]),
    ] {
        let (mut doc, rod) = rod_from_elsewhere(false, modeled);
        let base = move_into_a_join(&mut doc, &rod);
        scale(&mut doc, &base, factors);
        let body: BodyUid = base.parse().unwrap();
        let known = doc.mating_threads_on(&BTreeSet::from([body]));
        assert_eq!(known.of(body).count(), 0);
        let cosmetic: Vec<ThreadProblem> = known.problems(body).collect();
        let cut: Vec<ThreadProblem> = known.modeled_problems(body).collect();
        if modeled {
            assert_eq!((cosmetic, cut), (vec![], vec![ThreadProblem::ModeledGone]));
        } else {
            assert_eq!((cosmetic, cut), (vec![ThreadProblem::Scaled], vec![]));
        }
    }
}

/// The design's own cosmetic thread (mitcad#7420), over the whole rod and on
/// 8 mm from its low end: the plate it is joined to closes the rod's lowest
/// millimetre, which leaves the rest of either.
#[test]
fn a_cosmetic_thread_goes_with_its_body_into_a_join_and_on() {
    assert_joined_mates(move_into_a_join);
}

/// So it is where the plate is joined into the rod, whose body stays: a part
/// is measured from the end the plate closed, not from where the plate ends.
#[test]
fn a_cosmetic_thread_stays_where_it_was_when_another_body_is_joined_into_its_own() {
    assert_joined_mates(|doc, rod| {
        let base = move_onto_a_plate(doc, rod);
        join(doc, rod, &base);
        rod.to_owned()
    });
}

/// Checks the rod's cosmetic thread, over the whole rod and on 8 mm from its
/// low end, on the body that `joined` makes of the rod and the plate, twice
/// as large and 7 down.
#[track_caller]
fn assert_joined_mates(joined: impl Fn(&mut Document<MockKernel>, &str) -> String) {
    for (length, end) in [(None, 39.0), (Some(8), 15.0)] {
        let mut doc = Document::new(kernel());
        add_rod(&mut doc, json!(20), false);
        if let Some(length) = length {
            let thread = json!({"type": "thread", "faces": [{"body": ROD, "face": "F1:side0"}],
                                "thread": {"designation": "M10x1.5", "class": "6g"},
                                "location": "low_end", "length": length});
            doc.command(&json!({"cmd": "edit_feature", "uid": "F2", "def": thread}).to_string())
                .unwrap();
        }
        let base = joined(&mut doc, ROD);
        scale(&mut doc, &base, [2.0; 3]);
        move_body(&mut doc, &base, [0.0, 0.0, -7.0]);
        // The rod from 3 to 23 with the plate up to 4, twice that, and 7 down.
        let shape = doc.body_shape(base.parse().unwrap()).unwrap();
        let on = (shape.history.clone(), "F1:side0".to_owned());
        let left = Cylinder {
            axis: Axis {
                origin: [205.0, 5.0, 1.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 10.0,
            length: 38.0,
            internal: false,
        };
        doc.kernel().shape_cylinders.borrow_mut().insert(on, left);
        let listed = query(&doc, json!({"query": "threads", "cosmetic": true}));
        assert_eq!(listed.as_array().unwrap().len(), 1, "{listed:#}");
        assert_eq!(listed[0]["body"], base, "{listed:#}");
        assert_mates(doc, &base, false, [205.0, 5.0], [1.0, end]);
    }
}

/// One that a scale of the joined body left oval, or without a size of its
/// series, is told of that body.
#[test]
fn a_cosmetic_thread_that_a_scale_left_without_a_size_is_told_of_the_joined_body() {
    for factors in [[1.5, 1.0, 1.0], [0.05; 3]] {
        let mut doc = Document::new(kernel());
        add_rod(&mut doc, json!(20), false);
        let base = move_into_a_join(&mut doc, ROD);
        scale(&mut doc, &base, factors);
        let body: BodyUid = base.parse().unwrap();
        let known = doc.mating_threads_on(&BTreeSet::from([body]));
        assert_eq!(known.of(body).count(), 0);
        let told: Vec<ThreadProblem> = known.problems(body).collect();
        assert_eq!(told, [ThreadProblem::Scaled]);
    }
}

/// A scale that leaves the rod oval leaves it no thread, which is told.
#[test]
fn a_modelled_thread_that_a_scale_left_oval_is_told() {
    let mut doc = threaded_rod();
    scale(&mut doc, ROD, [1.5, 1.0, 1.0]);
    let body: BodyUid = ROD.parse().unwrap();
    let known = doc.mating_threads_on(&BTreeSet::from([body]));
    assert_eq!(known.of(body).count(), 0);
    let told: Vec<ThreadProblem> = known.modeled_problems(body).collect();
    assert_eq!(told, [ThreadProblem::ModeledGone]);
}
