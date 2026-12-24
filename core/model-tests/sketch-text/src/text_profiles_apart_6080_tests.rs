// SPDX-License-Identifier: MIT
//! Two texts of one sketch, each raised by its own Extrude (mitcad#6080),
//! with the mock kernel: an extrusion reads the regions it takes of the
//! sketch and the sketch's frame, so a change of one text evaluates the
//! sketch and that text's extrusion again, and leaves the other text's
//! extrusion, and the feature that joins to it, with their results. A
//! linked projection of the sketch that is lost keeps its geometry, and
//! the sketch's extrusion is evaluated again all the same.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const SKETCH: FeatureUid = FeatureUid(1);
/// The first text's letters, a letter of it joined to its first body, and
/// the second text's letters.
const FIRST: FeatureUid = FeatureUid(2);
const JOINED: FeatureUid = FeatureUid(3);
const SECOND: FeatureUid = FeatureUid(4);

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The two texts' ids and the document.
fn two_texts() -> (Document<MockKernel>, [String; 2]) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let mut add = |text: &str, x: f64| {
        let made = command(
            &mut d,
            json!({"cmd": "sketch.add_text", "sketch": "F1", "text": text, "at": [x, 0],
                   "height": 10}),
        );
        made["texts"][0].as_str().unwrap().to_owned()
    };
    let texts = [add("IO", 0.0), add("B", 200.0)];
    for def in [
        json!({"type": "extrude",
               "profiles": [{"sketch": "F1", "region": format!("r{{{}}}", texts[0])}],
               "extent": {"type": "distance", "distance": 2}, "operation": "new_body"}),
        json!({"type": "extrude",
               "profiles": [{"sketch": "F1", "region": format!("r{{{}.g0.c0}}", texts[0])}],
               "extent": {"type": "distance", "distance": 3}, "operation": "join",
               "participants": ["F2.b0"]}),
        json!({"type": "extrude",
               "profiles": [{"sketch": "F1", "region": format!("r{{{}.g0.c0}}", texts[1])}],
               "extent": {"type": "distance", "distance": 2}, "operation": "new_body"}),
    ] {
        command(&mut d, json!({"cmd": "add_feature", "def": def}));
    }
    all_ok(&d);
    (d, texts)
}

fn all_ok(d: &Document<MockKernel>) {
    for uid in [SKETCH, FIRST, JOINED, SECOND] {
        assert_eq!(d.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    }
}

/// The features the last command evaluated, in the timeline's order.
fn evaluated(d: &Document<MockKernel>) -> Vec<FeatureUid> {
    let mut evaluated = d.stats().evaluated;
    evaluated.sort_unstable();
    evaluated
}

#[test]
fn a_changed_text_leaves_the_other_texts_extrusions() {
    let (mut d, [first, second]) = two_texts();
    command(
        &mut d,
        json!({"cmd": "sketch.edit_text", "sketch": "F1", "id": second, "height": 12}),
    );
    all_ok(&d);
    assert_eq!(evaluated(&d), [SKETCH, SECOND]);
    // The first text: its own extrusion and the one joined to its body.
    command(
        &mut d,
        json!({"cmd": "sketch.edit_text", "sketch": "F1", "id": first, "height": 8}),
    );
    all_ok(&d);
    assert_eq!(evaluated(&d), [SKETCH, FIRST, JOINED]);
    // A curve apart from both texts.
    command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [500, 500],
               "width": 5, "height": 5}),
    );
    all_ok(&d);
    assert_eq!(evaluated(&d), [SKETCH]);
}

#[test]
fn a_lost_projection_evaluates_the_extrusion_of_its_kept_geometry() {
    let mut d = Document::new(MockKernel::default());
    // A block as wide as a parameter says (F1, F2), and a sketch that
    // projects its top face (F3).
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "width", "expression": "10 mm"}),
    );
    command(&mut d, json!({"cmd": "sketch.create"}));
    let block = command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": "width", "height": 10}),
    );
    let block = block["region"].as_str().unwrap().to_owned();
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": block}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
    );
    command(&mut d, json!({"cmd": "sketch.create"}));
    let corners = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    *d.kernel().curves.borrow_mut() = (0..4)
        .map(|i| {
            let ([ax, ay], [bx, by]) = (corners[i], corners[(i + 1) % 4]);
            Curve3::Line {
                start: [ax, ay, 5.0],
                end: [bx, by, 5.0],
            }
        })
        .collect();
    command(
        &mut d,
        json!({"cmd": "sketch.project", "sketch": "F3", "source": format!("F2:end({block})"),
               "body": "F2.b0", "linked": true}),
    );
    let sketch = d.query(r#"{"query": "sketch", "uid": "F3"}"#).unwrap();
    let sketch: Value = serde_json::from_str(&sketch).unwrap();
    // The projected square extruded (F4).
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F3", "region": sketch["regions"][0]["key"]}],
               "extent": {"type": "distance", "distance": 3}, "operation": "new_body"}}),
    );
    let [block_sketch, block, projecting, extrusion] = [1, 2, 3, 4].map(FeatureUid);
    assert_eq!(d.status(extrusion), Some(&FeatureStatus::Ok));
    let apart = |d: &mut Document<MockKernel>, x: f64| {
        command(
            d,
            json!({"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [x, 500],
                   "width": 5, "height": 5}),
        );
    };
    apart(&mut d, 500.0);
    assert_eq!(evaluated(&d), [projecting]);
    // The face is gone: the square stays where it was, and is lost.
    d.kernel().curves.borrow_mut().clear();
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "width", "value": 12}),
    );
    assert_eq!(evaluated(&d), [block_sketch, block, projecting, extrusion]);
    assert_eq!(d.status(extrusion), Some(&FeatureStatus::Ok));
    // As lost as before: a curve apart from it changes nothing for it.
    apart(&mut d, 600.0);
    assert_eq!(evaluated(&d), [projecting]);
}
