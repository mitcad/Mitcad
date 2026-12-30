// SPDX-License-Identifier: MIT
//! The threads on copies of a linked body (mitcad#6615) with the mock
//! kernel, whose cylinders and cones are given by the faces' names
//! (`MockKernel::face_cylinders`, `face_cones`): a copy has the thread where
//! the copy is, also cut shorter; a modelled thread and a tapering one are
//! on the copy as on the original; one whose face is gone and one of a link
//! without a record say why they have none; and one threaded here has that
//! thread. A scaled one has the size of its series that suits it, or says
//! why it has none (mitcad#7033). The joints with the kernel are
//! `cli.interference_cosmetic_threads` and
//! `cli.interference_modeled_threads`.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::analysis::EndCone;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::{Axis, ConeFace, Cylinder};
use mitcad_model::testing::MockKernel;
use mitcad_model::thread_mates::{ResolvedThread, ThreadProblem};
use mitcad_model::{Document, FeatureStatus, FileFormat, InsertOptions, LinkedThreads};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// Adds a feature that must build; its id.
fn add(doc: &mut Document<MockKernel>, definition: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": definition}));
    let uid = added["uid"].as_str().unwrap().to_owned();
    assert_eq!(
        doc.status(uid.parse().unwrap()),
        Some(&FeatureStatus::Ok),
        "{added}"
    );
    uid
}

/// The round face of a rod 10 across along Z from `x` on, `length` long.
fn round(doc: &Document<MockKernel>, face: &str, x: f64, length: f64) {
    round_at(doc, face, [x, 0.0, 0.0], 5.0, length);
}

fn round_at(doc: &Document<MockKernel>, face: &str, origin: [f64; 3], radius: f64, length: f64) {
    doc.kernel().face_cylinders.borrow_mut().insert(
        face.to_owned(),
        Cylinder {
            axis: Axis {
                origin,
                direction: [0.0, 0.0, 1.0],
            },
            radius,
            length,
            internal: false,
        },
    );
}

/// A document whose kernel has the rod's side in the rod's own design about
/// its real axis (the mock's own is the middle of the rod's box): the design
/// is evaluated there, and again by the document that links it.
fn document() -> Document<MockKernel> {
    let doc = Document::new(MockKernel::default());
    round(&doc, "F1:side0", 0.0, 20.0);
    doc
}

/// A design with a threaded rod 10 across and 20 long linked and taken into
/// the root; the rod's body and its threaded face there.
fn linked_rod(name: &str) -> (Document<MockKernel>, BodyUid, String) {
    let (doc, body, faces) = linked(
        name,
        document,
        json!({"diameter": 10, "height": 20}),
        json!({"thread": {"designation": "M10x1.5", "class": "6g"}}),
    );
    round(&doc, &faces[0], 0.0, 20.0);
    (doc, body, faces[0].clone())
}

/// A cylinder with the fields `rod` and a Thread with the fields `thread` on
/// its side, linked into a new `document` and taken into the root: its body
/// there and the faces of the thread.
fn linked(
    name: &str,
    document: fn() -> Document<MockKernel>,
    rod: Value,
    thread: Value,
) -> (Document<MockKernel>, BodyUid, Vec<String>) {
    let with = |mut base: Value, over: Value| {
        for (key, value) in over.as_object().unwrap() {
            base[key] = value.clone();
        }
        base
    };
    let dir = mitcad_model::testing::unique_temp_dir(name);
    std::fs::create_dir_all(&dir).unwrap();
    let mut design = document();
    add(
        &mut design,
        with(
            json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "operation": "new_body"}),
            rod,
        ),
    );
    add(
        &mut design,
        with(
            json!({"type": "thread", "faces": [{"body": "F1.b0", "face": "F1:side0"}]}),
            thread,
        ),
    );
    design
        .save_file(&dir.join("rod.mitcad"), FileFormat::Auto)
        .unwrap();
    let mut doc = document();
    let options = InsertOptions {
        link: true,
        base: Some(dir),
        ..InsertOptions::default()
    };
    doc.insert_component("rod.mitcad", &options).unwrap();
    let body = doc.bodies()[0].uid;
    command(
        &mut doc,
        json!({"cmd": "transfer_bodies", "bodies": [body], "destination": {"component": "C0"}}),
    );
    let Some(FeatureDef::Base(base)) = doc.feature(body.feature).map(|entry| &entry.def) else {
        panic!("a linked body is a base feature's");
    };
    let threads = base.bodies[0].source.as_ref().unwrap().threads.as_ref();
    let threads = threads.unwrap();
    let recorded: Vec<&ResolvedThread> = threads.cosmetic.iter().chain(&threads.modeled).collect();
    assert_eq!(recorded.len(), 1, "{threads:?}");
    let faces: Vec<String> = recorded[0]
        .faces
        .iter()
        .map(|place| format!("{}:import({place})", body.feature))
        .collect();
    assert!(!faces.is_empty(), "{threads:?}");
    (doc, body, faces)
}

