// SPDX-License-Identifier: MIT
//! The sketch Rectangular Pattern's Distance Type (mitcad#3957, GitHub
//! mitcad/Mitcad#1360) through the api: Extent places the first and last
//! instance positions the extent apart, Fit to Extent fits as many
//! complete circles as the extent holds with a Minimum Gap; the quantity
//! follows parameters set outside the sketch (the extent, the circle's
//! diameter), undo and redo, saving and opening again, a deleted copy
//! stays left out, Edit Pattern switches the type, and a span too short
//! is refused with the reason.

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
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

fn at(s: &Value, id: &str) -> [f64; 2] {
    let e = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("{id} not in {}", s["entities"]));
    [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()]
}

fn status_ok(doc: &Document<MockKernel>) {
    match doc.status("F1".parse().unwrap()) {
        Some(FeatureStatus::Ok) => {}
        other => panic!("F1: {other:?}"),
    }
}

/// A sketch F1 with one circle `dia` across (12 mm) about the origin, its
/// centre held there by dimensions; the parameters `span` (40 mm) and
/// `gap` (2 mm). The circle's id and its centre's.
fn circle() -> (Document<MockKernel>, String, String) {
    let mut d = Document::new(MockKernel::default());
    for (name, expression) in [
        ("x0", "0 mm"),
        ("dia", "12 mm"),
        ("span", "40 mm"),
        ("gap", "2 mm"),
    ] {
        command(
            &mut d,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    command(&mut d, json!({"cmd": "sketch.create"}));
    let point = command(
        &mut d,
        json!({"cmd": "sketch.add_point", "sketch": "F1", "at": ["x0", "x0"]}),
    );
    let centre = point["inputs"]["at"]
        .as_str()
        .unwrap_or_else(|| panic!("no point in {point}"))
        .to_owned();
    command(
        &mut d,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": centre,
               "radius": 6.0}),
    );
    let s = sketch(&d);
    let id = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "circle")
        .unwrap_or_else(|| panic!("no circle in {}", s["entities"]))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "diameter", "curve": id}, "value": "dia"}),
    );
    (d, id, centre)
}

/// The pattern's counts.
fn count(s: &Value) -> Value {
    s["patterns"][0]["count"].clone()
}

/// Where the copies put the circle's centre, sorted by x then y.
fn copy_centres(s: &Value, centre: &str) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = s["patterns"][0]["copies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| at(s, c["entities"][centre].as_str().unwrap()))
        .collect();
    out.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    out
}

/// As many places as wanted, each within 1e-6 of its own.
fn assert_near(got: &[[f64; 2]], want: &[[f64; 2]]) {
    let near = |a: &[f64; 2], b: &[f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-6;
    assert!(
        got.len() == want.len() && got.iter().zip(want).all(|(a, b)| near(a, b)),
        "{got:?}, expected {want:?}"
    );
}

fn row(xs: &[f64]) -> Vec<[f64; 2]> {
    xs.iter().map(|x| [*x, 0.0]).collect()
}

/// The circle fitted along x: `span`, `gap`.
fn fitted() -> (Document<MockKernel>, String, String, String) {
    let (mut d, circle, centre) = circle();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F1", "entities": [circle],
               "count": [1, 1], "spacing": ["span", 10], "distance_type": ["fit", "spacing"],
               "gap": ["gap", 0]}),
    );
    let id = made["constraints"][0].as_str().unwrap().to_owned();
    (d, circle, centre, id)
}

#[test]
fn extent_places_the_first_and_last_positions_the_extent_apart() {
    let (mut d, circle, centre) = circle();
    command(
        &mut d,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F1", "entities": [circle],
               "count": [5, 1], "spacing": [100, 10], "distance_type": ["extent", "spacing"]}),
    );
    let s = sketch(&d);
    assert_near(&copy_centres(&s, &centre), &row(&[25.0, 50.0, 75.0, 100.0]));
    assert_eq!(
        s["patterns"][0]["distance_type"],
        json!(["extent", "spacing"])
    );

    // Symmetric: the outer positions 100 mm apart about the originals.
    let (mut d, circle, centre) = self::circle();
    command(
        &mut d,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F1", "entities": [circle],
               "count": [5, 1], "spacing": [100, 10], "symmetric": [true, false],
               "distance_type": ["extent", "spacing"]}),
    );
    assert_near(
        &copy_centres(&sketch(&d), &centre),
        &row(&[-50.0, -25.0, 25.0, 50.0]),
    );
}

