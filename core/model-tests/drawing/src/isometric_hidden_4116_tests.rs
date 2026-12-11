// SPDX-License-Identifier: MIT
//! Hidden Edges in isometric views (mitcad#4116) on the mock kernel, whose
//! boxes are hollow here (`MockKernel::hollow_walls`: the cavity's edges,
//! hidden from every side, given as hidden lines when a view asks for
//! them): an isometric view draws its hidden edges with the hidden pen
//! when its own Hidden Edges is on, and none when it is off, which new
//! isometric views start with; a section view draws none whatever its
//! style; an isometric view of a design file written before, whose Hidden
//! Edges drew nothing, is read with it off; an exploded isometric view
//! draws the hidden edges of the moved parts where the explode view puts
//! them, its trail lines as they were.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    let answer = doc
        .query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
        .unwrap();
    serde_json::from_str::<Value>(&answer).unwrap()["sheets"][0].clone()
}

/// A view of the sheet in the `drawing` query.
fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// Whether a view's style in the `drawing` query has Hidden Edges on.
fn hidden_on(doc: &Document<MockKernel>, id: u64) -> bool {
    view(doc, id)["style"]["hidden_lines"] == true
}

/// The lines and polylines of the view group `group` drawn with `pen`,
/// each as its points on the sheet (mm).
fn drawn(doc: &Document<MockKernel>, group: &str, pen: &str) -> Vec<Vec<[f64; 2]>> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["id"] == group)
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter(|i| i["pen"] == pen)
        .filter_map(|i| i.get("line").or_else(|| i.get("polyline")).cloned())
        .map(|points| serde_json::from_value(points).unwrap())
        .collect()
}

/// The box on the sheet (lowest and highest corner, mm) of a model box
/// (`low` to `high`) as view `id` of the first sheet sees it.
fn sheet_box(doc: &Document<MockKernel>, id: u32, low: [f64; 3], high: [f64; 3]) -> [[f64; 2]; 2] {
    let drawing = doc.find_drawing("D1").unwrap();
    let sheet = &drawing.sheets[0];
    let spec = sheet.spec(id).unwrap();
    let place = sheet.view(id).unwrap().place;
    let scale = sheet.scale(id);
    let mut out = [[f64::MAX; 2], [f64::MIN; 2]];
    for i in 0..8 {
        let p: [f64; 3] = std::array::from_fn(|k| if i & (1 << k) == 0 { low[k] } else { high[k] });
        let v = spec.project(p);
        for k in 0..2 {
            let s = place[k] + scale * v[k];
            out[0][k] = out[0][k].min(s);
            out[1][k] = out[1][k].max(s);
        }
    }
    out
}

/// Whether every point of a line lies in a box on the sheet.
fn inside(line: &[[f64; 2]], b: [[f64; 2]; 2]) -> bool {
    line.iter()
        .all(|p| (0..2).all(|k| p[k] > b[0][k] - 1e-6 && p[k] < b[1][k] + 1e-6))
}

/// A kernel whose boxes are hollow with walls `wall` thick.
fn hollow(wall: f64) -> MockKernel {
    let kernel = MockKernel::default();
    kernel.hollow_walls.set(Some(wall));
    kernel
}

/// A hollow 40 x 30 x 20 box (F2.b0, walls 2 thick: its cavity x 2 to 38,
/// y 2 to 28, z 2 to 18) and an A3 drawing without views.
fn hollow_box() -> Document<MockKernel> {
    let mut doc = Document::new(hollow(2.0));
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "add_drawing", "size": "A3"},
        ]),
    );
    doc
}

const CAVITY: [[f64; 3]; 2] = [[2.0, 2.0, 2.0], [38.0, 28.0, 18.0]];

