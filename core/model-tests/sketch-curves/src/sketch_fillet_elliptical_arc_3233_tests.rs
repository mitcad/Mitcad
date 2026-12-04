// SPDX-License-Identifier: MIT
//! Sketch Fillet at the corners of a line and an elliptical arc
//! (mitcad#3233): an ellipse trimmed by a chord to a closed profile, either
//! corner rounded on its own or both at once, the ellipse kept, the joins
//! tangent after dimension edits, a radius that does not fit refused
//! without a change, and the same profile of a circle still rounded.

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

fn made(result: &Value) -> Vec<String> {
    result["made"]
        .as_array()
        .map(|a| a.iter().map(|v| v.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

fn parameter(result: &Value) -> String {
    let parameters = result["parameters"].as_array().unwrap();
    assert_eq!(parameters.len(), 1, "{result}");
    parameters[0].as_str().unwrap().to_owned()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    close(a[0], b[0]) && close(a[1], b[1])
}

fn entities(s: &Value) -> &Vec<Value> {
    s["entities"].as_array().unwrap()
}

/// The id of the point at a position.
fn point_id(s: &Value, at: [f64; 2]) -> String {
    entities(s)
        .iter()
        .find(|e| e["type"] == "point" && near(xy(&e["at"]), at))
        .unwrap_or_else(|| panic!("no point at {at:?} in {s}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The id of the one curve of a type.
fn curve_of_type(s: &Value, kind: &str) -> String {
    let found: Vec<&Value> = entities(s).iter().filter(|e| e["type"] == kind).collect();
    assert_eq!(found.len(), 1, "one {kind} in {s}");
    found[0]["id"].as_str().unwrap().to_owned()
}

/// How many constraints of a type the sketch has.
fn count(s: &Value, kind: &str) -> usize {
    s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["type"] == kind)
        .count()
}

/// The arcs of radius `r`.
fn arcs(s: &Value, r: f64) -> Vec<&Value> {
    entities(s)
        .iter()
        .filter(|e| e["type"] == "arc" && close(e["geometry"]["radius"].as_f64().unwrap(), r))
        .collect()
}

/// The ellipse about the origin with the semi-axes 20 along x and 10.
const A: f64 = 20.0;
const B: f64 = 10.0;

/// The profile of the report: the ellipse about the fixed origin with the
/// semi-axes 20 and 10 and a line across it at y = 5, the lower piece of
/// the ellipse and the line's overhangs trimmed off, left as the chord
/// and the elliptical arc over it that end together at both corners
/// (-sqrt(300), 5) and (sqrt(300), 5). Fully constrained: the major point
/// fixed, the minor radius dimensioned, the chord horizontal and its
/// right end 5 above the origin (the returned parameter).
struct Cap {
    ellipse: String,
    chord: String,
    left: String,
    right: String,
    height: String,
}

fn cap(d: &mut Document<MockKernel>) -> Cap {
    command(
        d,
        json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [0, 0], "fixed": true}),
    );
    let origin = point_id(&sketch(d), [0.0, 0.0]);
    command(
        d,
        json!({"cmd": "sketch.ellipse", "sketch": "F1", "center": origin, "major": [A, 0],
               "minor_radius": B}),
    );
    let ellipse = curve_of_type(&sketch(d), "ellipse");
    let chord = made(&command(
        d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [-30, 5], "end": [30, 5]}),
    ))[0]
        .clone();
    for (curve, at) in [
        (&ellipse, [0.0, -B]),
        (&chord, [-25.0, 5.0]),
        (&chord, [25.0, 5.0]),
    ] {
        command(
            d,
            json!({"cmd": "sketch.trim", "sketch": "F1", "curve": curve, "at": at}),
        );
    }
    let s = sketch(d);
    assert_eq!(curve_of_type(&s, "elliptical_arc"), ellipse);
    let x = 300f64.sqrt();
    let [left, right, major] = [[-x, 5.0], [x, 5.0], [A, 0.0]].map(|at| point_id(&s, at));
    command(
        d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [major]}),
    );
    command(
        d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "minor_radius", "ellipse": ellipse}, "value": B}),
    );
    command(
        d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "horizontal", "line": chord}}),
    );
    let height = parameter(&command(
        d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "vertical_distance", "a": origin, "b": right},
               "value": 5}),
    ));
    let s = sketch(d);
    assert_eq!(s["dof"], 0, "{}", s["fully_constrained"]);
    assert_eq!(
        s["regions"].as_array().unwrap().len(),
        1,
        "{}",
        s["regions"]
    );
    Cap {
        ellipse,
        chord,
        left,
        right,
        height,
    }
}

