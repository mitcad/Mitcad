// SPDX-License-Identifier: MIT
//! The tool of an Extrude's preview is made once (mitcad#6402): the preview
//! evaluates the extrusion as a new body, as the command has it (with the cut
//! scope the app keeps beside New Body and Join) and with the operation its
//! tool suggests, and each asked the kernel for the same tool, 9 s each for a
//! dense drawing's whole sketch. Counted by the mock kernel's record of what
//! it extruded. The bodies the tool touches are asked for once too: the
//! preview with the suggested operation has the same tool and the same bodies
//! before it.

use mitcad_model_commands::prelude::*;
use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, RegionKey};
use mitcad_model_api::DocumentApi;

/// A 10 x 10 block 20 deep under XY and a 6 x 6 square on its top face.
fn block_and_square() -> (Document<MockKernel>, FeatureUid, RegionKey) {
    let mut doc = Document::new(MockKernel::default());
    let base = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(base, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(base, &[&region], -20.0, "new_body", &[]), None)
        .unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let square = doc
        .add_rectangle(sketch, [2.0, 2.0], &num(6.0), &num(6.0))
        .unwrap()
        .region;
    (doc, sketch, square)
}

/// The square extruded, as the app writes it before a cut is chosen: the
/// scope a later cut would start from beside the operation.
fn definition(sketch: FeatureUid, region: &RegionKey, distance: f64, operation: &str) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
           "extent": {"type": "distance", "distance": distance},
           "operation": operation, "participants": [],
           "cut_scope": {"context": {"component": "C0", "occurrence": ""},
                         "targets": {"type": "automatic"},
                         "initialize_on_cut": true}})
}

fn preview(doc: &mut Document<MockKernel>, def: &Value) -> Value {
    let command = json!({"cmd": "add_feature", "def": def, "auto_operation": true});
    let report: Value = serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap();
    assert_eq!(report["status"], "ok", "{report}");
    report
}

/// How many tools `distance` long the kernel made since the last call.
fn made(doc: &Document<MockKernel>, distance: f64) -> usize {
    let side = format!(": distance {distance} taper 0");
    let specs = std::mem::take(&mut *doc.kernel().specs.borrow_mut());
    specs
        .iter()
        .filter(|spec| spec.starts_with("extrude ") && spec.contains(&side))
        .count()
}

#[test]
fn the_evaluations_of_a_preview_make_its_tool_once() {
    let (mut doc, sketch, square) = block_and_square();
    made(&doc, 5.0);
    // New Body, for which the tool suggests Join; then Join as suggested.
    let report = preview(&mut doc, &definition(sketch, &square, 5.0, "new_body"));
    assert_eq!(report["auto_operation"]["operation"], "join", "{report}");
    let joined = preview(&mut doc, &definition(sketch, &square, 5.0, "join"));
    assert_eq!(joined["auto_operation"]["operation"], "join", "{joined}");
    assert_eq!(made(&doc, 5.0), 1);

    // Another distance is another tool, made once too.
    preview(&mut doc, &definition(sketch, &square, 7.0, "join"));
    assert_eq!(made(&doc, 7.0), 1);

    // Closed, the command keeps no tool.
    doc.clear_preview();
    preview(&mut doc, &definition(sketch, &square, 3.0, "join"));
    assert_eq!(made(&doc, 3.0), 1);
}

#[test]
fn a_preview_ended_by_undo_keeps_no_tool() {
    let (mut doc, sketch, square) = block_and_square();
    doc.rename_feature(sketch, "Letters").unwrap();
    preview(&mut doc, &definition(sketch, &square, 5.0, "new_body"));
    assert_eq!(made(&doc, 5.0), 1);
    doc.undo().unwrap();
    preview(&mut doc, &definition(sketch, &square, 5.0, "join"));
    assert_eq!(made(&doc, 5.0), 1);
}

/// How many bodies the kernel's contact test was asked about by `work`.
fn contacts(doc: &mut Document<MockKernel>, work: impl FnOnce(&mut Document<MockKernel>)) -> usize {
    let before = doc.kernel().count("tool_contacts");
    work(doc);
    doc.kernel().count("tool_contacts") - before
}

