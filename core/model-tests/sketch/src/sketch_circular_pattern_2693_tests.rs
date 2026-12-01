// SPDX-License-Identifier: MIT
//! The sketch Circular Pattern's direction and radial rows (mitcad#2693,
//! GitHub mitcad/Mitcad#766): a signed angle turns either way (Flip),
//! `symmetric` turns the copies to both sides of the originals, and radial
//! rows repeat every turned instance outward along the line from the
//! centre through the originals, keeping their size. The copies follow the
//! originals and the centre, the settings survive saving, and a pattern
//! without them reads and places as before.

use serde_json::{Value, json};

use mitcad_model::Document;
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

fn entity(s: &Value, id: &str) -> Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("{id} not in {}", s["entities"]))
        .clone()
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    let p = entity(s, id)["at"].clone();
    [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6
}

/// The point `radius` from `center` at `degrees` counter-clockwise from
/// the x axis.
fn polar(center: [f64; 2], radius: f64, degrees: f64) -> [f64; 2] {
    let (s, c) = degrees.to_radians().sin_cos();
    [center[0] + radius * c, center[1] + radius * s]
}

/// A design whose sketch F1 holds one circle, 4 mm across (`dia`), its
/// centre at (`sx`, `sy`) = (20, 0); the pattern centre will be at
/// (`cx`, 0) = (0, 0). The circle's id and its centre's.
fn circle() -> (Document<MockKernel>, String, String) {
    let mut d = Document::new(MockKernel::default());
    for (name, expression) in [
        ("sx", "20 mm"),
        ("sy", "0 mm"),
        ("cx", "0 mm"),
        ("dia", "4 mm"),
        ("turn", "90 deg"),
    ] {
        command(
            &mut d,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    command(&mut d, json!({"cmd": "sketch.create"}));
    // The centre held by dimensions from the origin (mitcad#1897), the
    // circle on it, and its diameter.
    let point = command(
        &mut d,
        json!({"cmd": "sketch.add_point", "sketch": "F1", "at": ["sx", "sy"]}),
    );
    let centre = point["inputs"]["at"]
        .as_str()
        .unwrap_or_else(|| panic!("no point in {point}"))
        .to_owned();
    command(
        &mut d,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": centre,
               "radius": 2.0}),
    );
    let s = sketch(&d);
    let circle = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "circle")
        .unwrap_or_else(|| panic!("no circle in {}", s["entities"]))
        .clone();
    let id = circle["id"].as_str().unwrap().to_owned();
    assert_eq!(circle["center"], centre.as_str(), "the circle on the point");
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "diameter", "curve": id}, "value": "dia"}),
    );
    let s = sketch(&d);
    assert!(near(at(&s, &centre), [20.0, 0.0]));
    assert_eq!(s["dof"], 0, "{s}");
    (d, id, centre)
}

/// Patterns the circle about (`cx`, 0) with `extra` keys; the pattern's id.
fn pattern(d: &mut Document<MockKernel>, circle: &str, extra: Value) -> String {
    let mut cmd = json!({"cmd": "sketch.circular_pattern", "sketch": "F1", "entities": [circle],
                         "center": ["cx", 0], "count": 3, "angle": "90 deg"});
    for (k, v) in extra.as_object().unwrap() {
        cmd[k] = v.clone();
    }
    let made = command(d, cmd);
    made["constraints"][0].as_str().unwrap().to_owned()
}

/// The solved radius of a circle: its `geometry` (the entity's own
/// `radius` is the stored one, which a parameter's change does not
/// rewrite; the points' `at` are the solved places).
fn solved_radius(s: &Value, id: &str) -> f64 {
    let e = entity(s, id);
    e["geometry"]["radius"]
        .as_f64()
        .unwrap_or_else(|| panic!("{id} has no solved radius: {e}"))
}

/// The copies' indices with where each puts the circle's centre, and
/// each copy circle's solved radius.
fn copies(s: &Value, centre: &str, circle: &str) -> Vec<([u32; 2], [f64; 2], f64)> {
    s["patterns"][0]["copies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let index = [
                c["index"][0].as_u64().unwrap() as u32,
                c["index"][1].as_u64().unwrap() as u32,
            ];
            let point = c["entities"][centre].as_str().unwrap();
            let curve = c["entities"][circle].as_str().unwrap();
            let radius = solved_radius(s, curve);
            (index, at(s, point), radius)
        })
        .collect()
}