/// Checks the fillets of radius `r` of the cap whose chord lies at
/// y = `h`: `count` of them, each touching the chord from above (its
/// centre `r` above it) and the ellipse from inside, its radius along the
/// ellipse's normal there (tangent). Returns their centres and where they
/// touch the ellipse.
fn cap_fillets(s: &Value, r: f64, h: f64, count: usize) -> Vec<([f64; 2], [f64; 2])> {
    let found = arcs(s, r);
    assert_eq!(found.len(), count, "{}", s["entities"]);
    found
        .iter()
        .map(|arc| {
            let g = &arc["geometry"];
            let c = xy(&g["center"]);
            assert!(close(c[1], h + r), "{g}");
            let ends = [xy(&g["start"]), xy(&g["end"])];
            assert_eq!(
                ends.iter().filter(|p| close(p[1], h)).count(),
                1,
                "one end on the chord: {g}"
            );
            let touch = ends.into_iter().find(|p| !close(p[1], h)).unwrap();
            let [x, y] = touch;
            assert!(
                (x * x / (A * A) + y * y / (B * B) - 1.0).abs() < 1e-6,
                "on the ellipse: {g}"
            );
            let normal = [x / (A * A), y / (B * B)];
            let n = normal[0].hypot(normal[1]);
            let radial = [x - c[0], y - c[1]];
            let len = radial[0].hypot(radial[1]);
            let cross = (normal[0] * radial[1] - normal[1] * radial[0]) / (n * len);
            let dot = (normal[0] * radial[0] + normal[1] * radial[1]) / (n * len);
            assert!(cross.abs() < 1e-6, "tangent to the ellipse: {g}");
            assert!(dot > 0.0, "inside the ellipse: {g}");
            (c, touch)
        })
        .collect()
}

/// The elliptical arc keeps its ellipse: centre, semi-axes and direction.
fn ellipse_kept(s: &Value) -> ([f64; 2], [f64; 2]) {
    let id = curve_of_type(s, "elliptical_arc");
    let e = entities(s).iter().find(|e| e["id"] == id.as_str()).unwrap();
    let g = &e["geometry"];
    assert!(near(xy(&g["center"]), [0.0, 0.0]), "{g}");
    assert!(close(g["major_radius"].as_f64().unwrap(), A), "{g}");
    assert!(close(g["minor_radius"].as_f64().unwrap(), B), "{g}");
    assert!(g["rotation"].as_f64().unwrap().abs() < 1e-9, "{g}");
    (xy(&g["start"]), xy(&g["end"]))
}

#[test]
fn both_corners_of_a_trimmed_ellipse_round_tangent_and_stay_so() {
    let mut d = with_sketch();
    let cap = cap(&mut d);
    let fillet = command(
        &mut d,
        json!({"cmd": "sketch.fillet", "sketch": "F1", "points": [cap.left, cap.right],
               "radius": 2}),
    );
    assert_eq!(made(&fillet).len(), 2, "{fillet}");
    let radius = parameter(&fillet);
    let s = sketch(&d);
    let fillets = cap_fillets(&s, 2.0, 5.0, 2);
    let x = 300f64.sqrt();
    let mut sides: Vec<f64> = fillets.iter().map(|(c, _)| c[0]).collect();
    sides.sort_by(f64::total_cmp);
    assert!(
        sides[0] < 0.0 && sides[0] > -x && close(sides[0], -sides[1]),
        "one at each corner, mirrored: {sides:?}"
    );
    // The elliptical arc keeps its ellipse and now ends where the fillets
    // touch it: the profile stays closed.
    let (start, end) = ellipse_kept(&s);
    for at in [start, end] {
        assert!(
            fillets.iter().any(|(_, touch)| near(*touch, at)),
            "{at:?} {fillets:?}"
        );
    }
    // The corners stay, on the chord and on the ellipse.
    assert_eq!(point_id(&s, [x, 5.0]), cap.right);
    assert_eq!(point_id(&s, [-x, 5.0]), cap.left);
    assert_eq!(count(&s, "tangent"), 4, "{}", s["constraints"]);
    assert_eq!(count(&s, "equal"), 1, "{}", s["constraints"]);
    assert_eq!(s["dof"], 0, "{}", s["fully_constrained"]);
    assert_eq!(
        s["regions"].as_array().unwrap().len(),
        1,
        "{}",
        s["regions"]
    );
    // The radius dimension drives both fillets; they stay tangent. A
    // compatible value: a circle on the chord at y = h reaches the
    // ellipse's inward offset only while h + r < 10 - r, so below 2.5 here.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": radius, "value": 1.5}),
    );
    let s = sketch(&d);
    cap_fillets(&s, 1.5, 5.0, 2);
    ellipse_kept(&s);
    assert_eq!(s["dof"], 0, "{}", s["fully_constrained"]);
    // The chord lower: the cap and its fillets follow.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": cap.height, "value": 4}),
    );
    let s = sketch(&d);
    cap_fillets(&s, 1.5, 4.0, 2);
    ellipse_kept(&s);
    assert_eq!(s["dof"], 0, "{}", s["fully_constrained"]);
    assert_eq!(
        s["regions"].as_array().unwrap().len(),
        1,
        "{}",
        s["regions"]
    );
}