#[test]
fn the_suggested_operation_is_not_looked_for_again_when_taken() {
    let (mut doc, sketch, square) = block_and_square();
    let suggests = |doc: &mut Document<MockKernel>, distance: f64, operation: &str| {
        let report = preview(doc, &definition(sketch, &square, distance, operation));
        report["auto_operation"].clone()
    };
    let mut first = Value::Null;
    assert_ne!(
        contacts(&mut doc, |doc| first = suggests(doc, 5.0, "new_body")),
        0
    );
    assert_eq!(first["operation"], "join", "{first}");
    // The same tool against the same body: the same answer, not asked again.
    let mut taken = Value::Null;
    assert_eq!(
        contacts(&mut doc, |doc| taken = suggests(doc, 5.0, "join")),
        0
    );
    assert_eq!(taken, first);

    // Another distance is another tool: into the body, a Cut.
    let mut into = Value::Null;
    assert_ne!(
        contacts(&mut doc, |doc| into = suggests(doc, -5.0, "join")),
        0
    );
    assert_eq!(into["operation"], "cut", "{into}");
}

#[test]
fn the_suggested_operation_follows_the_bodies() {
    let (mut doc, sketch, square) = block_and_square();
    let def = definition(sketch, &square, 5.0, "new_body");
    let first = preview(&mut doc, &def)["auto_operation"].clone();
    assert_eq!(first["operation"], "join", "{first}");
    let body: BodyUid = first["objects"][0].as_str().unwrap().parse().unwrap();

    // The same tool with its body hidden meets none, and shown again the body.
    doc.set_body_visible(body, false).unwrap();
    let hidden = preview(&mut doc, &def)["auto_operation"].clone();
    assert_eq!(hidden["operation"], "new_body", "{hidden}");
    doc.set_body_visible(body, true).unwrap();
    assert_eq!(preview(&mut doc, &def)["auto_operation"], first);

    // The same body made 30 deep is another shape, and is asked about.
    let base = doc.features().next().unwrap().uid;
    let region = doc.sketch_output(base).unwrap().regions[0].key.clone();
    let deeper = extrude(base, &[&region], -30.0, "new_body", &[]);
    doc.edit_feature(body.feature, &deeper).unwrap();
    let asked = contacts(&mut doc, |doc| {
        assert_eq!(preview(doc, &def)["auto_operation"], first);
    });
    assert_ne!(asked, 0);
}

#[test]
fn a_tool_is_not_taken_for_a_changed_profile() {
    let (mut doc, sketch, square) = block_and_square();
    preview(&mut doc, &definition(sketch, &square, 5.0, "join"));
    made(&doc, 5.0);
    // The same distance over another region of the same sketch.
    let other = doc
        .add_rectangle(sketch, [9.0, 0.0], &num(1.0), &num(1.0))
        .unwrap()
        .region;
    preview(&mut doc, &definition(sketch, &other, 5.0, "join"));
    assert_eq!(made(&doc, 5.0), 1);
}

#[test]
fn ok_after_a_preview_gives_what_it_gives_without_one() {
    let bodies = |previewed: bool| {
        let (mut doc, sketch, square) = block_and_square();
        let def = definition(sketch, &square, 5.0, "join");
        if previewed {
            preview(&mut doc, &definition(sketch, &square, 5.0, "new_body"));
            preview(&mut doc, &def);
        }
        let command = json!({"cmd": "add_feature", "def": def});
        doc.command(&command.to_string()).unwrap();
        let answer = doc.query(&json!({"query": "bodies"}).to_string()).unwrap();
        let mut bodies: Value = serde_json::from_str(&answer).unwrap();
        for body in bodies.as_array_mut().unwrap() {
            // Which evaluation made it.
            body.as_object_mut().unwrap().remove("version");
        }
        assert_eq!(bodies.as_array().unwrap().len(), 1, "{bodies}");
        bodies
    };
    assert_eq!(bodies(true), bodies(false));
}
