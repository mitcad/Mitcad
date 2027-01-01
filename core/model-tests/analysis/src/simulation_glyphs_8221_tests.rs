// SPDX-License-Identifier: MIT
//! Which bodies a study's glyphs are worked out from, and how often
//! (mitcad#8221, GitHub #2214: New Study's OK held the window while every
//! body of the study was triangulated for glyphs it did not have): only a
//! body that a support, a load or a contact names is triangulated, once
//! while its shape stays, and a read that is cancelled in a triangulation is
//! an error and keeps nothing. On the mock kernel, which counts its
//! triangulations.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, RecomputeMonitor};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) {
    doc.command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
}

fn block(x: f64, height: f64) -> Value {
    json!({"type": "box", "plane": "xy", "corner": [x, 0], "length": 10, "width": 10,
           "height": height, "operation": "new_body"})
}

/// Two blocks apart, F1 and F2, both in the study S, which has nothing else.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    for x in [0.0, 50.0] {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": block(x, 10.0)}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "S", "bodies": ["F1.b0", "F2.b0"]}),
    );
    doc
}

fn floor(name: &str) -> Value {
    json!({"name": name, "faces": ["F1:bottom"], "type": "fixed"})
}

/// The answer's glyphs and how many bodies were triangulated for it.
fn glyphs(doc: &Document<MockKernel>, query: Value) -> (Vec<Value>, usize) {
    let before = doc.kernel().count("triangle_mesh_faces");
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    let answer: Value = serde_json::from_str(&answer).unwrap();
    let made = doc.kernel().count("triangle_mesh_faces") - before;
    (answer["glyphs"].as_array().unwrap().clone(), made)
}

#[test]
fn only_a_named_body_is_triangulated_and_once() {
    let mut doc = design();
    let of_study = || json!({"query": "simulation_glyphs", "study": "S"});
    // The reported case: a new study.
    assert_eq!(glyphs(&doc, of_study()), (Vec::new(), 0));

    // A panel's support before its OK, then the study's own.
    let (drawn, made) = glyphs(
        &doc,
        json!({"query": "simulation_glyphs", "study": "S", "support": floor("Floor")}),
    );
    assert_eq!((drawn.len(), made), (1, 1), "the first block alone");
    assert!(!drawn[0]["anchors"].as_array().unwrap().is_empty());
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "S", "supports": [floor("Floor")]}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "Other", "bodies": ["F1.b0"]}),
    );
    assert_eq!(glyphs(&doc, of_study()), (drawn, 0));

    // Gravity names no body and acts at the middle of each.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "S", "loads": [
            {"name": "Weight", "type": "gravity", "acceleration": [0, 0, -9810]}]}),
    );
    let (drawn, made) = glyphs(&doc, of_study());
    assert_eq!(made, 0);
    let middles: Vec<&Value> = drawn[1]["arrows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|arrow| &arrow["at"])
        .collect();
    assert_eq!(middles, [&json!([5.0, 5.0, 5.0]), &json!([55.0, 5.0, 5.0])]);

    // The block made higher is another surface.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": block(0.0, 30.0)}),
    );
    let (drawn, made) = glyphs(&doc, of_study());
    assert_eq!(made, 1);
    assert_eq!(drawn[1]["arrows"][0]["at"], json!([5.0, 5.0, 15.0]));
}

/// The read that the user's next action cancels in the triangulation is an
/// error, not a study without glyphs, and the next read answers in full.
#[test]
fn a_cancelled_read_keeps_no_body_without_a_surface() {
    let mut doc = design();
    let query = json!({"query": "simulation_glyphs", "study": "S", "support": floor("Floor")});
    let monitor = Arc::new(RecomputeMonitor::new());
    let canceller = {
        let monitor = Arc::clone(&monitor);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            monitor.cancel();
        })
    };
    doc.kernel().meshes_wait_for_cancel.set(true);
    doc.set_monitor(Some(monitor));
    let answer = doc.query(&query.to_string());
    canceller.join().unwrap();
    assert!(answer.is_err(), "a cancelled read answered {answer:?}");
    doc.kernel().meshes_wait_for_cancel.set(false);
    doc.set_monitor(Some(Arc::new(RecomputeMonitor::new())));
    let (drawn, made) = glyphs(&doc, query);
    assert_eq!((drawn.len(), made), (1, 1));
}
