// SPDX-License-Identifier: MIT
//! Conflicting constraints told in the user's words (mitcad#1566): a
//! sketch edit refused for conflicting constraints says what cannot hold by
//! the constraints' types and the dimensions' values, never by ids, and
//! names the constraint that blocks the change, not the whole chain the
//! solver found; the ids stay on the refusal's last line, and in the
//! `sketch` query's `conflicts` of a sketch that does not solve. Those
//! words are the agents' detail; a person reads one whole message for the
//! change (mitcad#3159).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::notice::{FeatureError, user_text_leaks};
use mitcad_model::sketch::conflict;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn made(result: &Value) -> String {
    result["made"][0].as_str().unwrap().to_owned()
}

fn first(result: &Value, key: &str) -> String {
    result[key][0].as_str().unwrap().to_owned()
}

/// A field of an entity of the sketch (a line's `start`, an arc's `end`).
fn field(s: &Value, id: &str, key: &str) -> String {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))[key]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Whether a text names a sketch entity, constraint or dimension by its id
/// (`p15`, `c14`, `k5`).
fn names_an_id(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| {
            let mut chars = word.chars();
            matches!(chars.next(), Some('p' | 'c' | 'k' | 't'))
                && !word[1..].is_empty()
                && word[1..].chars().all(|c| c.is_ascii_digit())
        })
}

/// The case of the ticket: two lines between two arcs of radius 7.5 whose
/// centres are fixed 35.36 mm apart, both parallel to the construction
/// centre line through the centres, Equal, the upper one 2 mm from the
/// centre line; the arcs run round the outer sides from the upper line's
/// ends to the lower line's. Returns the document, the upper line, the left
/// arc and the Equal's id.
fn equal_lines_between_arcs() -> (Document<MockKernel>, String, String, String) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let gap = 35.36;
    let x = (7.5f64 * 7.5 - 4.0).sqrt();
    let left = first(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [0, 0], "fixed": true}),
        ),
        "entities",
    );
    let right = first(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [gap, 0], "fixed": true}),
        ),
        "entities",
    );
    let centre = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": left, "end": right,
               "construction": true}),
    ));
    let upper = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [x, 2], "end": [gap - x, 2]}),
    ));
    let s = sketch(&d);
    let (upper_start, upper_end) = (field(&s, &upper, "start"), field(&s, &upper, "end"));
    let left_arc = made(&command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "center", "center": left,
               "start": upper_start, "end": [x, -2]}),
    ));
    let lower_start = field(&sketch(&d), &left_arc, "end");
    let lower = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": lower_start,
               "end": [gap - x, -2]}),
    ));
    let lower_end = field(&sketch(&d), &lower, "end");
    let right_arc = made(&command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "center", "center": right,
               "start": lower_end, "end": [gap - x, 2]}),
    ));
    let right_end = field(&sketch(&d), &right_arc, "end");
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "coincident", "point": right_end, "entity": upper_end}}),
    );
    for arc in [&left_arc, &right_arc] {
        command(
            &mut d,
            json!({"cmd": "sketch.add_dimension", "sketch": "F1",
                   "dimension": {"type": "radius", "curve": arc}, "value": 7.5}),
        );
    }
    for line in [&upper, &lower] {
        command(
            &mut d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F1",
                   "constraint": {"type": "parallel", "a": line, "b": centre}}),
        );
    }
    let equal = first(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F1",
                   "constraint": {"type": "equal", "a": upper, "b": lower}}),
        ),
        "constraints",
    );
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "line_distance", "a": upper, "b": centre}, "value": 2}),
    );
    let s = sketch(&d);
    assert!(s["solved"].as_bool().unwrap(), "{s}");
    assert_eq!(s["conflicts"], json!([]), "{s}");
    (d, upper, left_arc, equal)
}

