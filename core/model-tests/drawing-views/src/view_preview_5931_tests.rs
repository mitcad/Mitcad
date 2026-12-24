// SPDX-License-Identifier: MIT
//! Previews of views being placed (mitcad#5931) on the mock kernel: the
//! `drawing_view_preview` query answers the place, scale and box of the
//! view an `add_drawing_view` would add, and its lines, for every view
//! type (a base view at a scale and fitted, along another direction, a
//! projected view, a section, a detail at another scale than twice its
//! parent's, an auxiliary view), and the command then places the view
//! exactly there. Moved by the application with its `offset`, `grid` and
//! `along`, the preview lands where the command puts the view at another
//! point, with the same lines and nothing projected again; the preview
//! keeps nothing, and with `cached` it leaves a projection the cache does
//! not have to a job (`uncached`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn refused(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

fn point(value: &Value) -> [f64; 2] {
    [number(&value[0]), number(&value[1])]
}

/// Within the answer's rounding (a tenth of a micrometre).
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

fn near_point(a: [f64; 2], b: [f64; 2]) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn views(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    views(doc)
        .into_iter()
        .find(|v| v["id"] == id)
        .unwrap_or_else(|| panic!("no view {id}"))
}

fn preview(doc: &Document<MockKernel>, cmd: &Value) -> Value {
    query(
        doc,
        json!({"query": "drawing_view_preview", "command": cmd}),
    )
}

fn projections(doc: &Document<MockKernel>) -> usize {
    doc.kernel().projected.borrow().len()
}

/// The block 40 x 30 x 20 with its first edge the front edge of a 30°
/// chamfer at its top right (a straight edge the front view draws as a
/// line), on an A3 drawing with its front view at 1:1 (the block's x
/// 0..40 and z 0..20 on the sheet's 80..120 and 110..130). The edges'
/// names.
fn block() -> (Document<MockKernel>, Vec<String>) {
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
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    assert!(!names.is_empty(), "{names:?}");
    let t = 30f64.to_radians();
    let a = [30.0, 0.0, 20.0];
    let slant = 10.0 / t.cos();
    let b = [a[0] + slant * t.cos(), 0.0, a[2] - slant * t.sin()];
    doc.kernel()
        .edge_curves
        .borrow_mut()
        .insert(names[0].clone(), CurveGeometry::Line { start: a, end: b });
    *doc.kernel().drawn_curves.borrow_mut() = vec![vec![a, b]];
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    (doc, names)
}

/// Previews `cmd`, checks that the preview keeps nothing, runs it and
/// checks that the view is placed where the preview put it, at its scale
/// and with its box; the preview and the new view's id.
fn placed_as_previewed(doc: &mut Document<MockKernel>, cmd: Value) -> (Value, u64) {
    let before = views(doc).len();
    let shown = preview(doc, &cmd);
    assert_eq!(views(doc).len(), before, "a preview adds nothing: {shown}");
    let lines = shown["lines"]
        .as_array()
        .unwrap_or_else(|| panic!("{shown}"));
    assert!(!lines.is_empty(), "{shown}");
    assert_eq!(
        number(&shown["points"]) as usize,
        lines
            .iter()
            .map(|l| l.as_array().unwrap().len())
            .sum::<usize>(),
        "{shown}"
    );
    let added = command(doc, cmd.clone())["view"].as_u64().unwrap();
    assert_eq!(shown["view"], added, "{shown}");
    let placed = view(doc, added);
    assert_eq!(shown["type"], placed["type"], "{shown} {placed}");
    assert!(
        near_point(point(&shown["place"]), point(&placed["place"])),
        "{cmd}: preview {shown} placed {placed}"
    );
    assert!(
        near(number(&shown["scale"]), number(&placed["scale"])),
        "{cmd}: preview {shown} placed {placed}"
    );
    for i in 0..2 {
        assert!(
            near_point(point(&shown["box"][i]), point(&placed["box"][i])),
            "{cmd}: preview {shown} placed {placed}"
        );
    }
    (shown, added)
}

#[test]
fn every_view_types_preview_is_where_and_as_large_as_the_view_placed() {
    let (mut doc, names) = block();
    // A base view at another scale and along another direction, and one
    // fitted to the sheet.
    let (top, _) = placed_as_previewed(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [300, 230], "scale": "1:2"}),
    );
    assert!(near(number(&top["scale"]), 0.5), "{top}");
    assert_eq!(top["motion"], "free", "{top}");
    let (fitted, _) = placed_as_previewed(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "right",
               "at": [320, 90], "scale": "fit"}),
    );
    assert!(number(&fitted["scale"]) > 0.0, "{fitted}");
    // A projected view above the front view: kept in line with it, it
    // moves up and down only.
    let (above, _) = placed_as_previewed(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "at": [100, 200]}),
    );
    assert_eq!(above["side"], "above", "{above}");
    assert_eq!(above["motion"], "along", "{above}");
    assert!(near_point(point(&above["along"]), [0.0, 1.0]), "{above}");
    // A section across the front view at another scale than its parent's.
    placed_as_previewed(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[100, 100], [100, 140]], "at": [190, 120], "scale": "2:1"}),
    );
    // A detail at three times its parent's scale, not twice.
    let (detail, _) = placed_as_previewed(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
               "center": [82, 112], "radius": 5, "at": [60, 60], "scale": "3:1"}),
    );
    assert!(near(number(&detail["scale"]), 3.0), "{detail}");
    assert!(
        near_point(point(&detail["place"]), [60.0, 60.0]),
        "{detail}"
    );
    // An auxiliary view square to the chamfer's edge: on its projection
    // line.
    let (auxiliary, _) = placed_as_previewed(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "auxiliary", "parent": 1,
               "edge": {"body": "F2.b0", "edge": names[0]}, "at": [150, 190]}),
    );
    assert_eq!(auxiliary["motion"], "along", "{auxiliary}");
}

