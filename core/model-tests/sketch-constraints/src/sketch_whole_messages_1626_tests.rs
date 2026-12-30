// SPDX-License-Identifier: MIT
//! Sketch refusals a person reads as whole messages (mitcad#1626): a
//! curve's kind, the axis of an equal spacing and how far apart two ends
//! are are written into the message itself, not put in as an English word
//! for a value, so that the application translates each message whole
//! (docs/translations.md "The model's messages").

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::notice::FeatureError;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn with_sketch() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    d
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn first(result: &Value, key: &str) -> String {
    result[key][0]
        .as_str()
        .unwrap_or_else(|| panic!("no {key} in {result}"))
        .to_owned()
}

#[test]
fn a_curve_that_is_no_line_is_named_by_its_kind_in_the_message() {
    let mut d = with_sketch();
    let circle = first(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 10}),
        ),
        "curves",
    );
    let command = json!({"cmd": "sketch.set_centerline", "sketch": "F1", "lines": [circle]});
    let error = d.command(&command.to_string()).unwrap_err().to_string();
    assert_eq!(
        FeatureError::from_text(&error).message,
        "the curve is a circle, not a line"
    );
    // The agents' detail names the curve and says what is wanted.
    assert!(
        error.contains(&format!("{circle} is not a line")),
        "{error}"
    );
}
