// SPDX-License-Identifier: MIT
//! Section hatching per body (mitcad#3135) on the mock kernel, on the case
//! the ticket reports: a housing, an outer ring, a row of balls and an
//! inner ring side by side, cut by two sections on one sheet. Touching
//! bodies are hatched apart and each body keeps its pattern in both
//! sections; balls chosen as not sectioned are drawn whole and unhatched
//! while their neighbours stay cut; a body's own direction and spacing
//! hold after saving and opening again and are the same lines in the SVG,
//! PDF, DXF and DWG files; the view's Hatching switch still turns all of
//! it off.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use mitcad_dxf::Geometry;
use mitcad_model::Document;
use mitcad_model::drawing::trim_number;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

const HOUSING: &str = "F2.b0";
const OUTER: &str = "F4.b0";
const BALLS: &str = "F6.b0";
const INNER: &str = "F8.b0";

type Line = ([f64; 2], [f64; 2]);

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A fresh folder of the test's own beside the test program.
fn own_folder(name: &str) -> std::path::PathBuf {
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Four blocks 10 mm wide and high side by side along y, each touching
/// the next: the housing (y 0..10), the outer ring (10..20), the balls
/// (20..25) and the inner ring (25..35). A drawing with their front view
/// at 1:1 and two sections through all of them: across x (view 2) and
/// across z (view 3).
fn bearing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().cuts_sections.set(true);
    let mut steps = Vec::new();
    for (k, (y, depth)) in [(0, 10), (10, 10), (20, 5), (25, 10)]
        .into_iter()
        .enumerate()
    {
        let sketch = format!("F{}", 2 * k + 1);
        steps.push(json!({"cmd": "sketch.create"}));
        steps.push(
            json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, y],
                          "width": 10, "height": depth}),
        );
        steps.push(json!({"cmd": "add_feature", "def": {"type": "extrude",
                          "profiles": [{"sketch": sketch, "region": R}],
                          "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}));
    }
    command(&mut doc, Value::Array(steps));
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    let across_x = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[100, 105], [100, 135]], "at": [250, 120]}),
    );
    assert_eq!(across_x["view"], 2, "{across_x}");
    let across_z = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[85, 120], [115, 120]], "at": [250, 230]}),
    );
    assert_eq!(across_z["view"], 3, "{across_z}");
    doc
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// The first sheet's groups as the `drawing` query draws them.
fn groups(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["groups"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// The hatch lines of the view group `id` (`view-section`, `view-V3`).
fn hatch_lines(doc: &Document<MockKernel>, id: &str) -> Vec<Line> {
    groups(doc)
        .iter()
        .filter(|g| g["id"] == id)
        .flat_map(|g| g["items"].as_array().cloned().unwrap_or_default())
        .filter(|item| item["pen"] == "hatch")
        .map(|item| (point(&item["line"][0]), point(&item["line"][1])))
        .collect()
}

/// Every hatch line of the sheet, in order.
fn all_hatch_lines(doc: &Document<MockKernel>) -> Vec<Line> {
    groups(doc)
        .iter()
        .flat_map(|g| g["items"].as_array().cloned().unwrap_or_default())
        .filter(|item| item["pen"] == "hatch")
        .map(|item| (point(&item["line"][0]), point(&item["line"][1])))
        .collect()
}

/// A body's hatching as the sheet draws it: whether its lines rise to the
/// right (45°) and their spacing across them, 0.01 mm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Seen {
    rising: bool,
    spacing: i64,
}

/// The hatching of each body in view `view` (group `id`): each hatch
/// line's body found by the `drawing_hatch` query at its middle.
fn patterns(doc: &Document<MockKernel>, view: u64, id: &str) -> BTreeMap<String, Seen> {
    let mut by_body: BTreeMap<String, Vec<Line>> = BTreeMap::new();
    for (a, b) in hatch_lines(doc, id) {
        let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let found = query(
            doc,
            json!({"query": "drawing_hatch", "drawing": "D1", "view": view, "at": middle}),
        );
        let body = found["body"].as_str().unwrap().to_owned();
        by_body.entry(body).or_default().push((a, b));
    }
    by_body
        .into_iter()
        .map(|(body, lines)| {
            let rising: BTreeSet<bool> = lines
                .iter()
                .map(|(a, b)| (b[1] - a[1]) * (b[0] - a[0]) > 0.0)
                .collect();
            assert_eq!(rising.len(), 1, "{body}: lines both ways {lines:?}");
            let rising = rising.into_iter().next().unwrap();
            // Across the lines: along their normal.
            let normal = if rising { [-1.0, 1.0] } else { [1.0, 1.0] };
            let mut offsets: Vec<f64> = lines
                .iter()
                .map(|(a, _)| (a[0] * normal[0] + a[1] * normal[1]) / 2f64.sqrt())
                .collect();
            offsets.sort_by(f64::total_cmp);
            let spacing = offsets
                .windows(2)
                .map(|w| w[1] - w[0])
                .filter(|d| *d > 1e-6)
                .fold(f64::INFINITY, f64::min);
            assert!(spacing.is_finite(), "{body}: {lines:?}");
            (
                body,
                Seen {
                    rising,
                    spacing: (spacing * 100.0).round() as i64,
                },
            )
        })
        .collect()
}

#[test]
fn touching_bodies_are_hatched_apart_and_alike_in_every_view_of_the_sheet() {
    let doc = bearing();
    let across_x = patterns(&doc, 2, "view-section");
    let across_z = patterns(&doc, 3, "view-V3");
    let bodies: BTreeSet<&str> = [HOUSING, OUTER, BALLS, INNER].into_iter().collect();
    assert_eq!(
        across_x.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        bodies,
        "{across_x:?}"
    );
    // The housing keeps the plain hatching: 45° at 2.5 mm.
    assert_eq!(
        across_x[HOUSING],
        Seen {
            rising: true,
            spacing: 250
        }
    );
    // The outer ring that touches it the other way.
    assert!(!across_x[OUTER].rising, "{across_x:?}");
    // No two touching bodies alike.
    for (a, b) in [(HOUSING, OUTER), (OUTER, BALLS), (BALLS, INNER)] {
        assert_ne!(across_x[a], across_x[b], "{a} {b}: {across_x:?}");
    }
    // Each body the same in the other section of the sheet.
    assert_eq!(across_x, across_z);
}

#[test]
fn balls_not_sectioned_are_drawn_whole_while_the_rings_are_cut() {
    let mut doc = bearing();
    let result = command(
        &mut doc,
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2, "body": BALLS,
               "sectioned": false}),
    );
    assert_eq!(result["hatch"]["sectioned"], false, "{result}");
    // The kernel leaves them whole: the third of the bodies projected.
    let across_x = patterns(&doc, 2, "view-section");
    let uncut = doc.kernel().projected_uncut.borrow().clone();
    assert!(uncut.iter().any(|u| u == &vec![2]), "{uncut:?}");
    // No hatching of them; the housing and both rings still cut.
    let hatched: BTreeSet<&str> = across_x.keys().map(String::as_str).collect();
    assert_eq!(hatched, BTreeSet::from([HOUSING, OUTER, INNER]));
    assert_ne!(across_x[HOUSING], across_x[OUTER]);
    // The same in the other section.
    assert_eq!(across_x, patterns(&doc, 3, "view-V3"));
    // The sheet lists the choice.
    let sheet = &query(&doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0];
    assert_eq!(
        sheet["hatches"],
        json!([{"body": BALLS, "sectioned": false}]),
        "{sheet}"
    );
    // Undone, they are cut and hatched again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(patterns(&doc, 2, "view-section").contains_key(BALLS));
    // Sectioned again by a null (the drawing's own): no choice is kept.
    command(&mut doc, json!({"cmd": "redo"}));
    let result = command(
        &mut doc,
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2, "body": BALLS,
               "sectioned": null}),
    );
    assert_eq!(result["hatch"], Value::Null, "{result}");
    assert!(
        query(&doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]
            .get("hatches")
            .is_none()
    );
    assert!(patterns(&doc, 2, "view-section").contains_key(BALLS));
}