/// Copies the rod 30 mm along X by a pattern; the copy's body and its
/// threaded face.
fn patterned(
    doc: &mut Document<MockKernel>,
    rod: BodyUid,
    face: &str,
    more: Value,
) -> (BodyUid, String) {
    let mut definition = json!({
        "type": "rectangular_pattern", "objects": {"type": "bodies", "bodies": [rod]},
        "direction1": {"axis": "x", "quantity": 2, "distance": 30}, "distance_type": "spacing"
    });
    for (key, value) in more.as_object().unwrap() {
        definition[key] = value.clone();
    }
    let uid = add(doc, definition);
    (
        format!("{uid}.b0").parse().unwrap(),
        format!("{uid}:inst1({face})"),
    )
}

/// The threads' ends and the problems of a body.
fn known(doc: &Document<MockKernel>, body: BodyUid) -> (Vec<[[f64; 3]; 2]>, Vec<ThreadProblem>) {
    let threads = doc.mating_threads_on(&BTreeSet::from([body]));
    (
        threads.of(body).map(|t| [t.start, t.end]).collect(),
        threads.problems(body).collect(),
    )
}

/// The one thread of a body, nothing said of others.
fn thread_on(doc: &Document<MockKernel>, body: BodyUid) -> ResolvedThread {
    let known = doc.mating_threads_on(&BTreeSet::from([body]));
    assert_eq!(known.problems(body).count(), 0);
    assert_eq!(known.modeled_problems(body).count(), 0);
    let threads: Vec<&ResolvedThread> = known.of(body).collect();
    assert_eq!(threads.len(), 1, "{threads:?}");
    threads[0].clone()
}

/// That the thread `copy` is `original` moved 30 mm along X, all else of it
/// the same.
fn is_moved(copy: &ResolvedThread, original: &ResolvedThread) {
    let ends = |thread: &ResolvedThread| {
        [
            thread.start,
            thread.end,
            thread.reach_start,
            thread.reach_end,
        ]
    };
    for (copied, made) in ends(copy).into_iter().zip(ends(original)) {
        let moved = [made[0] + 30.0, made[1], made[2]];
        assert!(
            mitcad_vec3::distance(copied, moved) < 1e-9,
            "{copy:?} {original:?}"
        );
    }
    let mut back = copy.clone();
    back.start = original.start;
    back.end = original.end;
    back.reach_start = original.reach_start;
    back.reach_end = original.reach_end;
    back.on.clone_from(&original.on);
    back.on_grooves.clone_from(&original.on_grooves);
    // (A modelled thread's bore or shaft goes with it, mitcad#7221.)
    for (copied, made) in copy
        .wall
        .iter()
        .flatten()
        .zip(original.wall.iter().flatten())
    {
        let moved = [made[0] + 30.0, made[1], made[2]];
        assert!(mitcad_vec3::distance(*copied, moved) < 1e-9, "{copy:?}");
    }
    assert_eq!(copy.wall.is_some(), copy.modeled.is_some());
    back.wall = original.wall;
    assert_eq!(&back, original);
}

/// The threads the view draws of the bodies made elsewhere, by body.
fn drawn(doc: &Document<MockKernel>, body: BodyUid) -> Vec<Value> {
    let answer = doc
        .query(&json!({"query": "threads", "linked": true}).to_string())
        .unwrap();
    let answer: Vec<Value> = serde_json::from_str(&answer).unwrap();
    answer
        .into_iter()
        .filter(|thread| thread["body"] == body.to_string())
        .collect()
}

