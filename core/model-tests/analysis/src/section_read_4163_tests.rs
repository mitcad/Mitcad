// SPDX-License-Identifier: MIT
//! The sketch's section read gives way to the user's edit within a bound
//! while a body's section runs long (mitcad#4163): the kernel cannot stop
//! inside one face's intersection with the plane, so the body's section goes
//! on past the read's cancel (`Kernel::continued_section_curves`) and the
//! next read takes it. Here the mock kernel's section takes 2 s, deaf to any
//! cancel, as one slow face of a large assembly: the read the edit cancels
//! returns at once, the edit is made, and the next reads complete with the
//! section the first one started, not started again; what they keep stays
//! valid.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::RecomputeMonitor;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// How long the mock kernel's section of a body takes, deaf to the cancel.
const SECTION_TIME: Duration = Duration::from_secs(2);

/// How long the edit may wait for the read it cancels: the ticket's "about
/// a second". Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below
/// `SECTION_TIME`, which the edit waited for before.
const BOUND: Duration = Duration::from_secs(1);

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn section_request(sketch: &str) -> String {
    json!({"query": "plane_geometry", "sketch": sketch, "section": true}).to_string()
}

fn plane_section(doc: &Document<MockKernel>, sketch: &str) -> Vec<Value> {
    let answer = doc
        .query(&section_request(sketch))
        .unwrap_or_else(|e| panic!("the section of {sketch}: {e}"));
    serde_json::from_str::<Value>(&answer)
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
}

/// The kernel's body sections made so far.
fn sections(doc: &Document<MockKernel>) -> usize {
    doc.kernel().count("section_curves")
}

const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn extrude(sketch: &str, distance: f64) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": REGION}],
           "extent": {"type": "distance", "distance": distance}, "operation": "new_body"})
}

/// Two blocks 20 mm high side by side on XY (F2.b0 and F4.b0) and a sketch
/// on a plane 10 mm below the first block's top face, through both: the
/// document and the sketch's uid (as in `section_read_4098_tests`).
fn two_blocks() -> (Document<MockKernel>, String) {
    let mut doc = Document::new(MockKernel::default());
    for (sketch, x) in [("F1", 0), ("F3", 100)] {
        command(&mut doc, json!({"cmd": "sketch.create"}));
        command(
            &mut doc,
            json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, 0],
                   "width": 60, "height": 40}),
        );
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": extrude(sketch, 20.0)}),
        );
    }
    let shape = doc
        .body_shape(BodyUid::new(FeatureUid(2), 0))
        .expect("the first block")
        .clone();
    let top = shape
        .faces
        .iter()
        .find(|f| f.role == "end")
        .expect("its top face")
        .clone();
    let plane = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": {"body": "F2.b0", "face": top.to_string()},
                              "distance": -10.0}}}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    let sketch = command(&mut doc, json!({"cmd": "sketch.create", "plane": plane}))["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    (doc, sketch)
}

/// [`two_blocks`] whose kernel's sections take [`SECTION_TIME`] each on a
/// thread of their own, deaf to any cancel.
fn slow_two_blocks() -> (Document<MockKernel>, String) {
    let (doc, sketch) = two_blocks();
    doc.kernel().continued_section_time.set(Some(SECTION_TIME));
    (doc, sketch)
}

fn bodies(items: &[Value]) -> BTreeSet<String> {
    items
        .iter()
        .map(|i| i["body"].as_str().unwrap().to_owned())
        .collect()
}

/// A monitor that another thread cancels `after` from now, as the user's
/// edit cancels the background read; the thread gives when it did.
fn cancelled_after(after: Duration) -> (Arc<RecomputeMonitor>, JoinHandle<Instant>) {
    let monitor = Arc::new(RecomputeMonitor::new());
    let canceller = {
        let monitor = Arc::clone(&monitor);
        std::thread::spawn(move || {
            std::thread::sleep(after);
            monitor.cancel();
            Instant::now()
        })
    };
    (monitor, canceller)
}

/// A line drawn in the sketch: the user's edit.
fn add_line(doc: &mut Document<MockKernel>, sketch: &str) {
    command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch, "start": [5, 5], "end": [15, 5]}),
    );
}

