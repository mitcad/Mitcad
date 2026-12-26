// SPDX-License-Identifier: MIT
//! Modelled threads and the cones at threads' ends in the interference check
//! (mitcad#6703) with the mock kernel (`MockKernel::box_interferences`): one
//! modelled thread compared by its nominal size, two left alone, own
//! diameters that add material not excused; how far a thread reaches into a
//! cone, cosmetic and modelled (`MockKernel::end_cones`, `spans_along`); and a
//! modelled thread on a mirrored body. The volumes with the kernel are
//! `cli.interference_modeled_threads`.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::analysis::EndCone;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::testing::MockKernel;
use mitcad_model::thread_mates::{ResolvedThread, Unsupported};
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

const PLATE: &str = "F1.b0";
const ROD: &str = "F3.b0";

/// The mock with the plate's top as a plane, which the hole is put on, and
/// the rod's side about its real axis (the mock's own is the middle of the
/// rod's box, off the hole's), as the tests of two cosmetic threads have it.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_interferences.set(true);
    kernel.box_faces.set(true);
    kernel.face_cylinders.borrow_mut().insert(
        "F3:side0".to_owned(),
        Cylinder {
            axis: Axis {
                origin: [0.0, 0.0, -10.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 5.0,
            length: 20.0,
            internal: false,
        },
    );
    kernel
}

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

/// `base` with the fields of `over`.
fn with(mut base: Value, over: &Value) -> Value {
    for (key, value) in over.as_object().unwrap() {
        base[key] = value.clone();
    }
    base
}

/// A plate (F1) with an M10x1.5 6H hole (F2), its thread with the fields
/// `hole`, and a rod through it (F3) with an M10x1.5 6g Thread (F4) with the
/// fields `rod`.
fn joint(hole: &Value, rod: &Value) -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [-20, -20], "length": 40, "width": 40,
               "height": 5, "operation": "new_body"}),
    );
    add(
        &mut doc,
        json!({"type": "hole", "diameter": 8.5, "extent": {"type": "through_all"},
               "placement": {"type": "face", "body": PLATE, "face": "F1:top", "points": [[0, 0, 5]]},
               "thread": with(json!({"designation": "M10x1.5", "class": "6H"}), hole)}),
    );
    add(
        &mut doc,
        json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 10, "height": 20,
               "symmetric": true, "operation": "new_body"}),
    );
    add(
        &mut doc,
        with(
            json!({"type": "thread", "faces": [{"body": ROD, "face": "F3:side0"}],
                   "thread": {"designation": "M10x1.5", "class": "6g"}}),
            rod,
        ),
    );
    doc
}

/// The one pair of the check.
fn pair(doc: &Document<MockKernel>) -> Value {
    let answer = doc
        .query(&json!({"query": "interference"}).to_string())
        .unwrap();
    let answer: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(answer["pairs"].as_array().unwrap().len(), 1, "{answer}");
    answer["pairs"][0].clone()
}

/// The one thread of a body.
fn thread_on(doc: &Document<MockKernel>, body: &str) -> ResolvedThread {
    let body: BodyUid = body.parse().unwrap();
    let known = doc.mating_threads_on(&BTreeSet::from([body]));
    assert_eq!(known.problems(body).count(), 0);
    assert_eq!(known.modeled_problems(body).count(), 0);
    let threads: Vec<&ResolvedThread> = known.of(body).collect();
    assert_eq!(threads.len(), 1, "{threads:?}");
    threads[0].clone()
}

