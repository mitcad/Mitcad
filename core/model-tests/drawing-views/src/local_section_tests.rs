// SPDX-License-Identifier: MIT
//! A local section of a view (mitcad#3519, GitHub #1169): an in-place cut
//! within a closed boundary drawn on a base view, to a depth from the front
//! of what the view shows. The kernel is given the boundary in the view's
//! coordinates and the depth; the cut faces within the boundary are
//! hatched while the rest of the view keeps its outline; the cut survives
//! editing the view, saving and opening, its details show it, the views
//! projected from it do not, and the export draws it as the sheet does.
//! The mock kernel gives a box's cut face as the boundary within the box's
//! outline where the plane at the depth crosses the box.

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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// A block 40 x 30 x 20 from the origin and a drawing with its front view
/// at 1:1 at [100, 120] on an A3 sheet: the block's x 0..40 and z 0..20 on
/// the sheet's 80..120 and 110..130, its front (y 0) nearest the eye.
fn front_view() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    doc
}

/// The boundary drawn on the sheet: a rectangle from (90, 115) to
/// (110, 125), the view's x 10..30 and y 5..15.
fn boundary() -> Value {
    json!([[90, 115], [110, 115], [110, 125], [90, 125]])
}

/// A local section of the front view 10 mm deep.
fn cut(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_local_section": {"boundary": boundary(), "depth": 10}}),
    );
}

/// A view of the first sheet in the `drawing` query.
fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// The first sheet's groups as the `drawing` query draws them.
fn groups(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["groups"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

type Line = ([f64; 2], [f64; 2]);

/// The lines of the view group `id` drawn with `pen` (or every other pen
/// when `other`).
fn lines(doc: &Document<MockKernel>, id: &str, pen: &str, other: bool) -> Vec<Line> {
    groups(doc)
        .iter()
        .filter(|g| g["id"] == id)
        .flat_map(|g| g["items"].as_array().cloned().unwrap_or_default())
        .filter(|item| item.get("line").is_some() && (item["pen"] == pen) != other)
        .map(|item| (point(&item["line"][0]), point(&item["line"][1])))
        .collect()
}

fn inside(p: [f64; 2], low: [f64; 2], high: [f64; 2]) -> bool {
    (0..2).all(|k| p[k] >= low[k] - 1e-6 && p[k] <= high[k] + 1e-6)
}

/// The local sections the kernel was given by its last projection that
/// had any.
fn last_locals(doc: &Document<MockKernel>) -> Vec<mitcad_model_drawing::LocalCut> {
    doc.kernel()
        .projected_locals
        .borrow()
        .iter()
        .rev()
        .find(|l| !l.is_empty())
        .cloned()
        .unwrap_or_default()
}

fn same_boundary(got: &[[f64; 2]], want: &[[f64; 2]]) -> bool {
    got.len() == want.len()
        && got
            .iter()
            .zip(want)
            .all(|(a, b)| near(a[0], b[0]) && near(a[1], b[1]))
}

const IN_VIEW: [[f64; 2]; 4] = [[10.0, 5.0], [30.0, 5.0], [30.0, 15.0], [10.0, 15.0]];

#[test]
fn a_local_section_hatches_its_cut_within_its_boundary_and_keeps_the_outline() {
    let mut doc = front_view();
    assert!(lines(&doc, "view-front", "hatch", false).is_empty());
    let outline = lines(&doc, "view-front", "hatch", true);
    cut(&mut doc);

    // Kept in the view's coordinates with its depth, and given so to the
    // kernel.
    let local = &view(&doc, 1)["local_sections"];
    assert_eq!(local.as_array().map(Vec::len), Some(1), "{local}");
    assert_eq!(local[0]["depth"], 10.0);
    let kept: Vec<[f64; 2]> = local[0]["boundary"]
        .as_array()
        .unwrap()
        .iter()
        .map(point)
        .collect();
    assert!(same_boundary(&kept, &IN_VIEW), "{kept:?}");
    let given = last_locals(&doc);
    assert_eq!(given.len(), 1);
    assert!(same_boundary(&given[0].boundary, &IN_VIEW), "{given:?}");
    assert!(near(given[0].depth, 10.0));

    // Hatched only within the boundary; the block's outline is drawn as
    // it was.
    let hatch = lines(&doc, "view-front", "hatch", false);
    assert!(!hatch.is_empty());
    for (a, b) in &hatch {
        assert!(
            inside(*a, [90.0, 115.0], [110.0, 125.0]) && inside(*b, [90.0, 115.0], [110.0, 125.0]),
            "{a:?} {b:?}"
        );
    }
    assert_eq!(lines(&doc, "view-front", "hatch", true), outline);

    // A click on the cut face finds the block, as on a section's.
    let found = query(
        &doc,
        json!({"query": "drawing_hatch", "drawing": "D1", "view": 1, "at": [100, 120]}),
    );
    assert!(
        found["body"].as_str().is_some_and(|b| !b.is_empty()),
        "{found}"
    );

    // Deeper than the block: the plane misses it, nothing is hatched.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "local_section_depth": {"index": 0, "depth": 40}}),
    );
    assert_eq!(view(&doc, 1)["local_sections"][0]["depth"], 40.0);
    assert!(lines(&doc, "view-front", "hatch", false).is_empty());
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(!lines(&doc, "view-front", "hatch", false).is_empty());

    // Taken out: the view as it was.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "remove_local_section": 0}),
    );
    assert_eq!(view(&doc, 1)["local_sections"], json!([]));
    assert!(lines(&doc, "view-front", "hatch", false).is_empty());
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        view(&doc, 1)["local_sections"].as_array().map(Vec::len),
        Some(1)
    );
}

