// SPDX-License-Identifier: MIT
//! A placement's rotation angle with its unit, and a placement's refusals
//! naming its field (mitcad#4403), with the mock kernel: the reported
//! `set_occurrence_transform` with `"angle": "90 deg"` in a command array
//! places the occurrence as `1.5707963267948966` does, so does
//! `copy_occurrence`; a wrong angle, axis, translation, rotation, rows form
//! or field is refused naming the field and the form it takes, after the
//! array's `commands[N]:`, never with serde's untagged-enum message; the
//! rows form and a number as radians are read as before.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(answer) => panic!("{command} ran: {answer}"),
        Err(e) => e.to_string(),
    }
}

/// A design with the component Bracket placed once, the root active: its
/// occurrence.
fn design() -> (Document<MockKernel>, String) {
    let mut doc = Document::new(MockKernel::default());
    let made = command(
        &mut doc,
        json!([
            {"cmd": "create_component", "name": "Bracket"},
            {"cmd": "activate_component", "component": "C0"}
        ]),
    );
    let occurrence = made[0]["occurrence"].as_str().unwrap().to_owned();
    (doc, occurrence)
}

/// The rows of the occurrence named `name` (`components` query, in its
/// parent).
fn rows_of(doc: &Document<MockKernel>, name: &str) -> Vec<Vec<f64>> {
    let components: Value = serde_json::from_str(
        &doc.query(&json!({"query": "components"}).to_string())
            .unwrap(),
    )
    .unwrap();
    let occurrence = components["occurrences"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["name"] == name)
        .unwrap_or_else(|| panic!("no {name}: {components}"));
    serde_json::from_value(occurrence["transform"].clone()).unwrap()
}

fn assert_rows_near(found: &[Vec<f64>], expected: &[Vec<f64>]) {
    let near = found.len() >= 3
        && found.iter().zip(expected).all(|(f, e)| {
            f.len() == e.len() && f.iter().zip(e).all(|(a, b)| (a - b).abs() < 1e-12)
        });
    assert!(near, "{found:?} is not {expected:?}");
}

/// The reported placement: a quarter turn about z, then 16, 0, 76.8.
fn quarter_turn() -> Vec<Vec<f64>> {
    vec![
        vec![0.0, -1.0, 0.0, 16.0],
        vec![1.0, 0.0, 0.0, 0.0],
        vec![0.0, 0.0, 1.0, 76.8],
    ]
}

fn reported(occurrence: &str, angle: Value) -> Value {
    json!({"cmd": "set_occurrence_transform", "occurrence": occurrence,
           "transform": {"translation": [16, 0, 76.8],
                         "rotation": {"axis": [0, 0, 1], "angle": angle}}})
}

#[test]
fn the_reported_angle_with_its_unit_places_as_the_radians_number() {
    let (mut by_text, occurrence) = design();
    // In a command array, as reported.
    command(
        &mut by_text,
        json!([{"cmd": "activate_component", "component": "C0"},
               reported(&occurrence, json!("90 deg"))]),
    );
    let (mut by_number, occurrence) = design();
    command(
        &mut by_number,
        json!([{"cmd": "activate_component", "component": "C0"},
               reported(&occurrence, json!(std::f64::consts::FRAC_PI_2))]),
    );
    let text_rows = rows_of(&by_text, "Bracket:1");
    assert_rows_near(&text_rows, &rows_of(&by_number, "Bracket:1"));
    assert_rows_near(&text_rows, &quarter_turn());
    // Radians written as radians, and an expression of angles.
    for angle in ["1.5707963267948966 rad", "45 deg * 2", " 90 deg "] {
        let (mut doc, occurrence) = design();
        command(&mut doc, reported(&occurrence, json!(angle)));
        assert_rows_near(&rows_of(&doc, "Bracket:1"), &quarter_turn());
    }
}

