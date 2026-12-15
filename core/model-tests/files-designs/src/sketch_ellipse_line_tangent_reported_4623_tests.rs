// SPDX-License-Identifier: MIT
//! The reporter's design of cloud report #1819 (mitcad#4623;
//! `MITCAD_MITCAD_REPORTED`/`cloud-1819`, the report's zip with content id
//! `77d7577b`, when it is there): its one sketch has a line whose end a
//! Coincident holds on a fixed ellipse (major radius 10 along the sketch's
//! vertical axis, minor radius 12), turned along the ellipse there by two
//! construction lines: a chord parallel to the line and a line from the
//! end square to the chord at its midpoint (exact on a circle; on this
//! ellipse it leaves the line about 1.4 degrees off the tangent). With the
//! helpers removed (their constraints go with them, the Coincident stays),
//! Tangent of the line and the ellipse is taken in either order and holds
//! the line tangent at its end, which then slides along the ellipse: two
//! degrees of freedom left. It stays so when the ellipse's radii change
//! and the line is dragged, through undo and redo, and saved and opened
//! again. Without the Coincident too, the line comes to touch the ellipse
//! close to its end and keeps that side.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-6;

/// The design's sketch, the line, its end on the ellipse and its far end,
/// the ellipse, the two construction lines, the Coincident and the
/// ellipse's radius dimensions, as the design names them.
const SKETCH: &str = "F1";
const LINE: &str = "c9";
const END: &str = "p11";
const FAR: &str = "p10";
const ELLIPSE: &str = "c12";
const HELPERS: [&str; 2] = ["c15", "c18"];
const COINCIDENT: &str = "k6";
const MAJOR: &str = "k14";
const MINOR: &str = "k15";

/// The report's zip: the one in the report's folder whose note gives its
/// SHA-256 starting with the content id, else the folder's only zip; None,
/// and a note, when the private test files are not here.
fn report_zip() -> Option<PathBuf> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("cloud-1819");
    let mut zips: Vec<PathBuf> = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "zip"))
        .collect();
    zips.sort();
    let by_id = zips.iter().find(|zip| {
        let mut note = zip.as_os_str().to_owned();
        note.push(".md");
        std::fs::read_to_string(PathBuf::from(note))
            .is_ok_and(|text| text.contains("SHA-256 77d7577b"))
    });
    let zip = by_id
        .cloned()
        .or_else(|| (zips.len() == 1).then(|| zips[0].clone()));
    if zip.is_none() {
        eprintln!("skipped: the report's zip is not in {}", folder.display());
    }
    zip
}

/// The reporter's design loaded with the mock kernel.
fn reported() -> Option<Document<MockKernel>> {
    let zip = report_zip()?;
    let archive = mitcad_zip::Archive::open(&zip).unwrap();
    let entry = archive
        .entries()
        .iter()
        .find(|e| e.name.ends_with(".mitcad"))
        .unwrap_or_else(|| panic!("no design in {}", zip.display()));
    let text = String::from_utf8(archive.read(entry).unwrap()).unwrap();
    let mut doc = Document::from_json(&text, MockKernel::default())
        .unwrap_or_else(|e| panic!("{}: {e}", zip.display()));
    doc.recompute();
    Some(doc)
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": SKETCH}).to_string())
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
        .unwrap_or_else(|| panic!("no {id} in {s}"))
        .clone()
}