#[test]
fn a_local_section_survives_editing_saving_and_opening() {
    let mut doc = front_view();
    cut(&mut doc);
    let hatched = lines(&doc, "view-front", "hatch", false);

    // Moved: the cut moves with the view, its boundary the same in it. The
    // hatch lines keep to the sheet's own spacing, so how many cross the
    // moved face may differ; all of them lie within the moved boundary.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [10, 0]}),
    );
    let moved = lines(&doc, "view-front", "hatch", false);
    assert!(!moved.is_empty());
    for (a, b) in &moved {
        assert!(
            inside(*a, [100.0, 115.0], [120.0, 125.0])
                && inside(*b, [100.0, 115.0], [120.0, 125.0]),
            "{a:?} {b:?}"
        );
    }
    let kept: Vec<[f64; 2]> = view(&doc, 1)["local_sections"][0]["boundary"]
        .as_array()
        .unwrap()
        .iter()
        .map(point)
        .collect();
    assert!(same_boundary(&kept, &IN_VIEW), "{kept:?}");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(lines(&doc, "view-front", "hatch", false), hatched);

    // A second one beside it; one over it is refused.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_local_section": {"boundary": [[82, 112], [88, 112], [88, 118]], "depth": 5}}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_local_section": {"boundary": [[95, 118], [105, 118], [105, 130]], "depth": 5}}),
    );
    assert!(error.contains("overlaps"), "{error}");

    // Saved and opened again: both kept and cut again.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let stored = &file["drawings"][0]["sheets"][0]["views"][0]["local_sections"];
    assert_eq!(stored.as_array().map(Vec::len), Some(2), "{stored}");
    assert_eq!(stored[0]["depth"], 10.0);
    assert_eq!(stored[1]["depth"], 5.0);
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    // Drawn from the file (the `drawing` query projects the view): both
    // cuts given to the kernel, hatched as before.
    assert_eq!(
        lines(&loaded, "view-front", "hatch", false),
        lines(&doc, "view-front", "hatch", false)
    );
    assert_eq!(last_locals(&loaded).len(), 2);

    // Turned a quarter turn on the sheet: the boundary turns with the
    // view, so that it cuts where it did.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "rotation": 90}),
    );
    let turned: Vec<[f64; 2]> = view(&doc, 1)["local_sections"][0]["boundary"]
        .as_array()
        .unwrap()
        .iter()
        .map(point)
        .collect();
    let want: Vec<[f64; 2]> = IN_VIEW.iter().map(|p| [-p[1], p[0]]).collect();
    assert!(same_boundary(&turned, &want), "{turned:?}");
}

#[test]
fn details_show_the_local_section_and_projected_views_do_not() {
    let mut doc = front_view();
    cut(&mut doc);
    // A view from above and a detail of the cut.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "at": [100, 200]}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
               "center": [100, 120], "radius": 8, "at": [250, 120]}),
    );
    assert!(!lines(&doc, "view-detail", "hatch", false).is_empty());
    let projected = groups(&doc)
        .iter()
        .filter(|g| g["id"] != "view-front" && g["id"] != "view-detail")
        .filter_map(|g| g["id"].as_str().map(str::to_owned))
        .filter(|id| id.starts_with("view-"))
        .collect::<Vec<_>>();
    assert!(!projected.is_empty());
    for id in &projected {
        assert!(lines(&doc, id, "hatch", false).is_empty(), "{id}");
    }
    assert_eq!(view(&doc, 2)["local_sections"], json!([]));
}

#[test]
fn the_export_draws_the_local_section_as_the_sheet_does() {
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("local-section-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let count = |doc: &mut Document<MockKernel>, name: &str| {
        let path = dir.join(name);
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
        );
        let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
        text.matches("HATCH").count()
    };
    let mut doc = front_view();
    let before = count(&mut doc, "before.dxf");
    cut(&mut doc);
    let after = count(&mut doc, "after.dxf");
    assert!(after > before, "{before} {after}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_local_section_needs_a_closed_boundary_a_depth_and_a_base_or_projected_view() {
    let mut doc = front_view();
    let local = |boundary: Value, depth: f64| {
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_local_section": {"boundary": boundary, "depth": depth}})
    };
    let error = refused(&mut doc, local(json!([[90, 115], [110, 115]]), 10.0));
    assert!(error.contains("three corners"), "{error}");
    let error = refused(&mut doc, local(boundary(), 0.0));
    assert!(error.contains("depth"), "{error}");
    let error = refused(
        &mut doc,
        local(json!([[90, 115], [110, 125], [110, 115], [90, 125]]), 10.0),
    );
    assert!(error.contains("crosses itself"), "{error}");
    let error = refused(
        &mut doc,
        local(json!([[90, 115], [100, 115], [110, 115]]), 10.0),
    );
    assert!(error.contains("no area"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "remove_local_section": 0}),
    );
    assert!(error.contains("local section"), "{error}");
    // Not in a section view.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[95, 105], [95, 135]], "at": [250, 120]}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 2,
               "add_local_section": {"boundary": boundary(), "depth": 10}}),
    );
    assert!(
        error.contains("base, projected or auxiliary view"),
        "{error}"
    );
    // Nothing of them was kept.
    assert_eq!(view(&doc, 1)["local_sections"], json!([]));
}
