// SPDX-License-Identifier: MIT
//! Sketch offsets that go farther inward than fits (mitcad#8031), with the
//! mock kernel. Where nothing is left of a closed chain at the distance the
//! offset is refused in words with the outline painted, for chains of lines
//! too: as it is made, as its distance is changed by an edit or a parameter,
//! as its source shrinks, and in a design saved with it. An outline that
//! only loses an arm gives what is left.

use std::f64::consts::PI;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::notice::{FeatureError, NoticePlace};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const NOTHING: &str = "nothing is left of the outline at this distance";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The failure of a command that must be refused.
fn refused(doc: &mut Document<MockKernel>, command: Value) -> FeatureError {
    match doc.command(&command.to_string()) {
        Ok(made) => panic!("{command} must fail, got {made}"),
        Err(error) => FeatureError::from_text(&error.0),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "sketch", "uid": "F1"}))
}

/// The areas of the sketch's profile regions, the smallest first.
fn areas(doc: &Document<MockKernel>) -> Vec<f64> {
    let s = sketch(doc);
    assert!(s["error"].is_null(), "{s}");
    let mut found: Vec<f64> = s["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["area"].as_f64().unwrap())
        .collect();
    found.sort_by(f64::total_cmp);
    found
}

/// A sketch on the XY plane with the polyline through `points`, closed or
/// open; its curves.
fn polyline(points: &[[f64; 2]], closed: bool) -> (Document<MockKernel>, Vec<String>) {
    let n = points.len();
    let mut entities: Vec<Value> = points
        .iter()
        .enumerate()
        .map(|(i, at)| json!({"id": format!("p{}", i + 1), "type": "point", "at": at}))
        .collect();
    let mut curves = Vec::new();
    for i in 0..if closed { n } else { n - 1 } {
        let id = format!("c{}", n + i + 1);
        entities.push(
            json!({"id": id, "type": "line", "start": format!("p{}", i + 1),
                             "end": format!("p{}", (i + 1) % n + 1)}),
        );
        curves.push(id);
    }
    (sketch_of(&entities), curves)
}

fn sketch_of(entities: &[Value]) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
               "entities": entities}}),
    );
    doc
}

/// The triangle of the report: its inscribed circle has a radius of 10.
fn triangle() -> (Document<MockKernel>, Vec<String>) {
    polyline(&[[0.0, 0.0], [40.0, 0.0], [0.0, 30.0]], true)
}

fn offset(curves: &[String], distance: f64) -> Value {
    json!({"cmd": "sketch.offset", "sketch": "F1", "curves": curves, "distance": distance})
}

/// The command with these fields too.
fn with(mut command: Value, fields: &Value) -> Value {
    for (key, value) in fields.as_object().unwrap() {
        command[key] = value.clone();
    }
    command
}

