// SPDX-License-Identifier: MIT
//! The sketch's section snaps read in the background (mitcad#4098): the
//! `plane_geometry` query with `section` cuts each body under the read's
//! cancel (a cancel stops it inside a body's section too) and keeps each
//! body's section once made, so that a read the user's next edit cancels is
//! continued by the next one instead of starting over. What it keeps stays
//! while the body, its place against the plane and the plane stay, and goes
//! once one of them changes or the body is hidden; a sketch edit leaves it.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::RecomputeMonitor;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::testing::MockKernel;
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

/// The kernel's body sections so far.
fn sections(doc: &Document<MockKernel>) -> usize {
    doc.kernel().count("section_curves")
}

const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn extrude(sketch: &str, distance: f64) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": REGION}],
           "extent": {"type": "distance", "distance": distance}, "operation": "new_body"})
}

/// Two blocks 20 mm high side by side on XY (F2.b0 and F4.b0, the second
/// made by F4) and a sketch on a plane 10 mm up, through both: the
/// document and the sketch's uid.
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

fn bodies(items: &[Value]) -> BTreeSet<String> {
    items
        .iter()
        .map(|i| i["body"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn each_bodys_section_is_kept_while_it_stays() {
    let (mut doc, sketch) = two_blocks();
    let before = sections(&doc);
    let full = plane_section(&doc, &sketch);
    assert_eq!(full.len(), 8, "{full:?}");
    assert_eq!(
        bodies(&full),
        BTreeSet::from(["F2.b0".to_owned(), "F4.b0".to_owned()]),
        "{full:?}"
    );
    assert_eq!(sections(&doc), before + 2);

    // Read again: nothing is cut again, the answer is the same.
    assert_eq!(plane_section(&doc, &sketch), full);
    assert_eq!(sections(&doc), before + 2);

    // A line drawn in the sketch (the edit that cancels a read in the
    // application) leaves the bodies and the plane: kept.
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch, "start": [5, 5], "end": [15, 5]}),
    );
    assert_eq!(plane_section(&doc, &sketch), full);
    assert_eq!(sections(&doc), before + 2);

    // The second block made higher: its shape changed, only it is cut
    // again.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F4", "def": extrude("F3", 30.0)}),
    );
    let higher = plane_section(&doc, &sketch);
    assert_eq!(higher.len(), 8, "{higher:?}");
    assert_eq!(sections(&doc), before + 3);

    // Hidden, it is left out and its section goes; shown again, it is cut
    // again.
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": "F4.b0", "visible": false}),
    );
    let one = plane_section(&doc, &sketch);
    assert_eq!(
        bodies(&one),
        BTreeSet::from(["F2.b0".to_owned()]),
        "{one:?}"
    );
    assert_eq!(sections(&doc), before + 3);
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": "F4.b0", "visible": true}),
    );
    assert_eq!(plane_section(&doc, &sketch), higher);
    assert_eq!(sections(&doc), before + 4);
}

#[test]
fn a_cancelled_read_keeps_the_bodies_it_finished_and_the_next_goes_on() {
    let full = {
        let (doc, sketch) = two_blocks();
        plane_section(&doc, &sketch)
    };
    let (mut doc, sketch) = two_blocks();
    let before = sections(&doc);
    // The user's edit cancels the read while the kernel cuts the first
    // body, which it still finishes: the read stops before the second.
    let monitor = Arc::new(RecomputeMonitor::new());
    doc.set_monitor(Some(monitor.clone()));
    *doc.kernel().cancel_on.borrow_mut() = Some(("section_curves", monitor.clone()));
    let answer = doc.query(&section_request(&sketch));
    assert!(monitor.is_cancelled());
    assert!(answer.is_err(), "a cancelled read answered {answer:?}");
    assert_eq!(sections(&doc), before + 1);
    doc.kernel().cancel_on.borrow_mut().take();
    doc.set_monitor(None);

    // The edit is made; the next read cuts only the body left and answers
    // in full, as a read never cancelled.
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch, "start": [5, 5], "end": [15, 5]}),
    );
    assert_eq!(plane_section(&doc, &sketch), full);
    assert_eq!(sections(&doc), before + 2);
}

#[test]
fn a_section_stopped_inside_by_the_cancel_is_not_kept() {
    let full = {
        let (doc, sketch) = two_blocks();
        plane_section(&doc, &sketch)
    };
    let (mut doc, sketch) = two_blocks();
    let before = sections(&doc);
    let interruptible = doc.kernel().count("interruptible");
    // The kernel's section runs under the read's monitor and stops inside
    // once it is cancelled (`stop_on_cancel`, as the geometry does).
    let monitor = Arc::new(RecomputeMonitor::new());
    doc.set_monitor(Some(monitor.clone()));
    doc.kernel().stop_on_cancel.set(true);
    *doc.kernel().cancel_on.borrow_mut() = Some(("section_curves", monitor.clone()));
    let answer = doc.query(&section_request(&sketch));
    assert!(answer.is_err(), "a cancelled read answered {answer:?}");
    assert_eq!(sections(&doc), before + 1);
    assert_eq!(doc.kernel().count("interruptible"), interruptible + 1);
    doc.kernel().cancel_on.borrow_mut().take();
    doc.kernel().stop_on_cancel.set(false);
    doc.set_monitor(None);

    // The stopped section is no section of nothing: both bodies are cut.
    assert_eq!(plane_section(&doc, &sketch), full);
    assert_eq!(sections(&doc), before + 3);
}