#[test]
fn a_bodys_own_hatching_is_kept_and_written_alike_in_every_file() {
    let mut doc = bearing();
    // Picked on the sheet: a point of the outer ring's cut face.
    let before = patterns(&doc, 2, "view-section");
    let on_outer = hatch_lines(&doc, "view-section")
        .into_iter()
        .map(|(a, b)| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0])
        .find(|m| {
            query(
                &doc,
                json!({"query": "drawing_hatch", "drawing": "D1", "view": 2, "at": m}),
            )["body"]
                == OUTER
        })
        .unwrap();
    let result = command(
        &mut doc,
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2, "at": on_outer,
               "angle": 45, "spacing": 4}),
    );
    assert_eq!(
        result["hatch"],
        json!({"body": OUTER, "angle": 45, "spacing": 4.0}),
        "{result}"
    );
    let chosen = patterns(&doc, 2, "view-section");
    assert_eq!(
        chosen[OUTER],
        Seen {
            rising: true,
            spacing: 400
        }
    );
    // The housing beside it stays apart from it, and as it was.
    assert_eq!(chosen[HOUSING], before[HOUSING]);
    assert_ne!(chosen[HOUSING], chosen[OUTER]);
    assert_eq!(chosen, patterns(&doc, 3, "view-V3"));
    // The query says what the sheet chose for it.
    let asked = query(
        &doc,
        json!({"query": "drawing_hatch", "drawing": "D1", "view": 2, "at": on_outer}),
    );
    assert_eq!(asked["body_choice"]["spacing"], 4.0, "{asked}");
    assert_eq!(asked["sectioned"], true, "{asked}");
    // Out of range, or of a component the body is not in: refused in
    // words.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2, "body": OUTER,
               "spacing": 50}),
    );
    assert!(error.contains("hatch spacing"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2, "at": on_outer,
               "of": "component", "angle": 135}),
    );
    assert!(error.contains("no component"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2, "body": OUTER,
               "angle": 60}),
    );
    assert!(error.contains("45 or 135"), "{error}");

    // Saved and opened again: the same lines.
    let lines = all_hatch_lines(&doc);
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["drawings"][0]["sheets"][0]["hatches"],
        json!([{"body": OUTER, "angle": 45, "spacing": 4.0}])
    );
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.kernel().cuts_sections.set(true);
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(all_hatch_lines(&loaded), lines);

    // The SVG, PDF, DXF and DWG files draw the same hatch lines.
    let dir = own_folder("section-hatch");
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    for file in ["sheet.svg", "sheet.pdf", "sheet.dxf", "sheet.dwg"] {
        command(
            &mut doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path(file)}),
        );
    }
    let svg = std::fs::read_to_string(path("sheet.svg")).unwrap();
    let pdf = String::from_utf8_lossy(&std::fs::read(path("sheet.pdf")).unwrap()).into_owned();
    let height = 297.0;
    for (a, b) in &lines {
        let n3 = |v: f64| trim_number(v, 3);
        let in_svg = format!(
            r#"x1="{}" y1="{}" x2="{}" y2="{}""#,
            n3(a[0]),
            n3(height - a[1]),
            n3(b[0]),
            n3(height - b[1])
        );
        assert!(svg.contains(&in_svg), "{in_svg}");
        let n4 = |v: f64| trim_number(v, 4);
        let in_pdf = format!("{} {} m {} {} l S", n4(a[0]), n4(a[1]), n4(b[0]), n4(b[1]));
        assert!(pdf.contains(&in_pdf), "{in_pdf}");
    }
    let dxf = mitcad_dxf::read_file(path("sheet.dxf")).unwrap();
    let dwg = mitcad_dwg::flat::drawing(
        &mitcad_dwg::read(&std::fs::read(path("sheet.dwg")).unwrap()).unwrap(),
    );
    for (name, drawing) in [("dxf", &dxf), ("dwg", &dwg)] {
        let hatched: Vec<Line> = drawing
            .entities
            .iter()
            .filter(|e| e.layer == "HATCH")
            .filter_map(|e| match &e.geometry {
                Geometry::Line { start, end } => Some(([start.x, start.y], [end.x, end.y])),
                _ => None,
            })
            .collect();
        assert_eq!(hatched.len(), lines.len(), "{name}");
        let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6;
        for (a, b) in &lines {
            assert!(
                hatched.iter().any(|(c, d)| near(*a, *c) && near(*b, *d)),
                "{name}: {a:?} {b:?}"
            );
        }
    }
    std::fs::remove_dir_all(&dir).ok();

    // Reset: the drawing's own hatching again.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2, "body": OUTER,
               "reset": true}),
    );
    assert_eq!(patterns(&doc, 2, "view-section"), before);
}

#[test]
fn the_views_hatching_switch_still_turns_it_all_off() {
    let mut doc = bearing();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2, "body": OUTER,
               "angle": 135, "spacing": 1.5}),
    );
    assert!(!hatch_lines(&doc, "view-section").is_empty());
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "hatch": false}),
    );
    assert!(hatch_lines(&doc, "view-section").is_empty());
    // The other section keeps its hatching, the outer ring as chosen.
    let across_z = patterns(&doc, 3, "view-V3");
    assert_eq!(
        across_z[OUTER],
        Seen {
            rising: false,
            spacing: 150
        }
    );
}
