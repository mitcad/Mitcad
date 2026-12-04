// SPDX-License-Identifier: MIT
//! A closed fit point spline crossed a fraction of a picometre past its
//! seam (mitcad#3402, GitHub #1139): the crossing's parameter snapped to
//! the spline's first knot, the piece after the seam was empty, and the
//! cutter sliced the knots from 4 to 0 and aborted the program. Profiles
//! (sketch regions), a fit point dragged along a line there, Undo and Trim,
//! with the mock kernel.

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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc.query(&query.to_string()).unwrap();
    serde_json::from_str(&answer).unwrap()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "sketch", "uid": "F1"}))
}

fn entity(s: &Value, id: &str) -> Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
        .clone()
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

/// The sketch's regions' areas, checked to be a sound sketch.
fn areas(s: &Value) -> Vec<f64> {
    assert!(s["error"].is_null(), "{s}");
    s["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["area"].as_f64().unwrap())
        .collect()
}

/// A sketch with the line y = 0 from x = -20 to 100 and a closed fit point
/// spline from `first` (its seam) through points below and above the line
/// and one on it: the line crosses it at its seam and at (80, 0). The
/// spline's id, its first fit point's and the line's.
fn crossed(first: [f64; 2]) -> (Document<MockKernel>, String, String, String) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [-20, 0], "end": [100, 0]}),
    );
    let made = command(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "closed": true,
               "points": [first, [40, -10], [80, 0], [40, 12]]}),
    );
    let spline = made["made"][0].as_str().unwrap().to_owned();
    let s = sketch(&d);
    let seam = entity(&s, &spline)["points"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let line = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "line")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    (d, spline, seam, line)
}

/// The spline's seam point: its first control point.
fn seam_point(s: &Value, spline: &str) -> [f64; 2] {
    xy(&entity(s, spline)["geometry"]["control"][0])
}

/// The distance of `p` from the line's solved position.
fn off_line(s: &Value, line: &str, p: [f64; 2]) -> f64 {
    let g = &entity(s, line)["geometry"];
    let (a, b) = (xy(&g["start"]), xy(&g["end"]));
    let d = [b[0] - a[0], b[1] - a[1]];
    ((p[0] - a[0]) * d[1] - (p[1] - a[1]) * d[0]).abs() / d[0].hypot(d[1])
}

#[test]
fn a_closed_spline_crossed_just_past_its_seam_has_its_two_profiles() {
    // On the line: the halves above and below it.
    let (d, ..) = crossed([0.0, 0.0]);
    let whole: f64 = areas(&sketch(&d)).iter().sum();
    assert_eq!(areas(&sketch(&d)).len(), 2);
    // The seam a tenth of a picometre to 30 picometres above the line: the
    // crossing a fraction of a picometre past the seam, which aborted the
    // program on making the regions.
    for e in [1e-13, 1e-12, 3e-11] {
        for x in [0.0, 1.5] {
            let (mut d, ..) = crossed([x, e]);
            let s = sketch(&d);
            let found = areas(&s);
            assert_eq!(found.len(), 2, "{x}, {e}: {s}");
            if x == 0.0 {
                let sum: f64 = found.iter().sum();
                assert!((sum - whole).abs() < 1e-6, "{e}: {sum} for {whole}");
            }
            // Each half extrudes: its profile closes.
            for region in s["regions"].as_array().unwrap() {
                let key = region["key"].as_str().unwrap();
                let extrude = command(
                    &mut d,
                    json!({"cmd": "add_feature", "def": {"type": "extrude",
                           "profiles": [{"sketch": "F1", "region": key}],
                           "extent": {"type": "distance", "distance": 5},
                           "operation": "new_body"}}),
                );
                assert!(extrude["error"].is_null(), "{x}, {e}: {extrude}");
            }
        }
    }
}

#[test]
fn a_fit_point_dragged_along_a_line_at_the_seam_keeps_the_sketch_usable() {
    // The seam's fit point held on the line: a drag moves the line with it
    // and the crossing stays at the seam, as far off as the solve leaves
    // it. Dragged to (1.0123, 0.3) it aborted the program.
    let (mut d, spline, seam, line) = crossed([1.0, 0.0]);
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "coincident", "point": seam, "entity": line}}),
    );
    assert_eq!(areas(&sketch(&d)).len(), 2);
    let mut positions = Vec::new();
    for x in [1.0123, 1.1123, 0.9403, 1.0603] {
        command(
            &mut d,
            json!({"cmd": "sketch.drag", "sketch": "F1", "entity": seam, "to": [x, 0.3]}),
        );
        let s = sketch(&d);
        assert_eq!(areas(&s).len(), 2, "{x}: {s}");
        let p = seam_point(&s, &spline);
        assert!(off_line(&s, &line, p) < 1e-6, "{x}: {p:?}");
        positions.push(p);
    }
    // A later drag away from the line's old place works as ever.
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": seam, "to": [-3, 0.5]}),
    );
    let s = sketch(&d);
    assert_eq!(areas(&s).len(), 2, "{s}");
    let p = seam_point(&s, &spline);
    assert!(
        (p[0] + 3.0).abs() < 1e-3 && (p[1] - 0.5).abs() < 1e-3,
        "{p:?}"
    );
    // Each drag is an undo step of its own, back to where it left it.
    for before in positions.iter().rev() {
        command(&mut d, json!({"cmd": "undo"}));
        let s = sketch(&d);
        assert_eq!(areas(&s).len(), 2, "{s}");
        let p = seam_point(&s, &spline);
        assert!(
            (p[0] - before[0]).abs() < 1e-9 && (p[1] - before[1]).abs() < 1e-9,
            "{p:?} for {before:?}"
        );
    }
}

#[test]
fn trim_keeps_the_piece_across_a_seam_crossed_just_past_it() {
    // The part below the line trimmed away: the spline from the crossing
    // at (80, 0) round over the top to the one just past the seam.
    let (mut d, spline, _, _) = crossed([0.0, 1e-12]);
    command(
        &mut d,
        json!({"cmd": "sketch.trim", "sketch": "F1", "curve": spline, "at": [40, -10]}),
    );
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    let e = entity(&s, &spline);
    assert_eq!(e["type"], "spline", "{e}");
    let control = e["geometry"]["control"].as_array().unwrap();
    let (start, end) = (xy(&control[0]), xy(control.last().unwrap()));
    assert!(
        start[1].abs() < 1e-9 && end[1].abs() < 1e-9,
        "on the line: {e}"
    );
    let mut xs = [start[0], end[0]];
    xs.sort_by(f64::total_cmp);
    assert!(xs[0].abs() < 1e-6 && (xs[1] - 80.0).abs() < 1e-6, "{e}");
    // It goes over the top.
    assert!(control.iter().any(|c| xy(c)[1] > 5.0), "{e}");
    assert_eq!(areas(&s).len(), 1, "{s}");
}
