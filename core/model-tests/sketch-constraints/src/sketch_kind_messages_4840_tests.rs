// SPDX-License-Identifier: MIT
//! The sketch commands refuse an entity or a dimension of the wrong kind
//! in whole messages (mitcad#4840, follow-up of mitcad#4798): the refusal
//! says what is wanted (`c4 is not a conic`) instead of putting the kind's
//! type name in as a value (`c4 is a line, not a conic`), so that every
//! catalogue translates it whole (docs/translations.md "The model's
//! messages").

use serde_json::{Value, json};

use mitcad_model::Document;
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

/// The whole text of the refusal of `command`, the agents' detail with it.
fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn first(result: &Value, key: &str) -> String {
    result[key][0]
        .as_str()
        .unwrap_or_else(|| panic!("no {key} in {result}"))
        .to_owned()
}

fn line(d: &mut Document<MockKernel>) -> String {
    first(
        &command(
            d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [20, 0]}),
        ),
        "made",
    )
}

fn length(d: &mut Document<MockKernel>, line: &str) -> String {
    first(
        &command(
            d,
            json!({"cmd": "sketch.add_dimension", "sketch": "F1",
                   "dimension": {"type": "length", "line": line}, "value": 20}),
        ),
        "dimensions",
    )
}

/// No type name of a sketch curve or a dimension put in as a value.
fn no_kind_value(error: &str) {
    for kind in [
        "is a line",
        "is a circle",
        "is a length",
        "is a fitted_spline",
        "is a spline",
    ] {
        assert!(!error.contains(kind), "{kind}: {error}");
    }
}

#[test]
fn a_length_is_no_signed_distance_and_no_radius() {
    let mut d = with_sketch();
    let c = line(&mut d);
    let k = length(&mut d, &c);
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.set_signed", "sketch": "F1", "dimension": k}),
    );
    assert!(
        error.contains(&format!(
            "dimension {k} is not a horizontal or vertical distance"
        )),
        "{error}"
    );
    no_kind_value(&error);
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.set_diameter", "sketch": "F1", "dimension": k}),
    );
    assert!(
        error.contains(&format!("dimension {k} is not a radius or a diameter")),
        "{error}"
    );
    no_kind_value(&error);
}

#[test]
fn a_point_id_naming_a_curve_says_so_in_a_whole_message() {
    let mut d = with_sketch();
    let c = line(&mut d);
    // Points and curves share one numbering: `p<n>` of the line's number.
    let p = format!("p{}", c.trim_start_matches('c'));
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.convert_projected", "sketch": "F1", "entities": [p]}),
    );
    assert!(
        error.contains(&format!("{p} is a curve where a point goes")),
        "{error}"
    );
    no_kind_value(&error);
}