#[test]
fn a_copy_of_a_linked_body_has_its_thread_where_the_copy_is() {
    let (mut doc, rod, face) = linked_rod("copied-linked-threads");
    let (copy, copied) = patterned(&mut doc, rod, &face, json!({}));
    round(&doc, &copied, 30.0, 20.0);
    let there = [[30.0, 0.0, 0.0], [30.0, 0.0, 20.0]];
    // Asked for alone, too: the original is not needed.
    assert_eq!(known(&doc, copy), (vec![there], vec![]));
    assert_eq!(
        known(&doc, rod),
        (vec![[[0.0; 3], [0.0, 0.0, 20.0]]], vec![])
    );
    // A copy of the copy.
    let mirror = add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "bodies", "bodies": [copy]}, "plane": "yz"}),
    );
    round(&doc, &format!("{mirror}:inst1({copied})"), -30.0, 20.0);
    let image: BodyUid = format!("{mirror}.b0").parse().unwrap();
    assert_eq!(
        known(&doc, image),
        (vec![[[-30.0, 0.0, 0.0], [-30.0, 0.0, 20.0]]], vec![])
    );
    // Moved with Copy: no transform of a pattern tells where.
    let moved = add(
        &mut doc,
        json!({"type": "move", "bodies": [rod], "copy": true,
               "transform": {"type": "translate_xyz", "x": 0, "y": 40, "z": 7}}),
    );
    round_at(
        &doc,
        &format!("{moved}:inst1({face})"),
        [0.0, 40.0, 7.0],
        5.0,
        20.0,
    );
    let moved: BodyUid = format!("{moved}.b0").parse().unwrap();
    assert_eq!(
        known(&doc, moved),
        (vec![[[0.0, 40.0, 7.0], [0.0, 40.0, 27.0]]], vec![])
    );
    // The threads query lists the design's own, as before; the view draws
    // each of the four.
    assert_eq!(doc.threads_json(), json!([]));
    for body in [rod, copy, image, moved] {
        let threads = drawn(&doc, body);
        assert_eq!(threads.len(), 1, "{threads:?}");
        assert_eq!(threads[0]["designation"], "M10x1.5");
        assert_eq!(json!([threads[0]["start"], threads[0]["end"]]), {
            let (ends, _) = known(&doc, body);
            json!(ends[0])
        });
    }
}

#[test]
fn a_modelled_thread_is_on_the_copy_as_on_the_original() {
    let (mut doc, rod, faces) = linked(
        "copied-modelled-threads",
        document,
        json!({"diameter": 10, "height": 20}),
        json!({"modeled": true, "thread": {"designation": "M10x1.5", "class": "6g"}}),
    );
    round(&doc, &faces[0], 0.0, 20.0);
    let (copy, copied) = patterned(&mut doc, rod, &faces[0], json!({}));
    round(&doc, &copied, 30.0, 20.0);
    let original = thread_on(&doc, rod);
    assert!(original.modeled.is_some(), "{original:?}");
    is_moved(&thread_on(&doc, copy), &original);
    // It is in the body: the view draws none.
    assert_eq!(drawn(&doc, copy), Vec::<Value>::new());
    // Not where the copy could be: told as a modelled one's.
    round(&doc, &copied, 31.0, 20.0);
    let threads = doc.mating_threads_on(&BTreeSet::from([copy]));
    assert_eq!(threads.of(copy).count(), 0);
    assert_eq!(threads.problems(copy).count(), 0);
    let told: Vec<ThreadProblem> = threads.modeled_problems(copy).collect();
    assert_eq!(told, [ThreadProblem::ModeledGone]);
}

#[test]
fn a_tapering_thread_is_on_the_copy_as_on_the_original() {
    // Its cone takes the whole face it is cut from.
    let document = || {
        let doc = Document::new(MockKernel::default());
        doc.kernel().taper_takes_whole_face.set(true);
        round_at(&doc, "F1:side0", [0.0; 3], 11.0, 13.0);
        doc
    };
    let (mut doc, rod, faces) = linked(
        "copied-tapering-threads",
        document,
        json!({"diameter": 22, "height": 13}),
        json!({"taper": true,
               "thread": {"standard": "iso_taper", "designation": "R 1/2", "class": "Standard"}}),
    );
    // (The last of the cone's pieces lies on it, the other is a flat ring.)
    let face = faces.last().unwrap();
    let cone = |doc: &Document<MockKernel>, face: &str, x: f64| {
        doc.kernel().face_cones.borrow_mut().insert(
            face.to_owned(),
            ConeFace {
                apex: [x, 0.0, -327.0],
                axis: [0.0, 0.0, 1.0],
                half_angle: (1.0f64 / 32.0).atan(),
                internal: false,
            },
        );
    };
    cone(&doc, face, 0.0);
    let (copy, copied) = patterned(&mut doc, rod, face, json!({}));
    cone(&doc, &copied, 30.0);
    let original = thread_on(&doc, rod);
    assert!(original.tapers, "{original:?}");
    is_moved(&thread_on(&doc, copy), &original);
    // Drawn along the cone, from the end it starts at.
    let (on_rod, on_copy) = (drawn(&doc, rod), drawn(&doc, copy));
    assert_eq!((on_rod.len(), on_copy.len()), (1, 1));
    assert!(on_copy[0]["taper"].is_number(), "{on_copy:?}");
    for key in [
        "taper",
        "taper_from_end",
        "start_major_diameter",
        "start_minor_diameter",
        "radius",
        "designation",
    ] {
        assert_eq!(on_copy[0][key], on_rod[0][key], "{key}");
    }
    // Another cone than the copier could have left there.
    cone(&doc, &copied, 31.0);
    assert_eq!(known(&doc, copy), (vec![], vec![ThreadProblem::FaceGone]));
}