#[test]
fn an_isometric_view_draws_its_hidden_edges_when_its_hidden_edges_is_on() {
    let mut doc = hollow_box();
    // A new isometric view: Hidden Edges off, nothing hidden drawn.
    let iso = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "iso",
               "at": [120, 150], "scale": "1:1"}),
    )["view"]
        .as_u64()
        .unwrap();
    assert!(!hidden_on(&doc, iso));
    assert!(view(&doc, iso)["no_hidden_lines"].is_null());
    let seen = drawn(&doc, "view-iso", "thick");
    assert!(!seen.is_empty());
    assert!(drawn(&doc, "view-iso", "hidden").is_empty());

    // On: the cavity's edges, with the hidden pen, inside the cavity's
    // box as the view sees it; the seen lines as they were.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": iso,
               "style": {"hidden_lines": true}}),
    );
    assert!(hidden_on(&doc, iso));
    let hidden = drawn(&doc, "view-iso", "hidden");
    assert!(!hidden.is_empty());
    let cavity = sheet_box(&doc, iso as u32, CAVITY[0], CAVITY[1]);
    assert!(
        hidden.iter().all(|l| inside(l, cavity)),
        "{hidden:?} {cavity:?}"
    );
    assert_eq!(drawn(&doc, "view-iso", "thick").len(), seen.len());

    // Off again: none.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": iso,
               "style": {"hidden_lines": false}}),
    );
    assert!(!hidden_on(&doc, iso));
    assert!(drawn(&doc, "view-iso", "hidden").is_empty());
}

#[test]
fn a_section_view_draws_no_hidden_edges_whatever_its_style() {
    let mut doc = hollow_box();
    // The front view at 1:1, the box's middle at (100, 80): x 80 to 120,
    // y 70 to 90 on the sheet; cut across its middle.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 80], "scale": "1:1", "style": {"hidden_lines": true}}),
    );
    let section = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[100, 60], [100, 100]], "at": [220, 80],
               "style": {"hidden_lines": true}}),
    )["view"]
        .as_u64()
        .unwrap();
    // The front view draws the cavity hidden; the section none.
    assert!(!drawn(&doc, "view-front", "hidden").is_empty());
    assert_eq!(view(&doc, section)["no_hidden_lines"], "section");
    assert!(drawn(&doc, "view-section", "hidden").is_empty());
    let drawing = doc.find_drawing("D1").unwrap();
    assert!(!drawing.sheets[0].spec(section as u32).unwrap().hidden);
}

#[test]
fn new_isometric_views_start_with_hidden_edges_off() {
    let mut doc = hollow_box();
    // Its parent's Hidden Edges on: a view projected from its corner, an
    // isometric view, does not take it.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 80], "scale": "1:1", "style": {"hidden_lines": true}}),
    );
    let corner = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above_right"}),
    )["view"]
        .as_u64()
        .unwrap();
    assert!(hidden_on(&doc, 1));
    assert!(!hidden_on(&doc, corner));
    assert!(view(&doc, corner)["no_hidden_lines"].is_null());
    let drawing = doc.find_drawing("D1").unwrap();
    assert!(drawing.sheets[0].isometric(corner as u32));
    assert!(!drawing.sheets[0].spec(corner as u32).unwrap().hidden);
    // Turned on, it draws them.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": corner,
               "style": {"hidden_lines": true}}),
    );
    assert!(hidden_on(&doc, corner));
    let drawing = doc.find_drawing("D1").unwrap();
    assert!(drawing.sheets[0].spec(corner as u32).unwrap().hidden);

    // A drawing laid out with Hidden Edges: its front view has them, its
    // isometric view not.
    let mut doc = hollow_box();
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing", "layout": {"sheet": "A3", "views": ["front", "iso"],
               "hidden_lines": true}}),
    );
    let laid_out = doc
        .find_drawing(added["drawing"].as_str().unwrap())
        .unwrap();
    let sheet = &laid_out.sheets[0];
    let iso = sheet
        .views
        .iter()
        .find(|v| sheet.isometric(v.id))
        .map(|v| v.id)
        .unwrap();
    let front = sheet.views.iter().find(|v| v.id != iso).unwrap().id;
    assert!(sheet.style(front).hidden_lines && sheet.spec(front).unwrap().hidden);
    assert!(!sheet.style(iso).hidden_lines && !sheet.spec(iso).unwrap().hidden);
}