/// Checks that the copies are exactly `want` (index, distance of the
/// circle's centre from the pattern centre, degrees), each copy circle of
/// `radius`.
fn assert_copies(
    s: &Value,
    centre: &str,
    circle: &str,
    pattern_centre: [f64; 2],
    want: &[([u32; 2], f64, f64)],
    radius: f64,
) {
    let got = copies(s, centre, circle);
    assert_eq!(got.len(), want.len(), "{got:?}");
    for (index, r, degrees) in want {
        let (_, place, size) = got
            .iter()
            .find(|(i, ..)| i == index)
            .unwrap_or_else(|| panic!("no copy {index:?} in {got:?}"));
        let expected = polar(pattern_centre, *r, *degrees);
        assert!(
            near(*place, expected),
            "{index:?}: {place:?}, expected {expected:?}"
        );
        // Solved radii hold to the solver's tolerance, as the places do.
        // A failure lists every copy and the original circle, so that it
        // shows whether only the radial rows kept their size.
        assert!(
            (size - radius).abs() < 1e-6,
            "{index:?}: radius {size}, expected {radius}; original {}; copies {got:?}",
            solved_radius(s, circle)
        );
    }
}

#[test]
fn quantity_three_over_ninety_degrees_turns_one_way_the_other_or_both() {
    // One direction: 0°, 45° and 90°.
    let (mut d, circle, centre) = circle();
    pattern(&mut d, &circle, json!({}));
    let s = sketch(&d);
    let want = [([1, 0], 20.0, 45.0), ([2, 0], 20.0, 90.0)];
    assert_copies(&s, &centre, &circle, [0.0, 0.0], &want, 2.0);
    let record = &s["patterns"][0];
    for key in ["symmetric", "radial_count", "radial_spacing"] {
        assert!(
            record.get(key).is_none(),
            "{key} left out at its default: {record}"
        );
    }
    // Flip (a negative angle): 0°, -45° and -90°.
    let (mut d, circle, centre) = self::circle();
    pattern(&mut d, &circle, json!({"angle": "-90 deg"}));
    let want = [([1, 0], 20.0, -45.0), ([2, 0], 20.0, -90.0)];
    assert_copies(&sketch(&d), &centre, &circle, [0.0, 0.0], &want, 2.0);
    // Symmetric: -45°, 0° (the original, the middle instance) and 45°.
    let (mut d, circle, centre) = self::circle();
    pattern(&mut d, &circle, json!({"symmetric": true}));
    let s = sketch(&d);
    assert_eq!(s["patterns"][0]["symmetric"], true);
    let want = [([0, 0], 20.0, -45.0), ([2, 0], 20.0, 45.0)];
    assert_copies(&s, &centre, &circle, [0.0, 0.0], &want, 2.0);
    assert_eq!(s["dof"], 0, "copies add no freedom");
    // A full turn: an even ring without a copy on the original, also
    // symmetric.
    let (mut d, circle, centre) = self::circle();
    pattern(&mut d, &circle, json!({"angle": "360 deg"}));
    let want = [([1, 0], 20.0, 120.0), ([2, 0], 20.0, 240.0)];
    assert_copies(&sketch(&d), &centre, &circle, [0.0, 0.0], &want, 2.0);
    let (mut d, circle, centre) = self::circle();
    pattern(
        &mut d,
        &circle,
        json!({"angle": "360 deg", "symmetric": true}),
    );
    let want = [([0, 0], 20.0, -120.0), ([2, 0], 20.0, 120.0)];
    assert_copies(&sketch(&d), &centre, &circle, [0.0, 0.0], &want, 2.0);
    // A symmetric pattern needs an odd quantity.
    let (mut d, circle, _) = self::circle();
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.circular_pattern", "sketch": "F1", "entities": [circle],
               "center": [0, 0], "count": 4, "angle": "90 deg", "symmetric": true}),
    );
    assert!(error.contains("odd"), "{error}");
}

/// Radial rows 5 mm apart of the three turns 45° apart: radii 20, 25, 30.
fn radial_rows(r0: f64, base: f64, rows: u32) -> Vec<([u32; 2], f64, f64)> {
    let mut want = Vec::new();
    for k in 0..3 {
        for j in 0..rows {
            if [k, j] != [0, 0] {
                want.push(([k, j], r0 + 5.0 * f64::from(j), base + 45.0 * f64::from(k)));
            }
        }
    }
    want
}

