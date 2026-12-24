// SPDX-License-Identifier: MIT
//! The sketch's section read gives way to the user's edit while a body's
//! section runs long (mitcad#4163): the kernel cannot stop inside one face's
//! intersection with the plane, so the body's section goes on past the
//! read's cancel (`Kernel::continued_section_curves`) and the next read
//! takes it. Here the mock kernel's section runs until the test opens it,
//! deaf to any cancel, as one slow face of a large assembly: the read the
//! edit cancels returns and the edit is made while the section still runs,
//! and the next reads complete with the section the first one started, not
//! started again; what they keep stays valid. The tests look at that order,
//! not at the time it takes, which a busy machine stretches.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::RecomputeMonitor;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::testing::{MockKernel, SectionHold};
use mitcad_model_api::DocumentApi;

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

/// [`two_blocks`] whose kernel's sections run, each on a thread of its own
/// and deaf to any cancel, until the hold is opened.
fn slow_two_blocks() -> (Document<MockKernel>, String, Arc<SectionHold>) {
    let (doc, sketch) = two_blocks();
    let hold = Arc::new(SectionHold::default());
    *doc.kernel().continued_section_hold.borrow_mut() = Some(Arc::clone(&hold));
    (doc, sketch, hold)
}

fn bodies(items: &[Value]) -> BTreeSet<String> {
    items
        .iter()
        .map(|i| i["body"].as_str().unwrap().to_owned())
        .collect()
}

/// A monitor that another thread cancels soon after a section began, as the
/// user's edit cancels the background read while the kernel cuts a body;
/// the thread gives whether one began.
fn cancelled_in_a_section(hold: &Arc<SectionHold>) -> (Arc<RecomputeMonitor>, JoinHandle<bool>) {
    let monitor = Arc::new(RecomputeMonitor::new());
    let canceller = {
        let monitor = Arc::clone(&monitor);
        let hold = Arc::clone(hold);
        std::thread::spawn(move || {
            let begun = hold.wait_begun();
            // The read waits for the section by now, most of the time; one
            // cancelled earlier gives way too.
            std::thread::sleep(Duration::from_millis(50));
            monitor.cancel();
            begun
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
    let (mut doc, sketch, hold) = slow_two_blocks();
    let before = sections(&doc);

    // The read runs under the job's monitor; the user's edit cancels it
    // while the kernel cuts the first body.
    let (monitor, canceller) = cancelled_in_a_section(&hold);
    doc.set_monitor(Some(monitor));
    let answer = doc.query(&section_request(&sketch));
    assert!(answer.is_err(), "a cancelled read answered {answer:?}");
    doc.set_monitor(None);
    // The edit is applied once the read returned.
    add_line(&mut doc, &sketch);
    assert!(
        hold.holds(),
        "the edit waited for the section of the read it cancelled"
    );
    assert!(canceller.join().unwrap(), "a section began");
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
    hold.open();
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
    let (mut doc, sketch, hold) = slow_two_blocks();
    let before = sections(&doc);
    for edit in 1..=5 {
        let (monitor, canceller) = cancelled_in_a_section(&hold);
        doc.set_monitor(Some(monitor));
        let answer = doc.query(&section_request(&sketch));
        doc.set_monitor(None);
        assert!(
            answer.is_err(),
            "edit {edit}: a cancelled read answered {answer:?}"
        );
        add_line(&mut doc, &sketch);
        assert!(hold.holds(), "edit {edit} waited for the section");
        assert!(canceller.join().unwrap(), "a section began");
        // The first body's section goes on; no read started it again.
        assert_eq!(sections(&doc), before + 1, "edit {edit}");
        assert_eq!(doc.kernel().continued_sections.len(), 1, "edit {edit}");
    }
    // The edits pause and the section returns: the read takes it and cuts
    // the second body.
    hold.open();
    let answer = plane_section(&doc, &sketch);
    assert_eq!(answer, full);
    assert_eq!(sections(&doc), before + 2, "each body cut once");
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
    let (mut doc, sketch, hold) = slow_two_blocks();
    let before = sections(&doc);
    let (monitor, canceller) = cancelled_in_a_section(&hold);
    doc.set_monitor(Some(monitor));
    let answer = doc.query(&section_request(&sketch));
    doc.set_monitor(None);
    assert!(canceller.join().unwrap(), "a section began");
    assert!(answer.is_err(), "a cancelled read answered {answer:?}");
    assert_eq!(doc.kernel().continued_sections.len(), 1);

    // The first block made higher (the sketch's plane, offset from its top
    // face, moves with it): both bodies are cut as they are now.
    command(&mut doc, edit);
    hold.open();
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
