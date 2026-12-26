// SPDX-License-Identifier: MIT
//! The reporter's design of GitHub mitcad/Mitcad#324 in three versions
//! (mitcad#1774; `MITCAD_MITCAD_REPORTED`/`github-324`, when it is there):
//! rounded outlines round a triangle.
//!
//! - After the reporter's steps: one outline is fully defined; the arcs of
//!   another have free radii, and dragging one changes its radius; centres
//!   made coincident with their corners fix the radii of a third.
//! - Two line distances to lines that are no longer parallel are flagged.
//! - A corner arc keeps its side when the design's scale goes from 4 to 6
//!   and back.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The reporter's design at `version` (a folder under `github-324`, or the
/// folder itself for ""), loaded with the mock kernel; None, and a note,
/// when the private test files are not here.
fn reported(version: &str) -> Option<Document<MockKernel>> {
    let Ok(root) = std::env::var("MITCAD_MITCAD_REPORTED") else {
        eprintln!("skipped: MITCAD_MITCAD_REPORTED is not set");
        return None;
    };
    let folder = PathBuf::from(root).join("github-324").join(version);
    let Ok(listing) = std::fs::read_dir(&folder) else {
        eprintln!("skipped: {} is not here", folder.display());
        return None;
    };
    // Each folder holds one design.
    let design = listing
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.is_file() && p.extension().is_some_and(|x| x == "mitcad"));
    let Some(design) = design else {
        eprintln!("skipped: no design in {}", folder.display());
        return None;
    };
    let mut d = Document::load_design(&design, MockKernel::default())
        .unwrap_or_else(|e| panic!("{}: {e}", design.display()));
    d.recompute();
    Some(d)
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn radius(s: &Value, arc: &str) -> f64 {
    entity(s, arc)["geometry"]["radius"].as_f64().unwrap()
}

/// The sine of an arc's sweep counter-clockwise from its start to its end:
/// positive for an arc shorter than a half circle.
fn side(s: &Value, arc: &str) -> f64 {
    let g = &entity(s, arc)["geometry"];
    (g["end_angle"].as_f64().unwrap() - g["start_angle"].as_f64().unwrap()).sin()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().map(|x| x.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

#[test]
fn the_reported_design_solves_after_the_reporters_steps() {
    let Some(mut d) = reported("") else {
        return;
    };
    // The outline that was right (F31): fully defined as it was.
    let s = sketch(&d, "F31");
    assert!(s["error"].is_null(), "{s}");
    assert_eq!(s["dof"], 0, "{s}");
    // The arcs without tangents (F30): the radii are free, nothing
    // redundant.
    let s = sketch(&d, "F30");
    assert!(s["error"].is_null(), "{s}");
    assert_eq!(s["dof"], 3, "{s}");
    assert_eq!(s["redundant"], json!([]), "{s}");
    // Its arc about p3 dragged outward along its middle: the radius grows,
    // and stays when the sketch is solved again.
    let g = &entity(&s, "c13")["geometry"];
    let (start, end) = (
        g["start_angle"].as_f64().unwrap(),
        g["end_angle"].as_f64().unwrap(),
    );
    let middle = (start + end) / 2.0;
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F30", "entity": "c13",
               "by": [3.0 * middle.cos(), 3.0 * middle.sin()]}),
    );
    d.recompute();
    let s = sketch(&d, "F30");
    assert!(s["error"].is_null(), "{s}");
    // Its ends lie on lines 15.95 from its centre, so its radius is
    // sqrt(15.95^2 + t^2) for the slide t of each end along its line; the
    // pull along the corner's middle slides each by its share along the
    // line, 3 mm times the sine of half the arc's sweep (the line and the
    // corner's middle meet at a right angle less half the sweep). The radius
    // grows only with the square of the slide: 3 mm make it 16.19, not 19.
    let slide = (radius(&s, "c13").powi(2) - 15.95f64.powi(2)).sqrt();
    let share = 3.0 * ((end - start) / 2.0).sin();
    assert!(slide > 1.0, "{slide}: {s}");
    assert!((slide - share).abs() < 0.05, "{slide} / {share}: {s}");
    assert_eq!(s["dof"], 3, "{s}");
    // The third outline (F32): each centre made coincident with its corner.
    for (centre, corner) in [("p16", "p3"), ("p20", "p5"), ("p24", "p2")] {
        command(
            &mut d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F32",
                   "constraint": {"type": "coincident", "point": centre, "entity": corner}}),
        );
    }
    let s = sketch(&d, "F32");
    assert!(s["error"].is_null(), "{s}");
    assert_eq!(s["dof"], 0, "{s}");
    for arc in ["c13", "c17", "c21"] {
        assert!((radius(&s, arc) - 15.95).abs() < 1e-6, "{arc}: {s}");
    }
}

#[test]
fn the_reported_line_distances_between_turned_lines_are_flagged() {
    let Some(d) = reported("16dd280") else {
        return;
    };
    // Two distances to lines whose parallels were deleted.
    let s = sketch(&d, "F34");
    assert!(s["error"].is_null(), "{s}");
    let flagged = strings(&s["not_parallel"]);
    assert!(!flagged.is_empty(), "{s}");
    assert!(
        flagged.iter().all(|k| k == "k5" || k == "k7"),
        "{flagged:?}: {s}"
    );
    assert!(
        strings(&s["warning_messages"])
            .iter()
            .any(|w| w.contains("not parallel")),
        "{s}"
    );
}

#[test]
fn the_reported_corner_arc_keeps_its_side_from_scale_4_to_6_and_back() {
    let Some(mut d) = reported("55fefb5") else {
        return;
    };
    // The lower corner arc (c21), at the configuration's Scale 4.
    let s = sketch(&d, "F34");
    assert!(s["error"].is_null(), "{s}");
    let before = side(&s, "c21");
    assert!(before.abs() > 0.1, "{s}");
    for scale in ["6", "4"] {
        command(
            &mut d,
            json!({"cmd": "set_parameter", "name": "Scale", "expression": scale}),
        );
        let s = sketch(&d, "F34");
        assert!(s["error"].is_null(), "Scale {scale}: {s}");
        assert_eq!(
            side(&s, "c21").signum(),
            before.signum(),
            "Scale {scale}: the corner arc flipped: {s}"
        );
    }
}