#[test]
fn an_edit_waits_little_while_a_bodys_section_runs_long() {
    let full = {
        let (doc, sketch) = two_blocks();
        plane_section(&doc, &sketch)
    };
    assert_eq!(full.len(), 8, "{full:?}");
    let (mut doc, sketch) = slow_two_blocks();
    let before = sections(&doc);

    // The read runs under the job's monitor; the user's edit cancels it
    // while the kernel cuts the first body.
    let (monitor, canceller) = cancelled_after(Duration::from_millis(200));
    doc.set_monitor(Some(monitor.clone()));
    let answer = doc.query(&section_request(&sketch));
    assert!(answer.is_err(), "a cancelled read answered {answer:?}");
    doc.set_monitor(None);
    // The edit is applied once the read returned.
    add_line(&mut doc, &sketch);
    let edited = Instant::now();
    let cancelled = canceller.join().unwrap();
    let waited = edited.duration_since(cancelled);
    assert!(
        waited < BOUND,
        "the edit waited {waited:?} for the read it cancelled (the section takes {SECTION_TIME:?})"
    );
    assert_eq!(
        sections(&doc),
        before + 1,
        "the first body's section started"
    );
    assert_eq!(
        doc.kernel().continued_sections.len(),
        1,
        "the first body's section goes on"
    );

    // The next read (under a monitor, as the application's) takes the
    // first body's section the cancelled read left, without cutting it
    // again, and answers in full, as a read never cancelled.
    doc.set_monitor(Some(Arc::new(RecomputeMonitor::new())));
    let next = plane_section(&doc, &sketch);
    doc.set_monitor(None);
    assert_eq!(next, full);
    assert_eq!(sections(&doc), before + 2, "each body cut once");
    assert!(doc.kernel().continued_sections.is_empty());

    // What it keeps stays valid: another edit, and the read answers the
    // same from what it kept, cutting nothing.
    add_line(&mut doc, &sketch);
    let asked = doc.kernel().count("continued_section_curves");
    assert_eq!(plane_section(&doc, &sketch), full);
    assert_eq!(sections(&doc), before + 2);
    assert_eq!(doc.kernel().count("continued_section_curves"), asked);
}

/// Several edits, each cancelling the read soon after it started: the
/// sections go on meanwhile, and the read completes once the edits pause,
/// each body cut once (the reporter's case: a line every few seconds, a
/// body's section longer than that).
#[test]
fn the_section_completes_over_a_few_edits() {
    let full = {
        let (doc, sketch) = two_blocks();
        plane_section(&doc, &sketch)
    };
    let (mut doc, sketch) = slow_two_blocks();
    let before = sections(&doc);
    let start = Instant::now();
    for _ in 0..5 {
        let (monitor, canceller) = cancelled_after(Duration::from_millis(300));
        doc.set_monitor(Some(monitor));
        let answer = doc.query(&section_request(&sketch));
        doc.set_monitor(None);
        add_line(&mut doc, &sketch);
        let edited = Instant::now();
        let cancelled = canceller.join().unwrap();
        // A read that completed before the cancel came answers.
        if let Ok(answer) = answer {
            let answer: Vec<Value> = serde_json::from_str::<Value>(&answer)
                .unwrap()
                .as_array()
                .unwrap()
                .clone();
            assert_eq!(answer, full);
            continue;
        }
        let waited = edited.duration_since(cancelled);
        assert!(waited < BOUND, "an edit waited {waited:?}");
    }
    // Five edits of 0.3 s, 1.5 s: the reads gave way each time, and the
    // sections went on.
    let answer = plane_section(&doc, &sketch);
    assert_eq!(answer, full);
    assert_eq!(sections(&doc), before + 2, "each body cut once");
    // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below the two
    // sections' `SECTION_TIME`, a third one started again and the edits'
    // 1.5 s.
    assert!(
        start.elapsed() < 2 * SECTION_TIME + Duration::from_secs(3),
        "{:?}: the sections were not started again",
        start.elapsed()
    );
}

/// The edit changed the body whose section the cancelled read left: the
/// next read does not take the old body's section, it cuts the body as it
/// is, and the section left for the old one is given up.
#[test]
fn a_section_left_for_a_changed_body_is_not_taken() {
    // The first block 25 mm high: the sketch's plane, 10 mm below its top
    // face, moves to 15 mm up and still cuts both.
    let edit = json!({"cmd": "edit_feature", "uid": "F2", "def": extrude("F1", 25.0)});
    let higher = {
        let (mut doc, sketch) = two_blocks();
        command(&mut doc, edit.clone());
        plane_section(&doc, &sketch)
    };
    assert_eq!(
        bodies(&higher),
        BTreeSet::from(["F2.b0".to_owned(), "F4.b0".to_owned()]),
        "{higher:?}"
    );
    let (mut doc, sketch) = slow_two_blocks();
    let before = sections(&doc);
    let (monitor, canceller) = cancelled_after(Duration::from_millis(200));
    doc.set_monitor(Some(monitor));
    let answer = doc.query(&section_request(&sketch));
    doc.set_monitor(None);
    canceller.join().unwrap();
    assert!(answer.is_err(), "a cancelled read answered {answer:?}");
    assert_eq!(doc.kernel().continued_sections.len(), 1);

    // The first block made higher (the sketch's plane, offset from its top
    // face, moves with it): both bodies are cut as they are now.
    command(&mut doc, edit);
    doc.set_monitor(Some(Arc::new(RecomputeMonitor::new())));
    let next = plane_section(&doc, &sketch);
    doc.set_monitor(None);
    assert_eq!(next, higher);
    assert_eq!(sections(&doc), before + 3);
    assert!(
        doc.kernel().continued_sections.is_empty(),
        "the old body's section given up"
    );
}