#[test]
fn copy_occurrence_takes_an_angle_with_its_unit() {
    let (mut doc, occurrence) = design();
    let copy = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": occurrence,
               "transform": {"translation": [16, 0, 76.8],
                             "rotation": {"axis": [0, 0, 1], "angle": "90 deg"}}}),
    );
    let name = copy["name"].as_str().unwrap().to_owned();
    assert_rows_near(&rows_of(&doc, &name), &quarter_turn());
}

#[test]
fn the_rows_form_and_radians_are_read_as_before() {
    let (mut doc, occurrence) = design();
    let rows = vec![
        vec![1.0, 0.0, 0.0, 1.0],
        vec![0.0, 1.0, 0.0, 2.0],
        vec![0.0, 0.0, 1.0, 3.0],
    ];
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": occurrence, "transform": rows}),
    );
    assert_rows_near(&rows_of(&doc, "Bracket:1"), &rows);
    // Four rows, integers.
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": occurrence,
               "transform": [[0, -1, 0, 16], [1, 0, 0, 0], [0, 0, 1, 76.8], [0, 0, 0, 1]]}),
    );
    assert_rows_near(&rows_of(&doc, "Bracket:1"), &quarter_turn());
    // A translation alone, and a rotation of null.
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": occurrence,
               "transform": {"translation": [5, 0, 0], "rotation": null}}),
    );
    assert_rows_near(
        &rows_of(&doc, "Bracket:1"),
        &[
            vec![1.0, 0.0, 0.0, 5.0],
            vec![0.0, 1.0, 0.0, 0.0],
            vec![0.0, 0.0, 1.0, 0.0],
        ],
    );
    // A rotation alone, a number in radians; an empty object is the
    // identity.
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": occurrence,
               "transform": {"rotation": {"axis": [0, 0, 2], "angle": std::f64::consts::FRAC_PI_2}}}),
    );
    assert_rows_near(
        &rows_of(&doc, "Bracket:1"),
        &[
            vec![0.0, -1.0, 0.0, 0.0],
            vec![1.0, 0.0, 0.0, 0.0],
            vec![0.0, 0.0, 1.0, 0.0],
        ],
    );
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": occurrence, "transform": {}}),
    );
    assert_rows_near(
        &rows_of(&doc, "Bracket:1"),
        &[
            vec![1.0, 0.0, 0.0, 0.0],
            vec![0.0, 1.0, 0.0, 0.0],
            vec![0.0, 0.0, 1.0, 0.0],
        ],
    );
    // What the rows make is still checked after they are read.
    let error = refusal(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": occurrence,
               "transform": [[2, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]]}),
    );
    assert!(error.contains("a rotation and a translation"), "{error}");
}

const ANGLE_FORM: &str = "a number in radians or an angle with its unit (\"90 deg\")";

