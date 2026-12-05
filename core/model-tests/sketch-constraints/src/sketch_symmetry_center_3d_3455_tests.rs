// SPDX-License-Identifier: MIT
//! Symmetry about a centre point in a sketch converted to a 3D sketch
//! (mitcad#3455, follow-up of mitcad#3394), through the JSON api with the
//! mock kernel. `sketch3d.convert` keeps each Symmetry about a point as an
//! in-plane relation of the sketch plane: two lines, two arcs and two
//! points stay a half turn apart about their centre when the 3D sketch's
//! points are dragged (the centre too), and converting back gives the same
//! constraints. A Symmetry about a line's midpoint is refused in words, as
//! every relation on a midpoint is.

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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn constrain(doc: &mut Document<MockKernel>, constraint: Value) -> String {
    let made = command(
        doc,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": constraint}),
    );
    made["constraints"][0]
        .as_str()
        .unwrap_or_else(|| panic!("no constraint in {made}"))
        .to_owned()
}

/// A point of the 3D sketch F1, in the sketch's coordinates.
fn at3(s: &Value, id: &str) -> [f64; 3] {
    let p = s["points"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"));
    [0, 1, 2].map(|k| p["at"][k].as_f64().unwrap())
}

/// Whether `b` is a half turn from `a` about `centre` in the sketch plane.
fn assert_opposite(s: &Value, a: &str, b: &str, centre: &str) {
    let (pa, pb, c) = (at3(s, a), at3(s, b), at3(s, centre));
    for k in 0..2 {
        assert!(
            ((pa[k] + pb[k]) / 2.0 - c[k]).abs() <= 1e-6,
            "{a} at {pa:?} and {b} at {pb:?} are not opposite about {centre} at {c:?}: {s}"
        );
    }
    for p in [pa, pb, c] {
        assert!(p[2].abs() <= 1e-6, "out of the sketch plane: {p:?}: {s}");
    }
}

fn drag3(doc: &mut Document<MockKernel>, point: &str, to: [f64; 3]) {
    command(
        doc,
        json!({"cmd": "sketch3d.drag", "sketch": "F1",
               "points": [{"point": point, "to": to}]}),
    );
}

/// A sketch on XY: the line c3 from p1 (10, 5) to p2 (30, 20) and the line
/// c6 from p4 (-11, -4) to p5 (-29, -21); the arcs c10 about p7 (20, -30)
/// from p8 (30, -30) to p9 (20, -20) and c14 about p11 (-21, 29) from p12
/// (-31, 29) to p13 (-21, 19); the free points p15 (5, 5), p16 (12, 9) and
/// p17 (-3, 2).
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
            "entities": [
                {"id": "p1", "type": "point", "at": [10, 5]},
                {"id": "p2", "type": "point", "at": [30, 20]},
                {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
                {"id": "p4", "type": "point", "at": [-11, -4]},
                {"id": "p5", "type": "point", "at": [-29, -21]},
                {"id": "c6", "type": "line", "start": "p4", "end": "p5"},
                {"id": "p7", "type": "point", "at": [20, -30]},
                {"id": "p8", "type": "point", "at": [30, -30]},
                {"id": "p9", "type": "point", "at": [20, -20]},
                {"id": "c10", "type": "arc", "center": "p7", "start": "p8", "end": "p9"},
                {"id": "p11", "type": "point", "at": [-21, 29]},
                {"id": "p12", "type": "point", "at": [-31, 29]},
                {"id": "p13", "type": "point", "at": [-21, 19]},
                {"id": "c14", "type": "arc", "center": "p11", "start": "p12", "end": "p13"},
                {"id": "p15", "type": "point", "at": [5, 5]},
                {"id": "p16", "type": "point", "at": [12, 9]},
                {"id": "p17", "type": "point", "at": [-3, 2]}]}}),
    );
    doc
}

