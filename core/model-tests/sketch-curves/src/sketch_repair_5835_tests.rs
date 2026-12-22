// SPDX-License-Identifier: MIT
//! Sketch repair for imported outlines (mitcad#5835, follow-up of
//! mitcad#5828) through the API: a messy SVG drawing (a square left open
//! by 0.03 mm, one of its sides drawn twice, two overlapping rectangles)
//! and a messy DXF drawing (a square open by 0.04 mm with a side drawn
//! twice) repaired by Clean Up in one undo step that Undo takes back; the
//! inserts' `outlines`; Check Sketch's places, V-Carve's tolerated overlap
//! and its safe repairs; no undo step when nothing changes; the single
//! repairs and their refusals. With the mock kernel.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// 100 x 100 mm, a viewBox unit 1 mm.
const MESSY_SVG: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100">
  <path d="M10 10 L40 10 L40 40 L10 40 L10 10.03" fill="none" stroke="black"/>
  <path d="M40 40 L40 10" fill="none" stroke="black"/>
  <path d="M60 10 H80 V30 H60 Z"/>
  <path d="M70 20 H90 V40 H70 Z"/>
</svg>
"#;

/// A 30 mm square in millimetres, open by 0.04 mm at (0, 0), its right
/// side drawn twice.
const MESSY_DXF: &str = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n\
0\nLINE\n8\n0\n10\n0\n20\n0\n11\n30\n21\n0\n\
0\nLINE\n8\n0\n10\n30\n20\n0\n11\n30\n21\n30\n\
0\nLINE\n8\n0\n10\n30\n20\n30\n11\n0\n21\n30\n\
0\nLINE\n8\n0\n10\n0\n20\n30\n11\n0\n21\n0.04\n\
0\nLINE\n8\n0\n10\n30\n20\n0\n11\n30\n21\n30\n\
0\nENDSEC\n0\nEOF\n";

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
    let answer = doc
        .query(&json!({"query": "sketch", "uid": "F1"}).to_string())
        .unwrap();
    serde_json::from_str(&answer).unwrap()
}

fn with_sketch() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    d
}

/// A drawing written to a file of its own.
fn file(text: &str, tag: &str, name: &str) -> String {
    let dir = mitcad_model::testing::unique_temp_dir(tag);
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path.to_str().unwrap().to_owned()
}

fn counts(open: u64, closed: u64, loose: u64) -> Value {
    json!({"open": open, "closed": closed, "loose_ends": loose})
}