/// The ticket's first case: the fillet of R 2 trims the upper line to about
/// 19.5 mm, and the lower one, its ends on the arcs' circles, cannot be
/// shorter than 20.36 mm. Since mitcad#4086 the Equal keeps meaning the
/// upper line's whole side up to its sharp corner (a construction line
/// from its far end to the corner kept on it), so the fillet holds and
/// nothing moves.
#[test]
fn a_fillet_keeps_the_equal_on_the_line_s_whole_side() {
    let (mut d, upper, left_arc, equal) = equal_lines_between_arcs();
    let before = sketch(&d);
    let point = |s: &Value, id: &str| -> [f64; 2] {
        let at = &s["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == id)
            .unwrap_or_else(|| panic!("no {id} in {s}"))["at"];
        [at[0].as_f64().unwrap(), at[1].as_f64().unwrap()]
    };
    let (far, corner) = (
        field(&before, &upper, "end"),
        field(&before, &upper, "start"),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.fillet", "sketch": "F1", "a": upper, "b": left_arc, "radius": 2}),
    );
    let s = sketch(&d);
    assert!(s["solved"].as_bool().unwrap(), "{s}");
    for p in [&far, &corner] {
        let (was, now) = (point(&before, p.as_str()), point(&s, p.as_str()));
        assert!(
            (was[0] - now[0]).abs() <= 1e-6 && (was[1] - now[1]).abs() <= 1e-6,
            "{p} moved from {was:?} to {now:?}"
        );
    }
    let k = s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == equal.as_str())
        .unwrap_or_else(|| panic!("no {equal} in {s}"))
        .clone();
    let side = k["a"].as_str().unwrap().to_owned();
    assert_ne!(side, upper, "{k}");
    assert_eq!(field(&s, &side, "start"), corner, "{k}");
    assert_eq!(field(&s, &side, "end"), far, "{k}");
}

/// The upper line c6 from the fixed p4 (0, 10) to (15, 10) and the lower
/// line c9 from the fixed p7 (0, -10), 15 mm long (the parameter `lower`),
/// both parallel to the construction centre line c3 along y = 0 and Equal
/// (k14); the fixed line c10 at x = 25 from y -12 to 6, which the upper line
/// meets only where both are extended, at (25, 10). Two fixed points frame
/// the view as in the UI test (`tools/ui-scripts/sketch-conflict.json`, the
/// same sketch).
fn equal_line_short_of_a_fixed_line() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "lower", "value": 15}),
    );
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
            "entities": [
                {"id": "p1", "type": "point", "at": [0, 0], "fixed": true},
                {"id": "p2", "type": "point", "at": [35.36, 0], "fixed": true},
                {"id": "c3", "type": "line", "start": "p1", "end": "p2", "construction": true},
                {"id": "p4", "type": "point", "at": [0, 10], "fixed": true},
                {"id": "p5", "type": "point", "at": [15, 10]},
                {"id": "c6", "type": "line", "start": "p4", "end": "p5"},
                {"id": "p7", "type": "point", "at": [0, -10], "fixed": true},
                {"id": "p8", "type": "point", "at": [15, -10]},
                {"id": "c9", "type": "line", "start": "p7", "end": "p8"},
                {"id": "p20", "type": "point", "at": [25, -12]},
                {"id": "p21", "type": "point", "at": [25, 6]},
                {"id": "c10", "type": "line", "start": "p20", "end": "p21", "fixed": true},
                {"id": "p18", "type": "point", "at": [-25, -30], "fixed": true},
                {"id": "p19", "type": "point", "at": [70, 30], "fixed": true}],
            "constraints": [
                {"id": "k12", "type": "parallel", "a": "c6", "b": "c3"},
                {"id": "k13", "type": "parallel", "a": "c9", "b": "c3"},
                {"id": "k14", "type": "equal", "a": "c6", "b": "c9"}],
            "dimensions": [
                {"id": "k15", "type": "length", "line": "c9", "value": "lower"}]}}),
    );
    let s = sketch(&d);
    assert!(s["solved"].as_bool().unwrap(), "{s}");
    assert_eq!(s["conflicts"], json!([]), "{s}");
    d
}