#[test]
fn an_isometric_view_saved_before_with_hidden_edges_on_is_read_with_it_off() {
    let mut doc = hollow_box();
    let iso = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "iso",
               "at": [120, 150], "scale": "1:1", "style": {"hidden_lines": true}}),
    )["view"]
        .as_u64()
        .unwrap();
    assert!(!drawn(&doc, "view-iso", "hidden").is_empty());
    // Saved now, the view says its Hidden Edges counts; read again, it
    // draws them.
    let saved = doc.to_json();
    let mut file: Value = serde_json::from_str(&saved).unwrap();
    let stored = &mut file["drawings"][0]["sheets"][0]["views"][0];
    assert_eq!(stored["style"]["hidden_lines"], true, "{stored}");
    assert_eq!(stored["isometric_hidden_lines"], true, "{stored}");
    // Reading a file does not evaluate its geometry: recomputed as when
    // the app opens it.
    let mut again = Document::from_json(&saved, hollow(2.0)).unwrap();
    command(&mut again, json!({"cmd": "recompute"}));
    assert!(hidden_on(&again, iso));
    assert!(!drawn(&again, "view-iso", "hidden").is_empty());

    // As a design file written before mitcad#4116 has it: Hidden Edges on
    // in its style, which drew nothing. Read with it off, drawn as before.
    stored
        .as_object_mut()
        .unwrap()
        .remove("isometric_hidden_lines");
    let mut old = Document::from_json(&file.to_string(), hollow(2.0)).unwrap();
    command(&mut old, json!({"cmd": "recompute"}));
    // The seen edges are drawn, the hidden ones not.
    assert!(!drawn(&old, "view-iso", "thick").is_empty());
    assert!(!hidden_on(&old, iso));
    assert!(view(&old, iso)["no_hidden_lines"].is_null());
    assert!(drawn(&old, "view-iso", "hidden").is_empty());
    let drawing = old.find_drawing("D1").unwrap();
    assert!(!drawing.sheets[0].spec(iso as u32).unwrap().hidden);
    // Saved again unchanged, it stays so.
    let resaved: Value = serde_json::from_str(&old.to_json()).unwrap();
    assert!(
        resaved["drawings"][0]["sheets"][0]["views"][0]
            .get("isometric_hidden_lines")
            .is_none()
    );
    // Turned on by hand: drawn.
    command(
        &mut old,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": iso,
               "style": {"hidden_lines": true}}),
    );
    assert!(hidden_on(&old, iso));
    assert!(!drawn(&old, "view-iso", "hidden").is_empty());
}

/// Base, a hollow 40 x 30 x 10 block (F2.b0), and Pin, a hollow 10 x 10 x
/// 20 block (F4.b0) standing on it at (10, 10, 10), walls 1 thick; an
/// explode view that moves the pin 60 along x; an A3 drawing.
fn exploded_assembly() -> Document<MockKernel> {
    let mut doc = Document::new(hollow(1.0));
    command(&mut doc, json!({"cmd": "create_component", "name": "Base"}));
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Pin",
               "transform": {"translation": [10, 10, 10]}}),
    );
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "add_explode_view", "steps": [
            {"occurrences": ["Pin:1"], "distance": 60, "direction": "x"}]}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

#[test]
fn an_exploded_isometric_view_draws_the_moved_parts_hidden_edges_where_they_are() {
    // The reporter's case: an exploded isometric view with its hidden
    // edges dashed.
    let mut doc = exploded_assembly();
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "iso",
               "at": [180, 150], "scale": "1:1", "explode": "Explode1"}),
    );
    assert!(drawn(&doc, "view-iso", "hidden").is_empty());
    let trails = drawn(&doc, "view-iso", "phantom");
    assert_eq!(trails.len(), 1, "{trails:?}");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "style": {"hidden_lines": true}}),
    );
    let hidden = drawn(&doc, "view-iso", "hidden");
    // The base's cavity (x 1 to 39, y 1 to 29, z 1 to 9) and the pin's at
    // its explode place (x 71 to 79, y 11 to 19, z 11 to 29), not where it
    // stands assembled.
    let base = sheet_box(&doc, 1, [1.0, 1.0, 1.0], [39.0, 29.0, 9.0]);
    let pin = sheet_box(&doc, 1, [71.0, 11.0, 11.0], [79.0, 19.0, 29.0]);
    let assembled = sheet_box(&doc, 1, [11.0, 11.0, 11.0], [19.0, 19.0, 29.0]);
    assert!(
        hidden.iter().all(|l| inside(l, base) || inside(l, pin)),
        "{hidden:?}"
    );
    assert!(hidden.iter().any(|l| inside(l, pin)), "{hidden:?}");
    assert!(
        !hidden
            .iter()
            .any(|l| inside(l, assembled) && !inside(l, base)),
        "{hidden:?}"
    );
    // The trail line keeps its own line type and place.
    assert_eq!(drawn(&doc, "view-iso", "phantom"), trails);
}