/// The failure says in plain words that nothing is left, and its places are
/// the triangle's three sides.
fn assert_triangle_painted(error: &FeatureError) {
    assert!(error.message.contains(NOTHING), "{error:?}");
    assert_eq!(error.places.len(), 3, "{error:?}");
    for (from, to) in [
        ([0.0, 0.0, 0.0], [40.0, 0.0, 0.0]),
        ([40.0, 0.0, 0.0], [0.0, 30.0, 0.0]),
        ([0.0, 30.0, 0.0], [0.0, 0.0, 0.0]),
    ] {
        let near = |a: &[f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
        assert!(
            error.places.iter().any(|p| matches!(p,
                NoticePlace::Segment { from: a, to: b }
                    if (near(a, from) && near(b, to)) || (near(a, to) && near(b, from)))),
            "{from:?} to {to:?}: {error:?}"
        );
    }
}

/// The failure of the sketch as a feature.
fn sketch_failure(doc: &Document<MockKernel>) -> FeatureError {
    let feature = query(doc, json!({"query": "feature", "uid": "F1"}));
    let notices = feature["notices"].as_array().cloned().unwrap_or_default();
    let error = notices
        .iter()
        .find(|n| n["level"] == "error")
        .unwrap_or_else(|| panic!("the sketch does not fail: {feature}"));
    FeatureError {
        message: error["message"].as_str().unwrap().to_owned(),
        places: serde_json::from_value(error["places"].clone()).unwrap(),
        detail: String::new(),
    }
}

/// 12 mm inward nothing is left of the triangle, with sharp and with round
/// corners, to one side and to both; nor at its inscribed circle's radius.
#[test]
fn a_triangle_offset_inward_past_its_inscribed_circle_is_refused() {
    for corners in ["sharp", "round"] {
        let (mut d, curves) = triangle();
        let before = sketch(&d);
        let fields = json!({"corners": corners});
        for distance in [-12.0, -10.0] {
            let error = refused(&mut d, with(offset(&curves, distance), &fields));
            assert_triangle_painted(&error);
        }
        let both = json!({"corners": corners, "direction": "symmetric"});
        let error = refused(&mut d, with(offset(&curves, 12.0), &both));
        assert_triangle_painted(&error);
        assert!(error.message.contains("the second side"), "{error:?}");
        let both = json!({"corners": corners, "direction": "two_sides", "distance2": 3});
        let error = refused(&mut d, with(offset(&curves, -12.0), &both));
        assert_triangle_painted(&error);
        assert!(error.message.contains("the first side"), "{error:?}");
        assert_eq!(sketch(&d), before, "nothing of a refused offset stays");

        // 9.9 mm: a hundredth of the triangle's size.
        command(&mut d, with(offset(&curves, -9.9), &fields));
        let areas = areas(&d);
        assert_eq!(areas.len(), 2, "{areas:?}");
        assert!((areas[0] - 0.06).abs() < 1e-6, "{areas:?}");
        assert!((areas[1] - 599.94).abs() < 1e-6, "{areas:?}");
    }
}

/// Closed chains whose sides pass each other without turning over: a
/// rectangle past half its width, and a half disc whose line and arc no
/// longer meet.
#[test]
fn outlines_whose_sides_pass_each_other_are_refused() {
    let (mut d, curves) = polyline(&[[0.0, 0.0], [10.0, 0.0], [10.0, 40.0], [0.0, 40.0]], true);
    for distance in [-5.0, -6.0, -30.0] {
        let error = refused(&mut d, offset(&curves, distance));
        assert!(error.message.contains(NOTHING), "{distance}: {error:?}");
        assert_eq!(error.places.len(), 4, "{distance}: {error:?}");
    }
    command(&mut d, offset(&curves, -4.0));
    assert!((areas(&d)[0] - 64.0).abs() < 1e-6);

    let mut d = sketch_of(&[
        json!({"id": "p1", "type": "point", "at": [0.0, 0.0]}),
        json!({"id": "p2", "type": "point", "at": [10.0, 0.0]}),
        json!({"id": "p3", "type": "point", "at": [-10.0, 0.0]}),
        json!({"id": "c4", "type": "arc", "center": "p1", "start": "p2", "end": "p3"}),
        json!({"id": "c5", "type": "line", "start": "p3", "end": "p2"}),
    ]);
    assert!((areas(&d)[0] - 50.0 * PI).abs() < 1e-6);
    let curves = ["c4".to_owned(), "c5".to_owned()];
    let error = refused(&mut d, offset(&curves, -6.0));
    assert!(error.message.contains(NOTHING), "{error:?}");
    command(&mut d, offset(&curves, -4.0));
}

/// An L whose arm is 10 mm wide, offset 6 mm inward: the arm goes and the
/// offset of the 30 mm wide leg stays, with round corners with at most the
/// rest of the round corner beside it.
#[test]
fn an_outline_offset_past_the_middle_of_one_arm_keeps_the_rest() {
    let outline = [
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 10.0],
        [30.0, 10.0],
        [30.0, 40.0],
        [0.0, 40.0],
    ];
    for (corners, most) in [("sharp", 504.0), ("round", 508.0)] {
        let (mut d, curves) = polyline(&outline, true);
        command(
            &mut d,
            with(offset(&curves, -6.0), &json!({"corners": corners})),
        );
        let areas = areas(&d);
        assert_eq!(areas.len(), 2, "{corners}: {areas:?}");
        assert!(
            areas[0] > 504.0 - 1e-6 && areas[0] < most + 1e-6,
            "{corners}: {areas:?}"
        );
    }
}

/// An open chain round a gap, offset into it past its half width: its middle
/// line would be turned over, so the offset is refused with the reason.
#[test]
fn an_open_chain_whose_offset_would_turn_a_line_over_is_refused() {
    let points = [[0.0, 20.0], [0.0, 0.0], [10.0, 0.0], [10.0, 20.0]];
    let (mut d, curves) = polyline(&points, false);
    let error = refused(&mut d, offset(&curves, -6.0));
    assert!(error.message.contains("do not meet"), "{error:?}");
    assert_eq!(error.places.len(), 3, "{error:?}");
    command(&mut d, offset(&curves, -4.0));
    command(&mut d, offset(&curves, 6.0));
}

/// The distance changed later: an edit is refused and leaves the offset, a
/// parameter set outside the sketch fails the sketch with the message and
/// its places, also in the design saved so and opened again; a distance that
/// fits brings the offset back.
#[test]
fn a_distance_changed_past_what_fits_is_an_error_and_goes_back() {
    let (mut d, curves) = triangle();
    let made = command(&mut d, offset(&curves, -5.0));
    let id = made["constraints"][0].as_str().unwrap().to_owned();
    let param = made["parameters"][0].as_str().unwrap().to_owned();
    let before = sketch(&d);
    let error = refused(
        &mut d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": id, "distance": 12}),
    );
    assert_triangle_painted(&error);
    assert_eq!(sketch(&d), before);

    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": param, "value": 12}),
    );
    assert_triangle_painted(&sketch_failure(&d));

    let mut opened = Document::from_json(&d.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_triangle_painted(&sketch_failure(&opened));

    // Half the triangle's size is left at 5 mm.
    for doc in [&mut d, &mut opened] {
        command(
            doc,
            json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": id, "distance": 5}),
        );
        assert!((areas(doc)[0] - 150.0).abs() < 1e-6);
    }
}

/// The source shrunk under its offset, by a dimension of one of its sides:
/// refused, and the sketch stays as it was.
#[test]
fn a_source_dimensioned_until_nothing_is_left_is_refused() {
    let (mut d, curves) = triangle();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "length", "line": curves[0]}, "value": 40}),
    );
    let dimension = made["dimensions"][0].clone();
    command(&mut d, offset(&curves, -5.0));
    let before = sketch(&d);
    // A side of 5 mm leaves no triangle with an inscribed circle over 2.5.
    let error = refused(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": dimension,
               "value": 5}),
    );
    assert!(error.message.contains(NOTHING), "{error:?}");
    assert_eq!(error.places.len(), 3, "{error:?}");
    assert_eq!(sketch(&d), before);
}