#[test]
fn each_refusal_names_its_field_and_form() {
    let cases: Vec<(Value, String)> = vec![
        (
            json!({"rotation": {"axis": [0, 0, 1], "angle": "90"}}),
            format!("transform.rotation.angle: \u{201c}90\u{201d} has no angle unit; {ANGLE_FORM}"),
        ),
        (
            json!({"rotation": {"axis": [0, 0, 1], "angle": "90 mm"}}),
            format!("transform.rotation.angle: \u{201c}90 mm\u{201d} is not an angle; {ANGLE_FORM}"),
        ),
        // A name: the text is read once, with no parameters.
        (
            json!({"rotation": {"axis": [0, 0, 1], "angle": "quarter"}}),
            "transform.rotation.angle: \u{201c}quarter\u{201d} ".to_owned(),
        ),
        (
            json!({"rotation": {"axis": [0, 0, 1], "angle": "90 deg +"}}),
            "transform.rotation.angle: \u{201c}90 deg +\u{201d} ".to_owned(),
        ),
        (
            json!({"rotation": {"axis": [0, 0, 1], "angle": true}}),
            format!("transform.rotation.angle: {ANGLE_FORM}"),
        ),
        (
            json!({"rotation": {"axis": [0, 0, 1]}}),
            format!("transform.rotation.angle: {ANGLE_FORM}"),
        ),
        (
            json!({"rotation": {"axis": [0, 0, 0], "angle": 1}}),
            "transform.rotation.axis: 3 numbers, not all zero".to_owned(),
        ),
        (
            json!({"rotation": {"axis": [0, 1], "angle": 1}}),
            "transform.rotation.axis: 3 numbers, not all zero".to_owned(),
        ),
        (
            json!({"rotation": {"angle": 1}}),
            "transform.rotation.axis: 3 numbers, not all zero".to_owned(),
        ),
        (
            json!({"rotation": {"axis": [0, 0, 1], "angle": 1, "center": [0, 0, 0]}}),
            "transform.rotation: unknown field `center`; a rotation is an object with axis and angle"
                .to_owned(),
        ),
        (
            json!({"rotation": 90}),
            "transform.rotation: an object with axis and angle".to_owned(),
        ),
        (
            json!({"translation": [16, 0]}),
            "transform.translation: 3 numbers in millimetres".to_owned(),
        ),
        (
            json!({"translation": "16 mm"}),
            "transform.translation: 3 numbers in millimetres".to_owned(),
        ),
        (
            json!({"scale": 2}),
            "transform: unknown field `scale`; a placement is 3 or 4 rows of 4 numbers, or an object with translation and rotation"
                .to_owned(),
        ),
        (
            json!([[1, 0, 0, 0], [0, 1, 0, 0]]),
            "transform: 3 or 4 rows of 4 numbers".to_owned(),
        ),
        (
            json!([[1, 0, 0], [0, 1, 0], [0, 0, 1]]),
            "transform: 3 or 4 rows of 4 numbers".to_owned(),
        ),
        (
            json!([[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, "0"]]),
            "transform: 3 or 4 rows of 4 numbers".to_owned(),
        ),
        (
            json!("up"),
            "transform: 3 or 4 rows of 4 numbers, or an object with translation and rotation"
                .to_owned(),
        ),
    ];
    let (mut doc, occurrence) = design();
    for (transform, expected) in cases {
        // Alone and in a command array.
        let alone = json!({"cmd": "set_occurrence_transform", "occurrence": occurrence,
                           "transform": transform});
        let error = refusal(&mut doc, alone.clone());
        assert!(error.contains(&expected), "{transform}: {error}");
        assert!(!error.contains("untagged"), "{transform}: {error}");
        let error = refusal(
            &mut doc,
            json!([{"cmd": "activate_component", "component": "C0"}, alone]),
        );
        assert!(error.starts_with("commands[1]: "), "{transform}: {error}");
        assert!(error.contains(&expected), "{transform}: {error}");
        assert!(!error.contains("untagged"), "{transform}: {error}");
    }
    // Every command with a placement refuses it so.
    for wrong in [
        json!({"cmd": "create_component", "name": "Plate",
               "transform": {"rotation": {"axis": [0, 0, 1], "angle": "90"}}}),
        json!({"cmd": "copy_occurrence", "occurrence": occurrence,
               "transform": {"rotation": {"axis": [0, 0, 1], "angle": "90"}}}),
        json!({"cmd": "paste_new", "occurrence": occurrence,
               "transform": {"rotation": {"axis": [0, 0, 1], "angle": "90"}}}),
    ] {
        let error = refusal(&mut doc, wrong.clone());
        assert!(
            error.contains("transform.rotation.angle: \u{201c}90\u{201d} has no angle unit"),
            "{wrong}: {error}"
        );
    }
    // Assembly Pose's motion is named `by`.
    let error = refusal(
        &mut doc,
        json!({"cmd": "pose_occurrence", "occurrence": occurrence,
               "by": {"rotation": {"axis": [0, 0, 1], "angle": "90 mm"}}}),
    );
    assert!(
        error.contains(&format!(
            "by.rotation.angle: \u{201c}90 mm\u{201d} is not an angle; {ANGLE_FORM}"
        )),
        "{error}"
    );
    let error = refusal(
        &mut doc,
        json!({"cmd": "pose_occurrence", "occurrence": occurrence, "by": [[1, 0, 0, 0]]}),
    );
    assert!(error.contains("by: 3 or 4 rows of 4 numbers"), "{error}");
}