#[test]
fn a_symmetry_about_a_centre_is_kept_in_the_plane_of_a_3d_sketch() {
    let mut d = design();
    let o = command(
        &mut d,
        json!({"cmd": "sketch.axis", "sketch": "F1", "axis": "origin"}),
    )["entity"]
        .as_str()
        .unwrap()
        .to_owned();
    let lines = constrain(
        &mut d,
        json!({"type": "symmetric", "a": "c3", "b": "c6", "axis": o}),
    );
    let arcs = constrain(
        &mut d,
        json!({"type": "symmetric", "a": "c10", "b": "c14", "axis": o}),
    );
    let points = constrain(
        &mut d,
        json!({"type": "symmetric", "a": "p16", "b": "p17", "axis": "p15"}),
    );
    let ours = [lines.clone(), arcs.clone(), points.clone()];

    let converted = command(&mut d, json!({"cmd": "sketch3d.convert", "sketch": "F1"}));
    assert_eq!(converted["type"], "spatial_sketch", "{converted}");
    for k in &ours {
        for list in [&converted["kept"]["constraints"], &converted["in_plane"]] {
            assert!(
                list.as_array().unwrap().iter().any(|v| v == k),
                "{k} not kept in the plane: {converted}"
            );
        }
    }
    assert!(!converted["status"].is_null(), "{converted}");
    assert_eq!(converted["status"]["redundant"], json!([]), "{converted}");

    let pairs = [
        ("p1", "p4", o.as_str()),
        ("p2", "p5", o.as_str()),
        ("p7", "p11", o.as_str()),
        ("p8", "p12", o.as_str()),
        ("p9", "p13", o.as_str()),
        ("p16", "p17", "p15"),
    ];
    let check = |d: &Document<MockKernel>| {
        let s = query(d, json!({"query": "sketch3d", "uid": "F1"}));
        assert!(!s["status"].is_null(), "{s}");
        for (a, b, centre) in pairs {
            assert_opposite(&s, a, b, centre);
        }
        s
    };
    let s = check(&d);
    for k in &ours {
        let row = s["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == k.as_str())
            .unwrap_or_else(|| panic!("no {k} in {s}"));
        assert_eq!(row["in_plane"], true, "{row}");
    }

    // Dragged in the 3D sketch: a line's end, an arc's end by more than a
    // quarter turn and the free centre; the pairs follow.
    drag3(&mut d, "p2", [36.0, 27.0, 0.0]);
    drag3(&mut d, "p9", [12.0, -38.0, 0.0]);
    drag3(&mut d, "p15", [-6.0, 14.0, 0.0]);
    let s = check(&d);
    let c = at3(&s, "p15");
    assert!(
        (c[0] + 6.0).abs() <= 1e-6 && (c[1] - 14.0).abs() <= 1e-6,
        "the centre at {c:?}: {s}"
    );

    // Back to a planar sketch: the same constraints about the same centres.
    command(
        &mut d,
        json!({"cmd": "sketch3d.convert_to_2d", "sketch": "F1"}),
    );
    let s = query(&d, json!({"query": "sketch", "uid": "F1"}));
    assert_eq!(s["solved"], true, "{s}");
    for (k, centre) in [(&lines, o.as_str()), (&arcs, o.as_str()), (&points, "p15")] {
        let row = s["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == k.as_str())
            .unwrap_or_else(|| panic!("no {k} in {s}"));
        assert_eq!(row["type"], "symmetric", "{row}");
        assert_eq!(row["axis"], centre, "{row}");
    }
}

#[test]
fn a_symmetry_about_a_midpoint_is_refused_in_words() {
    let mut d = design();
    constrain(
        &mut d,
        json!({"type": "symmetric", "a": "p16", "b": "p17", "axis": "c3:mid"}),
    );
    let before = query(&d, json!({"query": "sketch", "uid": "F1"}));
    let error = rejected(&mut d, json!({"cmd": "sketch3d.convert", "sketch": "F1"}));
    assert!(
        error.contains("which a 3D sketch does not take")
            && error.contains("hold a point there with Midpoint"),
        "{error}"
    );
    // Still the planar sketch, as it was.
    let s = query(&d, json!({"query": "sketch", "uid": "F1"}));
    assert_eq!(s["constraints"], before["constraints"], "{s}");
}