fn along(thread: &ResolvedThread, point: [f64; 3]) -> f64 {
    let axis: [f64; 3] = std::array::from_fn(|i| thread.end[i] - thread.start[i]);
    let length = axis.iter().map(|v| v * v).sum::<f64>().sqrt();
    (0..3)
        .map(|i| (point[i] - thread.start[i]) * axis[i] / length)
        .sum()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn one_modelled_thread_is_compared_and_two_are_left_alone() {
    let plain = json!({});
    let modeled = json!({"modeled": true});
    for (hole, rod) in [(&plain, &modeled), (&modeled, &plain)] {
        let found = pair(&joint(hole, rod));
        assert_eq!(found["threads"][0]["status"], "matching", "{found}");
        let relation = &found["threads"][0];
        assert_eq!(relation["internal"]["modeled"], hole == &modeled);
        assert_eq!(relation["external"]["modeled"], rod == &modeled);
    }
    let found = pair(&joint(&modeled, &modeled));
    assert_eq!(found["kind"], "solid", "{found}");
    assert_eq!(found["excused_volume"], 0.0);
    assert!(found.get("threads").is_none(), "{found}");
    assert!(found.get("diagnostics").is_none(), "{found}");
}

#[test]
fn a_modelled_threads_wrong_pitch_is_told() {
    let fine = json!({"modeled": true, "thread": {"designation": "M10x1", "class": "6g"}});
    let found = pair(&joint(&json!({}), &fine));
    assert_eq!(found["kind"], "thread_mismatch", "{found}");
    assert_eq!(found["threads"][0]["differs"], json!(["pitch"]));
}

#[test]
fn diameters_that_add_material_are_unsupported_and_smaller_ones_match() {
    let own = |pitch: f64| {
        json!({"modeled": true,
               "diameters": {"major": 10, "minor": 8.3762, "pitch": pitch}})
    };
    let found = pair(&joint(&json!({}), &own(9.2257)));
    let relation = &found["threads"][0];
    assert_eq!(relation["status"], "unsupported", "{found}");
    assert_eq!(relation["explanation"], Unsupported::OwnDiameters.text());
    assert_eq!(found["kind"], "solid");
    assert_eq!(found["excused_volume"], 0.0);
    let found = pair(&joint(&json!({}), &own(8.9)));
    assert_eq!(found["threads"][0]["status"], "matching", "{found}");
}

#[test]
fn a_thread_reaches_into_a_cone_at_its_end() {
    let reached = |doc: &Document<MockKernel>, cone: f64, grooves: Option<f64>| {
        doc.kernel().end_cones.borrow_mut().clear();
        doc.kernel().spans_along.borrow_mut().clear();
        let length = {
            let thread = thread_on(doc, PLATE);
            along(&thread, thread.end)
        };
        doc.kernel().end_cones.borrow_mut().push((
            true,
            EndCone {
                junction: length,
                near: length,
                far: length + cone,
                slope: 1.0,
            },
        ));
        if let Some(past) = grooves {
            doc.kernel()
                .spans_along
                .borrow_mut()
                .insert("F2:thread(F2:hole0.wall)".to_owned(), [0.0, length + past]);
        }
        let thread = thread_on(doc, PLATE);
        assert!(close(along(&thread, thread.end), length), "{thread:?}");
        assert_eq!(thread.reach_start, thread.start);
        (
            along(&thread, thread.reach_end) - length,
            thread.end_unknown,
        )
    };
    // Cosmetic: the whole of a short cone, a pitch of a long one.
    let cosmetic = joint(&json!({}), &json!({}));
    let (reach, unknown) = reached(&cosmetic, 1.2, None);
    assert!(close(reach, 1.2) && !unknown, "{reach}");
    assert!(close(reached(&cosmetic, 4.0, None).0, 1.5));
    // Modelled: as far as its grooves run; not known, none of it.
    let modeled = joint(&json!({"modeled": true}), &json!({}));
    assert!(close(reached(&modeled, 1.2, Some(1.2)).0, 1.2));
    assert!(close(reached(&modeled, 1.2, Some(0.3)).0, 0.3));
    assert!(close(reached(&modeled, 1.2, Some(0.0)).0, 0.0));
    let (reach, unknown) = reached(&modeled, 1.2, None);
    assert!(close(reach, 0.0) && unknown, "{reach}");
}

#[test]
fn a_mirrored_modelled_thread_is_the_original_moved() {
    let mut doc = joint(&json!({"modeled": true}), &json!({}));
    let original = thread_on(&doc, PLATE);
    add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "bodies", "bodies": [PLATE]},
               "plane": {"origin": [40, 0, 0], "normal": [1, 0, 0]}}),
    );
    let copy = thread_on(&doc, "F5.b0");
    assert!(copy.modeled.is_some());
    assert_eq!(copy.text_with_class(), original.text_with_class());
    for (copied, made) in [(copy.start, original.start), (copy.end, original.end)] {
        assert!(
            close(copied[0], 80.0 - made[0])
                && close(copied[1], made[1])
                && close(copied[2], made[2]),
            "{copied:?} {made:?}"
        );
    }
    assert_eq!(thread_on(&doc, PLATE), original);
    // The `threads` query lists the original alone, as before.
    let listed = doc.query(&json!({"query": "threads"}).to_string()).unwrap();
    let listed: Value = serde_json::from_str(&listed).unwrap();
    assert!(
        listed
            .as_array()
            .unwrap()
            .iter()
            .all(|thread| thread["body"] != "F5.b0"),
        "{listed}"
    );
}
