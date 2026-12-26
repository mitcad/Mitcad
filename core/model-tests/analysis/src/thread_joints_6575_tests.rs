// SPDX-License-Identifier: MIT
//! Mating cosmetic threads in the interference check (mitcad#6575) with the
//! mock kernel (`MockKernel::box_interferences`: the overlap of the bodies'
//! bounding boxes; it takes no rings off an overlap): threads that differ
//! are told and nothing of them is excused; an overlap that cannot be split
//! stays whole with why, and so does a pair with a thread that failed; the
//! recognition turned off, in the query and in a kept check; and the threads
//! a linked design's body records, which a link saved before them gets when
//! its file is next read. The volumes with the kernel are
//! `cli.interference_cosmetic_threads`.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::testing::MockKernel;
use mitcad_model::thread_mates::ThreadProblem;
use mitcad_model::{Document, FeatureStatus, FileFormat, InsertOptions};
use mitcad_model_api::{AnalysisApi, DocumentApi};

const PLATE: &str = "F1.b0";
const ROD: &str = "F3.b0";

/// What the plate and the rod share by the mock's boxes, mm³: it bounds a
/// cylinder from its centre to its radius, so the rod's box is 5 x 5 wide,
/// 5 of its height in the plate.
const OVERLAP: f64 = 125.0;

/// The mock with the plate's top as a plane, which the hole is put on, and
/// the rod's side about its real axis (the mock's own is the middle of the
/// rod's box, off the hole's). Every document here has it, also one that
/// opens or links the design: it evaluates the design again.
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

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn add(doc: &mut Document<MockKernel>, definition: Value) {
    command(doc, json!({"cmd": "add_feature", "def": definition}));
}

fn thread(designation: &str, face: &str) -> Value {
    json!({"type": "thread", "faces": [{"body": ROD, "face": face}],
           "thread": {"designation": designation, "class": "6g"}})
}

/// A 40 x 40 x 5 plate (F1) with a tapped M10x1.5 6H hole at its middle
/// (F2) and a rod 10 across and 20 long through it (F3) with a cosmetic
/// thread of the size `designation` (F4): their boxes share [`OVERLAP`].
fn joint(designation: &str) -> Document<MockKernel> {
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
               "thread": {"designation": "M10x1.5", "class": "6H"}}),
    );
    add(
        &mut doc,
        json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 10, "height": 20,
               "symmetric": true, "operation": "new_body"}),
    );
    add(&mut doc, thread(designation, "F3:side0"));
    for entry in doc.features() {
        assert_eq!(
            doc.status(entry.uid),
            Some(&FeatureStatus::Ok),
            "{}",
            entry.name
        );
    }
    doc
}

/// The one pair of the check.
fn pair(doc: &Document<MockKernel>, extra: Value) -> Value {
    let mut request = json!({"query": "interference"});
    for (key, value) in extra.as_object().unwrap() {
        request[key] = value.clone();
    }
    let answer = query(doc, request);
    assert_eq!(answer["pairs"].as_array().unwrap().len(), 1, "{answer}");
    answer["pairs"][0].clone()
}

/// Its keys without the recognition.
fn is_bare(pair: &Value) -> bool {
    let mut keys: Vec<&str> = pair
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    keys == ["a", "b", "names", "volume"]
}

#[test]
fn threads_that_differ_are_told_and_nothing_is_excused() {
    let doc = joint("M10x1");
    let found = pair(&doc, json!({}));
    assert_eq!(found["kind"], "thread_mismatch", "{found}");
    assert_eq!(found["volume"], OVERLAP);
    assert_eq!(found["excused_volume"], 0.0);
    assert_eq!(found["remaining_volume"], OVERLAP);
    assert!(found.get("diagnostics").is_none(), "{found}");
    let relation = &found["threads"][0];
    assert_eq!(relation["status"], "mismatching");
    assert_eq!(relation["differs"], json!(["pitch"]));
    assert_eq!(relation["internal"]["body"], PLATE);
    assert_eq!(relation["internal"]["side"], "a");
    assert_eq!(relation["internal"]["text_with_class"], "M10x1.5 6H");
    assert_eq!(relation["external"]["body"], ROD);
    assert_eq!(relation["external"]["designation"], "M10x1");
    assert_eq!(relation["external"]["class"], "6g");
    assert_eq!(relation["external"]["pitch"], 1.0);
    let text = doc
        .analysis(&json!({"query": "interference"}).to_string(), false)
        .unwrap();
    assert!(text.contains("Interferences: 1"), "{text}");
    assert!(
        text.contains("Thread mismatch: M10x1 in M10x1.5: pitch"),
        "{text}"
    );
    assert!(!text.contains("Threaded joints"), "{text}");
}