/// A linked rod's tapering thread, of which a join here closes the first 2 mm,
/// starts where its cone does then, with its diameters there (mitcad#7638).
#[test]
fn a_linked_tapering_thread_is_as_long_as_what_is_left_of_its_cone() {
    let document = || {
        let doc = Document::new(MockKernel::default());
        doc.kernel().taper_takes_whole_face.set(true);
        round_at(&doc, "F1:side0", [0.0; 3], 11.0, 13.0);
        doc
    };
    let (mut doc, rod, faces) = linked(
        "closed-tapering-thread",
        document,
        json!({"diameter": 22, "height": 13}),
        json!({"taper": true,
               "thread": {"standard": "iso_taper", "designation": "R 1/2", "class": "Standard"}}),
    );
    let face = faces.last().unwrap();
    let cone = ConeFace {
        apex: [0.0, 0.0, -327.0],
        axis: [0.0, 0.0, 1.0],
        half_angle: (1.0f64 / 32.0).atan(),
        internal: false,
    };
    // (The mock tells the spans as asked for: along the thread, from where it
    // starts.)
    let kernel = doc.kernel();
    kernel.face_cones.borrow_mut().insert(face.clone(), cone);
    kernel
        .spans_along
        .borrow_mut()
        .insert(face.clone(), [0.0, 13.0]);
    let (was, was_drawn) = (thread_on(&doc, rod), drawn(&doc, rod));
    add(
        &mut doc,
        json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 30, "height": 2,
               "operation": "join", "participants": [rod]}),
    );
    let history = doc.body_shape(rod).unwrap().history.clone();
    let left = (cone, [2.0, 13.0]);
    let on = (history, face.clone());
    doc.kernel().shape_cones.borrow_mut().insert(on, left);
    let (now, now_drawn) = (thread_on(&doc, rod), drawn(&doc, rod));
    let apart = |a: [f64; 3], b: [f64; 3]| mitcad_vec3::distance(a, b);
    assert!(apart(now.end, was.end) < 1e-9, "{now:?}");
    assert!((apart(now.start, was.start) - 2.0).abs() < 1e-9, "{now:?}");
    assert!((apart(now.start, now.end) - 11.0).abs() < 1e-9, "{now:?}");
    let start = |drawn: &[Value]| drawn[0]["start_major_diameter"].as_f64().unwrap();
    let wider = start(&now_drawn) - start(&was_drawn);
    assert!((wider - 2.0 / 16.0).abs() < 1e-9, "{now_drawn:?}");
}

#[test]
fn a_copy_threaded_here_has_that_thread_only() {
    let (mut doc, rod, face) = linked_rod("rethreaded-linked-threads");
    let (copy, copied) = patterned(&mut doc, rod, &face, json!({}));
    round(&doc, &copied, 30.0, 20.0);
    add(
        &mut doc,
        json!({"type": "thread", "faces": [{"body": copy, "face": copied}],
               "thread": {"designation": "M10x1", "class": "6g"}}),
    );
    assert_eq!(thread_on(&doc, copy).designation, "M10x1");
    // The copy of it has it too, and the original its own.
    let mirror = add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "bodies", "bodies": [copy]}, "plane": "yz"}),
    );
    round(&doc, &format!("{mirror}:inst1({copied})"), -30.0, 20.0);
    let image: BodyUid = format!("{mirror}.b0").parse().unwrap();
    assert_eq!(thread_on(&doc, image).designation, "M10x1");
    assert_eq!(thread_on(&doc, rod).designation, "M10x1.5");
}

#[test]
fn a_copy_cut_shorter_keeps_its_thread_in_its_place() {
    let (mut doc, rod, face) = linked_rod("cut-linked-threads");
    let (copy, copied) = patterned(&mut doc, rod, &face, json!({}));
    round(&doc, &copied, 30.0, 12.0);
    assert_eq!(
        known(&doc, copy),
        (vec![[[30.0, 0.0, 0.0], [30.0, 0.0, 20.0]]], vec![])
    );
    // Another face than the copier could have left there.
    round(&doc, &copied, 31.0, 12.0);
    assert_eq!(known(&doc, copy), (vec![], vec![ThreadProblem::FaceGone]));
}