/// The fillet of R 2 of the upper line and the fixed line keeps their
/// sharp corner at (25, 10), where they meet when extended: the upper line
/// is then 25 mm long up to it, and its Equal with the 15 mm lower line
/// (kept on the upper line's whole side, mitcad#4086) blocks it, not the
/// parallels, the lower line's length or the fillet's own tangents and
/// radius.
#[test]
fn a_fillet_the_equal_blocks_names_the_equal_without_ids() {
    let mut d = equal_line_short_of_a_fixed_line();
    let equal = "k14".to_owned();
    let before = sketch(&d);
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.fillet", "sketch": "F1", "a": "c6", "b": "c10", "radius": 2}),
    );
    let (message, ids) = conflict::split(&error);
    let said = FeatureError::from_text(message);
    assert!(!names_an_id(said.agent_text()), "{error}");
    assert!(
        said.agent_text()
            .starts_with("the Equal between two lines can't hold with the fillet"),
        "{error}"
    );
    // A person reads one whole message for the fillet, the Equal painted
    // (mitcad#3159).
    assert_eq!(
        said.message, "the fillet can't hold with other constraints of the sketch (in conflict: 1)",
        "{error}"
    );
    assert_eq!(user_text_leaks(&said.message), None, "{error}");
    assert_eq!(ids, Some(vec![equal]), "{error}");
    // Refused: the sketch is as it was.
    let after = sketch(&d);
    assert_eq!(after["constraints"], before["constraints"]);
    assert_eq!(after["dimensions"], before["dimensions"]);
    // The lower line 25 mm long: the fillet holds, the Equal on the upper
    // line's whole side from p4 to the corner.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "lower", "value": 25}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.fillet", "sketch": "F1", "a": "c6", "b": "c10", "radius": 2}),
    );
    let s = sketch(&d);
    assert!(s["solved"].as_bool().unwrap(), "{s}");
    let k = s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "k14")
        .unwrap_or_else(|| panic!("no k14 in {s}"))
        .clone();
    assert_eq!(k["b"], "c9", "{k}");
    let side = k["a"].as_str().unwrap().to_owned();
    assert_ne!(side, "c6", "{k}");
    assert_eq!(field(&s, &side, "start"), "p4", "{k}");
}

/// A constraint that contradicts the others is refused by what blocks it,
/// in words, with the blocking ones' ids on the last line.
#[test]
fn a_contradicting_constraint_names_what_blocks_it() {
    let (mut d, upper, _, _) = equal_lines_between_arcs();
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "vertical", "line": upper}}),
    );
    let (message, ids) = conflict::split(&error);
    let said = FeatureError::from_text(message);
    assert!(!names_an_id(said.agent_text()), "{error}");
    assert!(
        said.agent_text()
            .ends_with("can't hold with the new constraint"),
        "{error}"
    );
    let ids = ids.unwrap_or_else(|| panic!("{error}"));
    assert!(!ids.is_empty(), "{error}");
    // A person reads one whole message for the new constraint, those that
    // block it counted (mitcad#3159).
    assert_eq!(
        said.message,
        format!(
            "the new constraint can't hold with other constraints of the sketch (in conflict: {})",
            ids.len()
        ),
        "{error}"
    );
    let s = sketch(&d);
    let known: Vec<&Value> = s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .chain(s["dimensions"].as_array().unwrap())
        .map(|k| &k["id"])
        .collect();
    for id in &ids {
        assert!(known.iter().any(|k| *k == id), "{id} in {error}");
    }
}

/// A dimension that only fixed geometry contradicts says so without
/// naming anything else.
#[test]
fn a_dimension_against_fixed_geometry_names_the_fixed_geometry() {
    let (mut d, _, _, _) = equal_lines_between_arcs();
    let s = sketch(&d);
    let points: Vec<String> = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "point" && e["fixed"] == true)
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(points.len(), 2, "{s}");
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1", "value": 30,
               "dimension": {"type": "distance", "a": points[0], "b": points[1]}}),
    );
    let (message, ids) = conflict::split(&error);
    assert_eq!(
        message, "the new dimension can't hold with fixed geometry",
        "{error}"
    );
    assert_eq!(ids, Some(Vec::new()), "{error}");
}