#[test]
fn either_corner_of_a_trimmed_ellipse_rounds_on_its_own() {
    let x = 300f64.sqrt();
    for (pick, side) in [(0, 1.0), (1, -1.0)] {
        let mut d = with_sketch();
        let cap = cap(&mut d);
        let corner = if pick == 0 {
            cap.right.clone()
        } else {
            cap.left.clone()
        };
        let fillet = command(
            &mut d,
            json!({"cmd": "sketch.fillet", "sketch": "F1", "points": [corner], "radius": 2}),
        );
        assert_eq!(made(&fillet).len(), 1, "{pick}: {fillet}");
        let s = sketch(&d);
        let fillets = cap_fillets(&s, 2.0, 5.0, 1);
        let (center, touch) = fillets[0];
        assert!(center[0] * side > 0.0, "{pick}: {center:?}");
        // The other corner stays sharp: the elliptical arc still ends
        // there, and at the fillet on this side.
        let (start, end) = ellipse_kept(&s);
        let sharp = [-side * x, 5.0];
        assert!(
            (near(start, touch) && near(end, sharp)) || (near(end, touch) && near(start, sharp)),
            "{pick}: {start:?} {end:?}"
        );
        assert_eq!(count(&s, "tangent"), 2, "{pick}: {}", s["constraints"]);
        assert_eq!(s["dof"], 0, "{pick}: {}", s["fully_constrained"]);
        assert_eq!(s["regions"].as_array().unwrap().len(), 1, "{pick}");
    }
    // The two curves alone name both corners: the corner point decides.
    let mut d = with_sketch();
    let cap = cap(&mut d);
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.fillet", "sketch": "F1", "a": cap.ellipse, "b": cap.chord,
               "radius": 2}),
    );
    assert!(error.contains("pick the corner point"), "{error}");
    // Picked among the curves, both corners round.
    let fillet = command(
        &mut d,
        json!({"cmd": "sketch.fillet", "sketch": "F1", "curves": [cap.chord, cap.ellipse],
               "radius": 2}),
    );
    assert_eq!(made(&fillet).len(), 2, "{fillet}");
    cap_fillets(&sketch(&d), 2.0, 5.0, 2);
}

#[test]
fn a_fillet_that_does_not_fit_the_elliptical_arc_changes_nothing() {
    let mut d = with_sketch();
    let cap = cap(&mut d);
    let before = sketch(&d);
    // The cap is 5 high: a circle of 6 on the chord reaches past the
    // ellipse.
    for pick in [
        json!({"cmd": "sketch.fillet", "sketch": "F1", "points": [cap.left, cap.right],
               "radius": 6}),
        json!({"cmd": "sketch.fillet", "sketch": "F1", "points": [cap.right], "radius": 6}),
        json!({"cmd": "sketch.fillet", "sketch": "F1", "curves": [cap.ellipse, cap.chord],
               "radius": 6}),
    ] {
        let error = rejected(&mut d, pick);
        assert!(error.contains("does not fit"), "{error}");
        assert!(error.contains("must be less than"), "{error}");
        let after = sketch(&d);
        assert_eq!(after["entities"], before["entities"]);
        assert_eq!(after["constraints"], before["constraints"]);
        assert_eq!(after["dimensions"], before["dimensions"]);
    }
}

#[test]
fn a_trimmed_circle_and_its_chord_still_round() {
    // The same profile of the circle of r 10 about the fixed origin and the
    // chord at y = 5: the fillets of 2 lie 8 from the origin, 7 high.
    let mut d = with_sketch();
    command(
        &mut d,
        json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [0, 0], "fixed": true}),
    );
    let origin = point_id(&sketch(&d), [0.0, 0.0]);
    let circle = made(&command(
        &mut d,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": origin,
               "radius": 10}),
    ))[0]
        .clone();
    let chord = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [-30, 5], "end": [30, 5]}),
    ))[0]
        .clone();
    for (curve, at) in [
        (&circle, [0.0, -10.0]),
        (&chord, [-25.0, 5.0]),
        (&chord, [25.0, 5.0]),
    ] {
        command(
            &mut d,
            json!({"cmd": "sketch.trim", "sketch": "F1", "curve": curve, "at": at}),
        );
    }
    let x = 75f64.sqrt();
    let s = sketch(&d);
    let corners = [[-x, 5.0], [x, 5.0]].map(|at| point_id(&s, at));
    let fillet = command(
        &mut d,
        json!({"cmd": "sketch.fillet", "sketch": "F1", "points": corners, "radius": 2}),
    );
    assert_eq!(made(&fillet).len(), 2, "{fillet}");
    let s = sketch(&d);
    let mut centers: Vec<[f64; 2]> = arcs(&s, 2.0)
        .iter()
        .map(|a| xy(&a["geometry"]["center"]))
        .collect();
    centers.sort_by(|p, q| p[0].total_cmp(&q[0]));
    let w = 15f64.sqrt();
    assert!(
        centers.len() == 2 && near(centers[0], [-w, 7.0]) && near(centers[1], [w, 7.0]),
        "{centers:?}"
    );
    assert_eq!(
        s["regions"].as_array().unwrap().len(),
        1,
        "{}",
        s["regions"]
    );
}