#[test]
fn radial_rows_repeat_every_turn_outward_and_keep_the_size() {
    let (mut d, circle, centre) = circle();
    let id = pattern(
        &mut d,
        &circle,
        json!({"radial_count": 3, "radial_spacing": "5 mm"}),
    );
    let s = sketch(&d);
    let record = &s["patterns"][0];
    assert_eq!(record["radial_count"], 3);
    assert!(record["radial_spacing"].is_string(), "{record}");
    // Nine instances with the original.
    assert_copies(
        &s,
        &centre,
        &circle,
        [0.0, 0.0],
        &radial_rows(20.0, 0.0, 3),
        2.0,
    );
    assert_eq!(s["dof"], 0, "copies add no freedom");
    assert_eq!(s["redundant"], json!([]));
    // The original's size: the copies follow.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "dia", "expression": "6 mm"}),
    );
    assert_copies(
        &sketch(&d),
        &centre,
        &circle,
        [0.0, 0.0],
        &radial_rows(20.0, 0.0, 3),
        3.0,
    );
    // The original turns about the centre: the rows stay on the line from
    // the centre through it.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "sy", "expression": "20 mm"}),
    );
    let r0 = 20.0 * 2f64.sqrt();
    assert_copies(
        &sketch(&d),
        &centre,
        &circle,
        [0.0, 0.0],
        &radial_rows(r0, 45.0, 3),
        3.0,
    );
    // The centre moves: the copies follow it.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "cx", "expression": "5 mm"}),
    );
    let base = 20f64.atan2(15.0).to_degrees();
    assert_copies(
        &sketch(&d),
        &centre,
        &circle,
        [5.0, 0.0],
        &radial_rows(25.0, base, 3),
        3.0,
    );
    // Saved and opened again: the settings and the places stay.
    let before = sketch(&d);
    let mut loaded = Document::from_json(&d.to_json(), MockKernel::default()).unwrap();
    loaded.recompute();
    let after = sketch(&loaded);
    assert_eq!(after["patterns"], before["patterns"]);
    assert_copies(
        &after,
        &centre,
        &circle,
        [5.0, 0.0],
        &radial_rows(25.0, base, 3),
        3.0,
    );
    // Edit Pattern: symmetric with two rows; then one row again, the
    // spacing kept for later.
    command(
        &mut loaded,
        json!({"cmd": "sketch.edit_pattern", "sketch": "F1", "pattern": id,
               "symmetric": true, "radial_count": 2}),
    );
    let mut want = Vec::new();
    for k in 0..3u32 {
        for j in 0..2u32 {
            if [k, j] != [1, 0] {
                want.push((
                    [k, j],
                    25.0 + 5.0 * f64::from(j),
                    base + 45.0 * (f64::from(k) - 1.0),
                ));
            }
        }
    }
    assert_copies(&sketch(&loaded), &centre, &circle, [5.0, 0.0], &want, 3.0);
    command(
        &mut loaded,
        json!({"cmd": "sketch.edit_pattern", "sketch": "F1", "pattern": id,
               "radial_count": 1, "symmetric": false}),
    );
    let s = sketch(&loaded);
    let want = [([1, 0], 25.0, base + 45.0), ([2, 0], 25.0, base + 90.0)];
    assert_copies(&s, &centre, &circle, [5.0, 0.0], &want, 3.0);
    let record = &s["patterns"][0];
    assert!(record.get("radial_count").is_none(), "{record}");
    assert!(record["radial_spacing"].is_string(), "{record}");
}

#[test]
fn radial_rows_need_a_spacing_and_objects_away_from_the_centre() {
    let (mut d, circle, _) = circle();
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.circular_pattern", "sketch": "F1", "entities": [circle],
               "center": [0, 0], "count": 3, "radial_count": 2}),
    );
    assert!(error.contains("radial spacing"), "{error}");
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.circular_pattern", "sketch": "F1", "entities": [circle],
               "center": [20, 0], "count": 3, "radial_count": 2, "radial_spacing": 5}),
    );
    assert!(error.contains("away from the center"), "{error}");
}

#[test]
fn an_angle_driven_by_an_expression_still_turns_the_copies() {
    let (mut d, circle, centre) = circle();
    pattern(&mut d, &circle, json!({"angle": "-turn"}));
    let want = [([1, 0], 20.0, -45.0), ([2, 0], 20.0, -90.0)];
    assert_copies(&sketch(&d), &centre, &circle, [0.0, 0.0], &want, 2.0);
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "turn", "expression": "60 deg"}),
    );
    let want = [([1, 0], 20.0, -30.0), ([2, 0], 20.0, -60.0)];
    assert_copies(&sketch(&d), &centre, &circle, [0.0, 0.0], &want, 2.0);
}