#[test]
fn fit_to_extent_follows_the_parameters_undo_redo_and_saving() {
    let (mut d, _, centre, _) = fitted();
    // 12 mm circles, 2 mm apart, in 40 mm: 3 with the original.
    let s = sketch(&d);
    assert_eq!(count(&s), json!([3, 1]), "{s}");
    assert_near(&copy_centres(&s, &centre), &row(&[14.0, 28.0]));
    assert_eq!(s["patterns"][0]["distance_type"], json!(["fit", "spacing"]));
    status_ok(&d);

    // A longer extent crosses to 4.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "span", "expression": "54 mm"}),
    );
    let s = sketch(&d);
    assert_eq!(count(&s), json!([4, 1]), "{s}");
    assert_near(&copy_centres(&s, &centre), &row(&[14.0, 28.0, 42.0]));
    status_ok(&d);

    // A larger circle: 16 mm + 2 mm in 54 mm holds 3, 18 mm apart.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "dia", "expression": "16 mm"}),
    );
    let s = sketch(&d);
    assert_eq!(count(&s), json!([3, 1]), "{s}");
    assert_near(&copy_centres(&s, &centre), &row(&[18.0, 36.0]));
    status_ok(&d);

    // Undo and redo the diameter.
    command(&mut d, json!({"cmd": "undo"}));
    assert_near(
        &copy_centres(&sketch(&d), &centre),
        &row(&[14.0, 28.0, 42.0]),
    );
    command(&mut d, json!({"cmd": "redo"}));
    assert_near(&copy_centres(&sketch(&d), &centre), &row(&[18.0, 36.0]));

    // Saved and opened again: the mode, the expressions and the places.
    let before = sketch(&d);
    let mut loaded = Document::from_json(&d.to_json(), MockKernel::default()).unwrap();
    loaded.recompute();
    let after = sketch(&loaded);
    assert_eq!(after["patterns"], before["patterns"]);
    assert_near(&copy_centres(&after, &centre), &row(&[18.0, 36.0]));
    // The extent and the gap still the design's parameters.
    assert_eq!(after["patterns"][0]["spacing"][0], "span", "{after}");
    assert_eq!(after["patterns"][0]["gap"][0], "gap", "{after}");
    assert_eq!(after["patterns"][0]["values"][2]["parameter"], "gap");
}

#[test]
fn edit_pattern_switches_the_distance_type_and_refuses_a_short_span() {
    let (mut d, _, centre, id) = fitted();
    // Fit to Extent to Extent: 5 over 100 mm.
    command(
        &mut d,
        json!({"cmd": "sketch.edit_pattern", "sketch": "F1", "pattern": id,
               "distance_type": ["extent", "spacing"], "count": [5, 1],
               "spacing": [100, 10]}),
    );
    let s = sketch(&d);
    assert_near(&copy_centres(&s, &centre), &row(&[25.0, 50.0, 75.0, 100.0]));
    assert_eq!(
        s["patterns"][0]["distance_type"],
        json!(["extent", "spacing"])
    );
    // And back to Fit to Extent in 40 mm: the count is computed.
    command(
        &mut d,
        json!({"cmd": "sketch.edit_pattern", "sketch": "F1", "pattern": id,
               "distance_type": ["fit", "spacing"], "count": [5, 1],
               "spacing": [40, 10]}),
    );
    let s = sketch(&d);
    assert_eq!(count(&s), json!([3, 1]), "{s}");
    assert_near(&copy_centres(&s, &centre), &row(&[14.0, 28.0]));
    // A span shorter than the circle: refused with the reason, the
    // pattern as it was.
    let refused = rejected(
        &mut d,
        json!({"cmd": "sketch.edit_pattern", "sketch": "F1", "pattern": id,
               "spacing": [10, 10]}),
    );
    assert!(refused.contains("do not fit in the extent"), "{refused}");
    assert_eq!(count(&sketch(&d)), json!([3, 1]));
}

#[test]
fn a_deleted_copy_stays_left_out_when_the_count_grows() {
    let (mut d, circle, _, _) = fitted();
    let s = sketch(&d);
    // The copy at [1, 0]: its circle.
    let gone = s["patterns"][0]["copies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["index"] == json!([1, 0]))
        .unwrap()["entities"][circle.as_str()]
    .as_str()
    .unwrap()
    .to_owned();
    command(
        &mut d,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": [gone]}),
    );
    let s = sketch(&d);
    assert_eq!(s["patterns"][0]["skipped"], json!([[1, 0]]), "{s}");
    // A longer extent: 4 instances, the deleted one still left out.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "span", "expression": "54 mm"}),
    );
    let s = sketch(&d);
    assert_eq!(count(&s), json!([4, 1]), "{s}");
    assert_eq!(s["patterns"][0]["skipped"], json!([[1, 0]]), "{s}");
    assert_eq!(s["patterns"][0]["copies"].as_array().unwrap().len(), 2);
}