#[test]
fn an_overlap_that_cannot_be_split_stays_whole_with_why() {
    let doc = joint("M10x1.5");
    let found = pair(&doc, json!({}));
    assert_eq!(found["kind"], "solid", "{found}");
    assert_eq!(found["remaining_volume"], OVERLAP);
    assert_eq!(found["threads"][0]["status"], "matching");
    let notes = found["diagnostics"].as_array().unwrap();
    assert_eq!(notes.len(), 1, "{found}");
    let note = notes[0].as_str().unwrap();
    assert!(note.contains("could not be split"), "{note}");
}

#[test]
fn a_thread_that_failed_leaves_the_pair_with_a_note() {
    let mut doc = joint("M10x1.5");
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F4", "def": thread("M10x1.5", "F3:side7")}),
    );
    let failed = doc.features().last().unwrap().uid;
    assert!(
        matches!(doc.status(failed), Some(FeatureStatus::Failed(_))),
        "{:?}",
        doc.status(failed)
    );
    let found = pair(&doc, json!({}));
    assert_eq!(found["kind"], "solid", "{found}");
    assert_eq!(found["excused_volume"], 0.0);
    assert!(found.get("threads").is_none(), "{found}");
    assert_eq!(
        found["diagnostics"],
        json!([ThreadProblem::Failed.text()]),
        "{found}"
    );
}

#[test]
fn the_recognition_is_turned_off_in_the_query_and_in_a_kept_check() {
    let mut doc = joint("M10x1");
    assert!(is_bare(&pair(&doc, json!({"threads": false}))));
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "interference"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "interference", "threads": false}}),
    );
    let saved = doc.to_json();
    let written: Value = serde_json::from_str(&saved).unwrap();
    // On is left out, as in a check kept before it was there.
    assert!(
        written["analyses"][0].get("threads").is_none(),
        "{}",
        written["analyses"]
    );
    assert_eq!(written["analyses"][1]["threads"], false);
    let mut loaded = Document::from_json(&saved, kernel()).unwrap();
    command(&mut loaded, json!({"cmd": "recompute"}));
    let on = pair(&loaded, json!({"name": "Interference1"}));
    assert_eq!(on["kind"], "thread_mismatch", "{on}");
    assert!(is_bare(&pair(&loaded, json!({"name": "Interference2"}))));
    // The query's own option goes before the kept one.
    let asked = pair(&loaded, json!({"name": "Interference2", "threads": true}));
    assert_eq!(asked["kind"], "thread_mismatch", "{asked}");
}

fn linked_rod(dir: &Path) -> Document<MockKernel> {
    std::fs::create_dir_all(dir).unwrap();
    joint("M10x1.5")
        .save_file(&dir.join("joint.mitcad"), FileFormat::Auto)
        .unwrap();
    let mut doc = Document::new(kernel());
    let options = InsertOptions {
        link: true,
        base: Some(dir.to_path_buf()),
        ..InsertOptions::default()
    };
    doc.insert_component("joint.mitcad", &options).unwrap();
    doc
}

#[test]
fn a_linked_design_records_its_threads_and_an_older_link_gets_them_once() {
    let dir = mitcad_model::testing::unique_temp_dir("linked-cosmetic-threads");
    let doc = linked_rod(&dir);
    let bodies: BTreeSet<BodyUid> = doc.bodies().iter().map(|body| body.uid).collect();
    assert_eq!(bodies.len(), 2);
    let known = doc.mating_threads_on(&bodies);
    let mut sizes: Vec<(String, bool)> = bodies
        .iter()
        .flat_map(|body| known.of(*body))
        .map(|thread| (thread.text_with_class(), thread.internal))
        .collect();
    sizes.sort();
    assert_eq!(
        sizes,
        [
            ("M10x1.5 6H".to_owned(), true),
            ("M10x1.5 6g".to_owned(), false)
        ]
    );
    assert!(bodies.iter().all(|body| known.problems(*body).count() == 0));

    // Linked before the record was there: said, until the file is read.
    let mut state = doc.state().clone();
    for feature in &mut state.features {
        if let FeatureDef::Base(base) = &mut Arc::make_mut(feature).def {
            for source in base.bodies.iter_mut().filter_map(|b| b.source.as_mut()) {
                source.threads = None;
            }
        }
    }
    let mut old = Document::from_state(kernel(), state);
    old.recompute();
    let unknown = old.mating_threads_on(&bodies);
    for body in &bodies {
        assert!(unknown.of(*body).next().is_none());
        assert!(unknown.problems(*body).eq([ThreadProblem::NotRead]));
    }
    let messages = old.update_links(Some(&dir)).unwrap();
    assert_eq!(messages, Vec::<String>::new());
    assert_eq!(old.mating_threads_on(&bodies), known);
    mitcad_model::testing::remove_temp(&dir);
}
