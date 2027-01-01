// SPDX-License-Identifier: MIT
//! Project of a whole body (mitcad#8213) with the mock kernel, whose outline
//! of a body is that of its bounds: `sketch.project` with a `body` and no
//! `source` records the whole body once, one undo step; it follows the
//! body where an occurrence places it, the design file keeps it, and a copy
//! whose link is off takes it up again. Without a link nothing is recorded.
//! The curves themselves are tested with the real kernel (cli.project_body,
//! geometry.body_outline).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{allow_attachments, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>, uid: &Value) -> Value {
    let query = json!({"query": "sketch", "uid": uid});
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// The low and the high corner of the sketch's points, and how many curves
/// it has.
fn extent(s: &Value) -> ([f64; 2], [f64; 2], usize) {
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    let mut curves = 0;
    for e in s["entities"].as_array().unwrap() {
        if e["type"] != "point" {
            curves += 1;
            continue;
        }
        for i in 0..2 {
            let v = e["at"][i].as_f64().unwrap();
            low[i] = low[i].min(v);
            high[i] = high[i].max(v);
        }
    }
    (low, high, curves)
}

fn assert_box(s: &Value, low: [f64; 2], high: [f64; 2]) {
    let found = extent(s);
    let near = |a: [f64; 2], b: [f64; 2]| (0..2).all(|i| (a[i] - b[i]).abs() < 1e-6);
    assert!(
        found.2 == 4 && near(found.0, low) && near(found.1, high),
        "{found:?}, not {low:?} to {high:?}: {s}"
    );
}

#[test]
fn a_whole_body_is_one_projection_that_follows_it_where_it_is_placed() {
    // A:1 (O1) at (100, 50, 10) holds a block 10 x 10 x 5; the sketch is on
    // B:1's XY plane (O2, at the origin), below the block.
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("A"), Transform::translation([100.0, 50.0, 10.0]), true)
        .unwrap();
    let base = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(base, [-5.0, -5.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let block = doc
        .add_feature(&extrude(base, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let body = BodyUid::new(block, 0).to_string();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("B"), Transform::translation([0.0, 0.0, 0.0]), true)
        .unwrap();
    allow_attachments(&mut doc);

    let linked = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    let project = |sketch: &Value, linked: bool, keep: bool| {
        json!({"cmd": "sketch.project", "sketch": sketch, "body": body, "linked": linked,
               "keep_source": keep, "occurrence": "O1"})
    };
    command(&mut doc, project(&linked, true, false));
    let s = sketch(&doc, &linked);
    assert_box(&s, [95.0, 45.0], [105.0, 55.0]);
    let records = s["projections"].as_array().unwrap();
    assert_eq!(records.len(), 1, "{s}");
    assert_eq!(records[0]["source"], json!({"whole_body": true}));
    assert_eq!(records[0]["body"], json!(body));

    // One undo step.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(sketch(&doc, &linked)["entities"], json!([]));
    command(&mut doc, json!({"cmd": "redo"}));

    // Two fixed copies, one with its source remembered.
    let kept = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    command(&mut doc, project(&kept, false, true));
    let plain = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    command(&mut doc, project(&plain, false, false));
    let s = sketch(&doc, &plain);
    assert!(
        s["projections"].as_array().is_none_or(Vec::is_empty)
            && s["unlinked_projections"]
                .as_array()
                .is_none_or(Vec::is_empty),
        "{s}"
    );

    // A moves: the linked outline follows, the copies stay.
    doc.set_occurrence_transform(
        OccurrenceUid(1),
        Transform::translation([120.0, 50.0, 10.0]),
        false,
    )
    .unwrap();
    assert_box(&sketch(&doc, &linked), [115.0, 45.0], [125.0, 55.0]);
    assert_box(&sketch(&doc, &plain), [95.0, 45.0], [105.0, 55.0]);
    let s = sketch(&doc, &kept);
    assert_box(&s, [95.0, 45.0], [105.0, 55.0]);

    // The design file keeps both records.
    let saved = doc.to_json();
    let mut doc = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(doc.to_json(), saved);
    doc.recompute();
    assert_box(&sketch(&doc, &linked), [115.0, 45.0], [125.0, 55.0]);

    // Projection Link turned on: the copy goes to where the body is now.
    command(
        &mut doc,
        json!({"cmd": "sketch.set_projection_link", "sketch": kept,
               "entities": s["unlinked_projections"][0]["entities"], "linked": true}),
    );
    assert_box(&sketch(&doc, &kept), [115.0, 45.0], [125.0, 55.0]);
}