/// Where the application puts a preview for a pointer at `at`: the place
/// for the pointer (`offset`), on the grid when the answer snapped to one,
/// then on its line through the previewed place when it moves along one.
fn moved(shown: &Value, at: [f64; 2]) -> [f64; 2] {
    let offset = point(&shown["offset"]);
    let mut p = [at[0] + offset[0], at[1] + offset[1]];
    if let Some(step) = shown["grid"].as_f64() {
        p = p.map(|v| (v / step).round() * step);
    }
    match shown["motion"].as_str() {
        Some("along") => {
            let d = point(&shown["along"]);
            let base = point(&shown["place"]);
            let t = (p[0] - base[0]) * d[0] + (p[1] - base[1]) * d[1];
            [base[0] + d[0] * t, base[1] + d[1] * t]
        }
        Some("fixed") => point(&shown["place"]),
        _ => p,
    }
}

#[test]
fn a_preview_moved_with_the_pointer_lands_where_the_view_is_placed_and_projects_nothing_again() {
    let (mut doc, _) = block();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "grid": 5, "snap_grid": true}),
    );
    for (kind, first, then) in [
        // A base view along another direction: anywhere, on the grid.
        (
            json!({"type": "base", "direction": "top", "scale": "1:2"}),
            [301.3, 231.7],
            [287.9, 241.2],
        ),
        // A view projected beside the front view: along it only.
        (
            json!({"type": "projected", "parent": 1}),
            [181.2, 117.4],
            [203.9, 131.6],
        ),
    ] {
        let cmd = |at: [f64; 2]| {
            let mut c =
                json!({"cmd": "add_drawing_view", "drawing": "D1", "at": at, "on_grid": true});
            for (k, v) in kind.as_object().unwrap() {
                c[k] = v.clone();
            }
            c
        };
        let shown = preview(&doc, &cmd(first));
        assert_eq!(number(&shown["grid"]), 5.0, "{shown}");
        let projected = projections(&doc);
        // Asked again at another point: nothing projected, the same lines
        // about its place.
        let again = preview(&doc, &cmd(then));
        assert_eq!(projections(&doc), projected, "{again}");
        assert_eq!(again["lines"], shown["lines"], "{again}");
        assert!(
            near_point(point(&again["offset"]), point(&shown["offset"])),
            "{again}"
        );
        assert!(
            again["projections"]
                .as_array()
                .is_some_and(|notes| notes.iter().all(|n| n["cached"] == true)),
            "{again}"
        );
        // Moved by the application from the first answer: where the
        // command places the view at that point, and the command projects
        // nothing again.
        let expected = moved(&shown, then);
        let added = command(&mut doc, cmd(then))["view"].as_u64().unwrap();
        assert_eq!(projections(&doc), projected, "placed from the cache");
        let place = point(&view(&doc, added)["place"]);
        assert!(
            near_point(place, expected),
            "{kind}: {place:?} != {expected:?}"
        );
    }
}

#[test]
fn a_preview_keeps_nothing_and_leaves_what_the_cache_lacks_to_a_job() {
    let (mut doc, _) = block();
    let cmd = json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
                     "direction": "bottom", "at": [300, 100], "scale": "1:1"});
    let projected = projections(&doc);
    // Only from the cache: a direction not projected yet waits for a job.
    let waits = query(
        &doc,
        json!({"query": "drawing_view_preview", "command": cmd, "cached": true}),
    );
    assert_eq!(waits["uncached"], true, "{waits}");
    assert_eq!(projections(&doc), projected, "{waits}");
    // Asked in the job: projected once, said in its projections.
    let made = preview(&doc, &cmd);
    assert_eq!(projections(&doc), projected + 1, "{made}");
    assert!(
        made["projections"]
            .as_array()
            .is_some_and(|notes| notes.iter().any(|n| n["view"] == 2 && n["cached"] == false)),
        "{made}"
    );
    // Then from the cache at once.
    let cached = query(
        &doc,
        json!({"query": "drawing_view_preview", "command": cmd, "cached": true}),
    );
    assert!(cached.get("uncached").is_none(), "{cached}");
    assert_eq!(cached["lines"], made["lines"], "{cached}");
    // Nothing was kept: no view, nothing to undo but the drawing's own
    // steps.
    assert_eq!(views(&doc).len(), 1);
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(views(&doc).is_empty(), "the front view's step undone");
    // A limit on the points leaves the shortest lines out.
    command(&mut doc, json!({"cmd": "redo"}));
    let few = query(
        &doc,
        json!({"query": "drawing_view_preview", "command": cmd, "limit": 2}),
    );
    assert_eq!(few["thinned"], true, "{few}");
    assert!(number(&few["points"]) <= 2.0, "{few}");
    // Only a view's adding is previewed, with a pixel of some size.
    let other = refused(
        &doc,
        json!({"query": "drawing_view_preview",
               "command": {"cmd": "delete_drawing_view", "drawing": "D1", "view": 1}}),
    );
    assert!(other.contains("add_drawing_view"), "{other}");
    let pixel = refused(
        &doc,
        json!({"query": "drawing_view_preview", "command": cmd, "pixel": 0}),
    );
    assert!(pixel.contains("pixel"), "{pixel}");
}
