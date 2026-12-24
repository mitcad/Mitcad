// SPDX-License-Identifier: MIT
//! A print strength study of several bodies: they are analysed with one set
//! of print values and one build direction, the first body's or the study's
//! own, so bodies printed otherwise are named by the check and not solved.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) {
    doc.command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
}

/// The problems of the study's check that say its bodies are printed
/// otherwise.
fn different(doc: &Document<MockKernel>) -> Vec<String> {
    let answer = doc
        .query(&json!({"query": "simulation_check", "study": "Print"}).to_string())
        .expect("a check");
    let answer: Value = serde_json::from_str(&answer).expect("JSON");
    answer["problems"]
        .as_array()
        .expect("problems")
        .iter()
        .filter_map(Value::as_str)
        .filter(|problem| problem.contains("printed differently"))
        .map(str::to_owned)
        .collect()
}

fn setting(body: &str, key: &str, value: Value) -> Value {
    json!({"cmd": "set_property", "owner": body, "set": "Print Process", "key": key, "value": value})
}

/// Two bars with the same print settings, in one study.
fn bars() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (sketch, body, x) in [("F1", "F2.b0", 0), ("F3", "F4.b0", 40)] {
        command(
            &mut doc,
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, 0], "width": 20, "height": 20},
                {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
                  "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
                setting(body, "layer_height", json!(0.2)),
                setting(body, "extrusion_width", json!(0.45)),
                setting(body, "perimeters", json!(2)),
                setting(body, "top_solid_layers", json!(4)),
                setting(body, "bottom_solid_layers", json!(3)),
                setting(body, "fill_density", json!(20)),
                setting(body, "fill_pattern", json!("gyroid")),
            ]),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "add_simulation_study", "name": "Print", "kind": "print_strength",
               "bodies": ["F2.b0", "F4.b0"]}),
    );
    doc
}

/// Lying and standing: pulled with 20 MPa along the second one's layers'
/// stack, PETG's layers hold 29.4 / 20 = 1.47 times, but by the first
/// body's direction the study showed its cap, 10.
#[test]
fn a_body_built_in_another_direction_is_named() {
    let mut doc = bars();
    assert_eq!(different(&doc), Vec::<String>::new());
    command(
        &mut doc,
        json!({"cmd": "set_print_orientation", "uid": "F4.b0", "down": [-1, 0, 0]}),
    );
    let found = different(&doc);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("Body2") && found[0].contains("Body1"),
        "{found:?}"
    );
    // The study's own direction counts for both.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Print", "print": {"build_direction": [1, 0, 0]}}),
    );
    assert_eq!(different(&doc), Vec::<String>::new());
}

#[test]
fn a_body_of_other_print_settings_is_named() {
    let mut doc = bars();
    command(&mut doc, setting("F4.b0", "fill_density", json!(100)));
    assert_eq!(different(&doc).len(), 1);
    // The study's own density counts for both.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Print", "print": {"infill_density": 100}}),
    );
    assert_eq!(different(&doc), Vec::<String>::new());
    // Walls are not the infill's.
    command(&mut doc, setting("F4.b0", "perimeters", json!(5)));
    assert_eq!(different(&doc).len(), 1);
}