#[test]
fn a_messy_svg_is_cleaned_up_in_one_undo_step() {
    let mut d = with_sketch();
    let path = file(MESSY_SVG, "repair-5835-svg", "messy.svg");
    let inserted = command(
        &mut d,
        json!({"cmd": "sketch.import_svg", "sketch": "F1", "path": path}),
    );
    // The open square (its doubled side makes it branch) and the two
    // rectangles.
    assert_eq!(inserted["outlines"], counts(1, 2, 2), "{inserted}");
    let before = sketch(&d);
    let inserted_step = d.undo_label().map(str::to_owned);
    // Check Sketch: the gap's two loose ends, the doubled side, the
    // rectangles' two crossings; nothing changes.
    let checked = command(&mut d, json!({"cmd": "sketch.check", "sketch": "F1"}));
    assert_eq!(checked["changed"], false, "{checked}");
    let repair = &checked["repair"];
    assert_eq!(repair["kinds"]["loose_end"], 2, "{repair}");
    assert_eq!(repair["kinds"]["duplicate"], 1, "{repair}");
    assert_eq!(repair["kinds"]["crossing"], 2, "{repair}");
    let first = &repair["problems"][0];
    assert_eq!(first["place"]["kind"], "point", "{first}");
    assert_eq!(first["place"]["at"].as_array().map(Vec::len), Some(3));
    assert!(first["message"].as_str().is_some_and(|m| !m.is_empty()));
    assert_eq!(d.undo_label().map(str::to_owned), inserted_step);
    // V-Carve takes the rectangles' overlap.
    let v_carve = command(
        &mut d,
        json!({"cmd": "sketch.check", "sketch": "F1", "v_carve": true}),
    );
    assert_eq!(v_carve["repair"]["tolerated"], 2, "{v_carve}");
    assert_eq!(v_carve["repair"]["kinds"]["crossing"], 0, "{v_carve}");
    // Clean Up with Merge Regions: one undo step.
    let cleaned = command(
        &mut d,
        json!({"cmd": "sketch.clean_up", "sketch": "F1", "merge_regions": true}),
    );
    assert_eq!(cleaned["changed"], true, "{cleaned}");
    let repair = &cleaned["repair"];
    assert_eq!(repair["before"], counts(1, 2, 2), "{repair}");
    assert_eq!(repair["after"], counts(0, 2, 0), "{repair}");
    assert_eq!(repair["duplicates"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        repair["joined"]["joined"].as_array().map(Vec::len),
        Some(1),
        "{repair}"
    );
    assert_eq!(repair["merged"]["groups"], 1, "{repair}");
    assert_eq!(repair["fitted"], Value::Null);
    assert_eq!(repair["unresolved"], 0, "{repair}");
    assert_eq!(d.undo_label(), Some("Clean Up in Sketch1"));
    // The square and the rectangles' union are profiles.
    assert_eq!(sketch(&d)["regions"].as_array().map(Vec::len), Some(2));
    // Nothing left to join: no undo step.
    let again = command(
        &mut d,
        json!({"cmd": "sketch.join_open_ends", "sketch": "F1"}),
    );
    assert_eq!(again["changed"], false, "{again}");
    assert_eq!(again["made"], json!([]));
    assert_eq!(d.undo_label(), Some("Clean Up in Sketch1"));
    // Undo takes the whole clean-up back.
    let undone = command(&mut d, json!({"cmd": "undo"}));
    assert_eq!(undone["label"], "Clean Up in Sketch1", "{undone}");
    assert_eq!(sketch(&d)["entities"], before["entities"]);
}

#[test]
fn a_messy_dxf_is_cleaned_up_and_checked() {
    let mut d = with_sketch();
    let path = file(MESSY_DXF, "repair-5835-dxf", "messy.dxf");
    let inserted = command(
        &mut d,
        json!({"cmd": "sketch.import_dxf", "sketch": "F1", "path": path}),
    );
    assert_eq!(inserted["outlines"]["open"], 1, "{inserted}");
    assert_eq!(inserted["outlines"]["loose_ends"], 2, "{inserted}");
    let cleaned = command(&mut d, json!({"cmd": "sketch.clean_up", "sketch": "F1"}));
    let repair = &cleaned["repair"];
    assert_eq!(repair["after"], counts(0, 1, 0), "{repair}");
    assert_eq!(repair["duplicates"][0]["how"], "same", "{repair}");
    assert!(repair["joined"]["joined"][0]["gap"].as_f64().unwrap() > 0.039);
    assert_eq!(repair["merged"], Value::Null);
    assert_eq!(repair["unresolved"], 0, "{repair}");
    assert_eq!(d.undo_label(), Some("Clean Up in Sketch1"));
    assert_eq!(sketch(&d)["regions"].as_array().map(Vec::len), Some(1));
}

#[test]
fn the_single_repairs_and_their_refusals() {
    let mut d = with_sketch();
    // An open chain of three lines, a gap of 0.3 mm in another chain.
    for (start, end) in [([0, 0], [10, 0]), ([10, 0], [10, 10]), ([10, 10], [0, 10])] {
        command(
            &mut d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
        );
    }
    let s = sketch(&d);
    let first = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "line")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // Wider than the tolerance: told, not joined, until bridged.
    command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [30, 0], "end": [40, 0]}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [40.3, 0], "end": [40, 10]}),
    );
    // Lines added one by one end at the same places without sharing a
    // point: the first run welds those (gaps of zero) and tells the wider
    // gap; a second run has nothing to join and makes no undo step.
    let welded = command(
        &mut d,
        json!({"cmd": "sketch.join_open_ends", "sketch": "F1"}),
    );
    assert_eq!(welded["changed"], true, "{welded}");
    let joined = welded["repair"]["joined"].as_array().unwrap();
    assert!(!joined.is_empty(), "{welded}");
    assert!(
        joined.iter().all(|j| j["gap"].as_f64().unwrap() < 1e-9),
        "{welded}"
    );
    assert!(welded["repair"]["bridged"].as_array().unwrap().is_empty());
    let told = command(
        &mut d,
        json!({"cmd": "sketch.join_open_ends", "sketch": "F1"}),
    );
    assert_eq!(told["changed"], false, "{told}");
    let wider = told["repair"]["wider"].as_array().unwrap();
    assert!(
        wider
            .iter()
            .any(|g| (g["width"].as_f64().unwrap() - 0.3).abs() < 1e-9),
        "{told}"
    );
    let bridged = command(
        &mut d,
        json!({"cmd": "sketch.join_open_ends", "sketch": "F1", "bridge": 0.5}),
    );
    assert_eq!(bridged["changed"], true, "{bridged}");
    assert_eq!(
        bridged["repair"]["bridged"].as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(d.undo_label(), Some("Join Open Ends in Sketch1"));
    // Close with a Line closes the first chain.
    let closed = command(
        &mut d,
        json!({"cmd": "sketch.close_with_line", "sketch": "F1", "curve": first}),
    );
    assert!(closed["repair"]["line"].is_string(), "{closed}");
    assert_eq!(closed["repair"]["after"]["closed"], 1, "{closed}");
    assert_eq!(d.undo_label(), Some("Close with a Line in Sketch1"));
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.close_with_line", "sketch": "F1", "curve": first}),
    );
    assert!(error.contains("the outline is closed already"), "{error}");
    // Refusals in words.
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.join_open_ends", "sketch": "F1", "tolerance": 0}),
    );
    assert!(
        error.contains("the tolerance must be more than zero"),
        "{error}"
    );
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.fit_lines_and_arcs", "sketch": "F1", "max_angle": 200}),
    );
    assert!(error.contains("Max Angle"), "{error}");
    // Nothing to remove, merge or fit: no undo step.
    for cmd in [
        "sketch.remove_duplicates",
        "sketch.merge_regions",
        "sketch.fit_lines_and_arcs",
    ] {
        let answer = command(&mut d, json!({"cmd": cmd, "sketch": "F1"}));
        assert_eq!(answer["changed"], false, "{cmd}: {answer}");
    }
    assert_eq!(d.undo_label(), Some("Close with a Line in Sketch1"));
}
