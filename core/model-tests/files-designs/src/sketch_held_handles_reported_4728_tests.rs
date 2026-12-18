// SPDX-License-Identifier: MIT
//! The reporter's design of cloud report #1880 (mitcad#4728, a follow-up
//! of mitcad#4567; `MITCAD_MITCAD_REPORTED`/`cloud-1880`, the report's zip
//! with content id `f5caf48f`, when it is there): its one sketch has a Fit
//! Point Spline through six points from the origin, one on the y axis, an
//! own tangent at the fourth and no handle relation; every fit point placed
//! by its distances from the origin, and a line from the first fit point
//! held tangent to the spline, with a horizontal distance and a length.
//! Its handles still dragged after Auto Constrain. Now `sketch.auto_constrain`
//! with dimensions holds every fit point's tangent (a handle length and a
//! handle angle, the end the tangency holds its length only), the sketch
//! fully constrained and the spline as it was; a drag of any handle is
//! refused in words; a second run adds nothing; one undo takes the run
//! back.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The design's sketch, its spline and the spline's fit points in order,
/// as the design names them.
const SKETCH: &str = "F1";
const SPLINE: &str = "c2";
const FIT: [&str; 6] = ["p1", "p3", "p4", "p5", "p6", "p7"];

/// The report's zip: the one in the report's folder whose note gives its
/// SHA-256 starting with the content id, else the folder's only zip; None,
/// and a note, when the private test files are not here.
fn report_zip() -> Option<PathBuf> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("cloud-1880");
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
            .is_ok_and(|text| text.contains("SHA-256 f5caf48f"))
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

fn xy(v: &Value) -> [f64; 2] {
    [
        v[0].as_f64().unwrap_or_else(|| panic!("not a place: {v}")),
        v[1].as_f64().unwrap_or_else(|| panic!("not a place: {v}")),
    ]
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The spline's handles in the order of its fit points.
fn handles(s: &Value) -> Vec<Value> {
    entity(s, SPLINE)["handles"]
        .as_array()
        .unwrap_or_else(|| panic!("no handles: {s}"))
        .clone()
}

/// How many driving dimensions of `kind` name a handle of fit point
/// `point` (either side).
fn naming(s: &Value, kind: &str, point: &str) -> usize {
    let prefix = format!("{SPLINE}:{point}:");
    s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| {
            d["type"] == kind && d["handle"].as_str().is_some_and(|h| h.starts_with(&prefix))
        })
        .count()
}

fn handle_dimensions(s: &Value) -> usize {
    FIT.iter()
        .map(|p| naming(s, "handle_length", p) + naming(s, "handle_angle", p))
        .sum()
}

fn solves(s: &Value, what: &str) {
    assert!(s["error"].is_null(), "{what}: {s}");
    assert_eq!(s["solved"], true, "{what}: {s}");
    assert_eq!(s["redundant"], json!([]), "{what}: {s}");
    assert!(
        s["conflicts"].as_array().is_none_or(|c| c.is_empty()),
        "{what}: {s}"
    );
}

#[test]
fn auto_constrain_holds_every_handle_of_the_reported_spline() {
    let Some(mut d) = reported() else {
        return;
    };
    let before = sketch(&d);
    solves(&before, "as saved");
    assert_eq!(handle_dimensions(&before), 0, "no handle dimension yet");
    let was = handles(&before);
    assert_eq!(was.len(), FIT.len());
    // As reported: the handles dragged (the end the tangency holds along
    // its direction only).
    assert!(
        was.iter()
            .all(|h| h["drag"] == "free" || h["drag"] == "length"),
        "{was:?}"
    );

    let result = command(
        &mut d,
        json!({"cmd": "sketch.auto_constrain", "sketch": SKETCH}),
    );
    assert_eq!(result["dof"], 0, "{result}");
    let after = sketch(&d);
    solves(&after, "after Auto Constrain");
    assert_eq!(after["dof"], 0, "{after}");
    // Every fit point's tangent held: a length and an angle, the first
    // (the line's tangency holds its direction) its length only.
    for (j, p) in FIT.iter().enumerate() {
        assert_eq!(naming(&after, "handle_length", p), 1, "{p}: {result}");
        let angles = if j == 0 { 0 } else { 1 };
        assert_eq!(naming(&after, "handle_angle", p), angles, "{p}: {result}");
    }
    assert_eq!(result["added"]["handle_length"], 6, "{result}");
    assert_eq!(result["added"]["handle_angle"], 5, "{result}");
    // The spline as it was: its fit points and tangents.
    let now = handles(&after);
    for (a, b) in was.iter().zip(&now) {
        assert!(dist(xy(&a["at"]), xy(&b["at"])) <= 0.01, "{a} vs {b}");
        assert!(
            dist(xy(&a["tangent"]), xy(&b["tangent"])) <= 1e-4,
            "{a} vs {b}"
        );
        assert_eq!(b["drag"], "fixed", "{b}");
    }

    // A drag of any handle is refused in words, the sketch as it was.
    for h in &now {
        let (side, tip) = if h["after"].is_null() {
            ("before", xy(&h["before"]))
        } else {
            ("after", xy(&h["after"]))
        };
        let error = d
            .command(
                &json!({"cmd": "sketch.set_spline_tangent", "sketch": SKETCH,
                        "curve": SPLINE, "point": h["point"], "side": side,
                        "to": [tip[0] + 4.0, tip[1] + 3.0]})
                .to_string(),
            )
            .expect_err("a held handle does not move")
            .to_string();
        assert!(error.contains("length and direction"), "{error}");
    }
    let dragged = sketch(&d);
    for (a, b) in now.iter().zip(&handles(&dragged)) {
        assert!(
            dist(xy(&a["tangent"]), xy(&b["tangent"])) <= 1e-9,
            "{a} vs {b}"
        );
    }

    // One undo takes the run back.
    command(&mut d, json!({"cmd": "undo"}));
    let undone = sketch(&d);
    assert_eq!(handle_dimensions(&undone), 0, "{undone}");
    assert_eq!(undone["dof"], before["dof"], "{undone}");
    command(&mut d, json!({"cmd": "redo"}));
    assert_eq!(handle_dimensions(&sketch(&d)), 11);

    // A second run adds nothing.
    let again = command(
        &mut d,
        json!({"cmd": "sketch.auto_constrain", "sketch": SKETCH}),
    );
    assert_eq!(again["dimensions"], json!([]), "{again}");
    assert_eq!(handle_dimensions(&sketch(&d)), 11);
}