fn has(s: &Value, list: &str, id: &str) -> bool {
    s[list]
        .as_array()
        .is_some_and(|items| items.iter().any(|e| e["id"] == id))
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    let p = &entity(s, id)["at"];
    [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn length(a: [f64; 2]) -> f64 {
    a[0].hypot(a[1])
}

fn dof(s: &Value) -> i64 {
    s["dof"]
        .as_i64()
        .unwrap_or_else(|| panic!("no degrees of freedom: {s}"))
}

/// The ellipse: centre, major semi-axis, minor semi-axis (the major one
/// turned left).
fn oval(s: &Value) -> ([f64; 2], [f64; 2], [f64; 2]) {
    let e = entity(s, ELLIPSE);
    let c = at(s, e["center"].as_str().unwrap());
    let a = sub(at(s, e["major"].as_str().unwrap()), c);
    let k = e["minor_radius"].as_f64().unwrap() / length(a);
    (c, a, [-a[1] * k, a[0] * k])
}

/// The sketch solves with nothing redundant or in conflict.
fn solves(s: &Value, what: &str) {
    assert!(s["error"].is_null(), "{what}: {s}");
    assert_eq!(s["solved"], true, "{what}: {s}");
    assert_eq!(s["redundant"], json!([]), "{what}: {s}");
    assert!(
        s["conflicts"].as_array().is_none_or(|c| c.is_empty()),
        "{what}: {s}"
    );
}

/// The line's end is on the ellipse and the line runs along the
/// ellipse's tangent there.
fn assert_tangent_at_end(s: &Value, what: &str) {
    solves(s, what);
    let (c, a, b) = oval(s);
    let r = sub(at(s, END), c);
    let (x, y) = (dot(r, a) / dot(a, a), dot(r, b) / dot(b, b));
    assert!(
        (x * x + y * y - 1.0).abs() <= TOL,
        "{what}: the end is off the ellipse: {s}"
    );
    let t = y.atan2(x);
    let tangent = [
        -a[0] * t.sin() + b[0] * t.cos(),
        -a[1] * t.sin() + b[1] * t.cos(),
    ];
    let w = sub(at(s, FAR), at(s, END));
    let sin = (tangent[0] * w[1] - tangent[1] * w[0]) / (length(tangent) * length(w));
    assert!(
        sin.abs() <= TOL,
        "{what}: the line leaves the tangent by {sin}: {s}"
    );
}

/// The line touches the ellipse somewhere: the gap between the line and
/// the ellipse's nearer side is 0; the side of the line the centre is on
/// (+1 left of the line's direction).
fn touching(s: &Value, what: &str) -> f64 {
    solves(s, what);
    let (gap, side) = gap_and_side(s);
    assert!(gap <= TOL, "{what}: the line is {gap} off the ellipse: {s}");
    side
}

/// The gap between the line and the ellipse's nearer side, and the side
/// of the line the centre is on.
fn gap_and_side(s: &Value) -> (f64, f64) {
    let (c, a, b) = oval(s);
    let line = entity(s, LINE);
    let p = at(s, line["start"].as_str().unwrap());
    let q = at(s, line["end"].as_str().unwrap());
    let u = sub(q, p);
    let n = [-u[1] / length(u), u[0] / length(u)];
    let amp = dot(n, a).hypot(dot(n, b));
    let dc = dot(n, sub(c, p));
    ((dc.abs() - amp).abs(), dc.signum())
}

/// The reporter's design with the helper lines removed: the Coincident
/// stays, the helpers' constraints go.
fn without_helpers() -> Option<Document<MockKernel>> {
    let mut d = reported()?;
    let s = sketch(&d);
    solves(&s, "as reported");
    command(
        &mut d,
        json!({"cmd": "sketch.remove", "sketch": SKETCH, "items": HELPERS}),
    );
    let s = sketch(&d);
    for helper in HELPERS {
        assert!(!has(&s, "entities", helper), "{helper} stays: {s}");
    }
    assert!(
        has(&s, "constraints", COINCIDENT),
        "the Coincident went: {s}"
    );
    solves(&s, "helpers removed");
    // The line turns about its end, which slides along the ellipse.
    assert_eq!(dof(&s), 3, "{s}");
    Some(d)
}

#[test]
fn the_reported_line_stays_tangent_at_its_coincident_end() {
    for line_first in [true, false] {
        let Some(mut d) = without_helpers() else {
            return;
        };
        let (a, b) = if line_first {
            (LINE, ELLIPSE)
        } else {
            (ELLIPSE, LINE)
        };
        let added = command(
            &mut d,
            json!({"cmd": "sketch.add_constraint", "sketch": SKETCH,
                   "constraint": {"type": "tangent", "a": a, "b": b}}),
        );
        assert!(
            added["constraints"]
                .as_array()
                .is_some_and(|k| !k.is_empty()),
            "{added}"
        );
        let s = sketch(&d);
        assert_tangent_at_end(&s, "tangent");
        // The end slides along the ellipse, the far end along the tangent.
        assert_eq!(dof(&s), 2, "{s}");

        // The ellipse's radii change.
        for (dimension, value) in [(MINOR, 15), (MAJOR, 13)] {
            command(
                &mut d,
                json!({"cmd": "sketch.set_dimension", "sketch": SKETCH,
                       "dimension": dimension, "value": value}),
            );
            assert_tangent_at_end(&sketch(&d), dimension);
        }

        // The line dragged by its far end.
        let before = at(&sketch(&d), FAR);
        command(
            &mut d,
            json!({"cmd": "sketch.drag", "sketch": SKETCH, "entity": FAR,
                   "to": [before[0] + 3.0, before[1] - 2.0]}),
        );
        let dragged = sketch(&d);
        assert_tangent_at_end(&dragged, "dragged");
        assert!(length(sub(at(&dragged, FAR), before)) > 1e-3, "{dragged}");

        // Undo and redo the drag; saved and opened again.
        command(&mut d, json!({"cmd": "undo"}));
        let undone = sketch(&d);
        assert_tangent_at_end(&undone, "undone");
        assert!(length(sub(at(&undone, FAR), before)) < 1e-6, "{undone}");
        command(&mut d, json!({"cmd": "redo"}));
        let redone = sketch(&d);
        assert_tangent_at_end(&redone, "redone");
        assert!(
            length(sub(at(&redone, FAR), at(&dragged, FAR))) < 1e-6,
            "{redone}"
        );
        let mut opened = Document::from_json(&d.to_json(), MockKernel::default()).unwrap();
        opened.recompute();
        let s = sketch(&opened);
        assert_tangent_at_end(&s, "opened again");
        assert_eq!(dof(&s), 2, "{s}");
    }
}

#[test]
fn without_the_coincident_the_reported_line_touches_where_it_is() {
    for line_first in [true, false] {
        let Some(mut d) = without_helpers() else {
            return;
        };
        command(
            &mut d,
            json!({"cmd": "sketch.remove", "sketch": SKETCH, "items": [COINCIDENT]}),
        );
        let s = sketch(&d);
        solves(&s, "free");
        assert_eq!(dof(&s), 4, "the line is free: {s}");
        let end = at(&s, END);
        // As reported the line is 1.4 degrees off the tangent at its end, a
        // few micrometres clear of the ellipse: the side it is on.
        let (gap, side) = gap_and_side(&s);
        assert!(gap > TOL && gap < 0.1, "{gap}: {s}");
        let (a, b) = if line_first {
            (LINE, ELLIPSE)
        } else {
            (ELLIPSE, LINE)
        };
        command(
            &mut d,
            json!({"cmd": "sketch.add_constraint", "sketch": SKETCH,
                   "constraint": {"type": "tangent", "a": a, "b": b}}),
        );
        let s = sketch(&d);
        assert_eq!(touching(&s, "tangent"), side, "{s}");
        // At the nearer side, close to where the end was on the ellipse:
        // the line turns the 1.4 degrees the helpers left.
        assert!(length(sub(at(&s, END), end)) < 1.0, "{s}");
        assert_eq!(dof(&s), 3, "{s}");

        command(
            &mut d,
            json!({"cmd": "sketch.set_dimension", "sketch": SKETCH,
                   "dimension": MINOR, "value": 15}),
        );
        assert_eq!(touching(&sketch(&d), "minor radius 15"), side);
        let before = at(&sketch(&d), FAR);
        command(
            &mut d,
            json!({"cmd": "sketch.drag", "sketch": SKETCH, "entity": FAR,
                   "to": [before[0] + 2.0, before[1] - 3.0]}),
        );
        assert_eq!(touching(&sketch(&d), "dragged"), side);
    }
}