#[test]
fn a_copy_without_its_thread_says_why() {
    let (mut doc, rod, face) = linked_rod("lost-linked-threads");
    // Its face is no cylinder any more (none given for its name).
    let (copy, _) = patterned(&mut doc, rod, &face, json!({}));
    assert_eq!(known(&doc, copy), (vec![], vec![ThreadProblem::FaceGone]));
    // A scaled one no size of its series is small enough for: 0.5 mm.
    let (scaled, copied) = patterned(&mut doc, rod, &face, scaled_by(0.05));
    round_at(&doc, &copied, [30.0, 0.0, 0.0], 0.25, 1.0);
    assert_eq!(known(&doc, scaled), (vec![], vec![ThreadProblem::Scaled]));
    // A link without the record.
    let old = with_records(&doc, |_| None);
    assert_eq!(known(&old, copy), (vec![], vec![ThreadProblem::NotRead]));
}

/// A pattern's `scale`, about the origin where the rod stands.
fn scaled_by(factor: f64) -> Value {
    json!({"scale": factor, "scale_center": {"type": "origin"}})
}

/// The document with the records of its linked bodies' threads made `into`.
fn with_records(
    doc: &Document<MockKernel>,
    into: impl Fn(LinkedThreads) -> Option<LinkedThreads>,
) -> Document<MockKernel> {
    let mut state = doc.state().clone();
    for feature in &mut state.features {
        if let FeatureDef::Base(base) = &mut Arc::make_mut(feature).def {
            for source in base.bodies.iter_mut().filter_map(|b| b.source.as_mut()) {
                source.threads = source.threads.take().and_then(&into);
            }
        }
    }
    let mut old = Document::from_state(MockKernel::default(), state);
    old.recompute();
    old
}

#[test]
fn a_scaled_copy_has_the_size_of_its_series_that_suits_it() {
    let (mut doc, rod, face) = linked_rod("scaled-linked-threads");
    let (copy, copied) = patterned(&mut doc, rod, &face, scaled_by(0.5));
    round_at(&doc, &copied, [30.0, 0.0, 0.0], 2.5, 10.0);
    // A countersink's cone counts by the copy's own pitch.
    let cone = EndCone {
        junction: 10.0,
        near: 10.0,
        far: 14.0,
        slope: 1.0,
    };
    doc.kernel().end_cones.replace(vec![(false, cone)]);
    let thread = thread_on(&doc, copy);
    assert_eq!(
        (thread.designation.as_str(), thread.class.as_str()),
        ("M5x0.8", "6g")
    );
    assert_eq!((thread.major, thread.pitch), (5.0, 0.8));
    let close = |a: [f64; 3], b: [f64; 3]| assert!(mitcad_vec3::distance(a, b) < 1e-9, "{a:?}");
    close(thread.start, [30.0, 0.0, 0.0]);
    close(thread.end, [30.0, 0.0, 10.0]);
    close(thread.reach_end, [30.0, 0.0, 10.8]);
    assert!((thread.face_diameter - 5.0).abs() < 1e-9);
    doc.kernel().end_cones.replace(vec![]);
    // The view draws it so, and the original as it was.
    let listed = drawn(&doc, copy);
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0]["designation"], "M5x0.8");
    assert_eq!(listed[0]["major_diameter"], 5.0);
    assert_eq!(listed[0]["radius"], 2.5);
    assert_eq!(drawn(&doc, rod)[0]["designation"], "M10x1.5");
    // A mirror's copy of it has it too.
    let mirror = add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "bodies", "bodies": [copy]}, "plane": "yz"}),
    );
    round_at(
        &doc,
        &format!("{mirror}:inst1({copied})"),
        [-30.0, 0.0, 0.0],
        2.5,
        10.0,
    );
    let image: BodyUid = format!("{mirror}.b0").parse().unwrap();
    assert_eq!(thread_on(&doc, image).designation, "M5x0.8");
    // A record made before the sizes given were kept: the body's own thread
    // is known, the scaled copy's not.
    let old = with_records(&doc, |mut threads| {
        threads.revision = 2;
        for thread in &mut threads.cosmetic {
            thread.given = None;
        }
        Some(threads)
    });
    round(&old, &face, 0.0, 20.0);
    round_at(&old, &copied, [30.0, 0.0, 0.0], 2.5, 10.0);
    assert_eq!(thread_on(&old, rod).designation, "M10x1.5");
    assert_eq!(known(&old, copy), (vec![], vec![ThreadProblem::NotRead]));
}
