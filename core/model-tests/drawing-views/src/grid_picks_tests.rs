// SPDX-License-Identifier: MIT
//! Snap to Grid for labels, letters and the clicks of Line, Arc, Break and
//! Detail View (mitcad#4635, GitHub #1518) on the mock kernel, a front
//! view placed off the sheet's grid: `drawing_snap` with a `point` puts a
//! sheet point on the sheet's grid or on a view's (through its place),
//! along one axis only for a break's side, as given while Snap to Grid is
//! off or free; the `drawing` query gives each view's label's anchor
//! (`label_at`) and its letters' (`letter_at`), so that a dragged label or
//! letter lands its anchor on the grid; a detail's letter beside its
//! circle is dragged and put back on its own as a section's letters are.
//! With a `slide` a point stays on the line along it (mitcad#6124): a
//! section's line's end turned onto an angle, an offset section's end along
//! its leg and its leg across itself, and the section edited there.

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

fn near2(a: [f64; 2], b: [f64; 2]) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn point(value: &Value) -> [f64; 2] {
    match (value[0].as_f64(), value[1].as_f64()) {
        (Some(x), Some(y)) => [x, y],
        _ => panic!("not a point: {value}"),
    }
}

fn plus(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] + b[0], a[1] + b[1]]
}

fn minus(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

/// Whether `v` lies on a grid of `step` through `origin`.
fn on_step(v: f64, origin: f64, step: f64) -> bool {
    let k = (v - origin) / step;
    (k - k.round()).abs() < 1e-6
}

fn on_grid(p: [f64; 2], origin: [f64; 2], step: f64) -> bool {
    on_step(p[0], origin[0], step) && on_step(p[1], origin[1], step)
}

/// A block 40 x 30 x 20 from the origin and an A3 drawing with its front
/// view at 1:1 with its middle at [101.3, 122.2]: its place (the block's
/// corner at the origin) off the sheet's grid.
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
    // A section cuts the block (the mock kernel's cut), so that it draws.
    doc.kernel().cuts_sections.set(true);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [101.3, 122.2], "scale": "1:1"}),
    );
    doc
}

fn grid_on(doc: &mut Document<MockKernel>, step: f64) {
    command(
        doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "grid": step, "snap_grid": true}),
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

/// A group of the first sheet by its class.
fn group(doc: &Document<MockKernel>, class: &str) -> Value {
    let groups =
        query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["groups"].clone();
    groups
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["class"] == class)
        .cloned()
        .unwrap_or_else(|| panic!("no {class}: {groups}"))
}

/// The first item of a kind (`line`, `arc`) that annotation `id` draws.
fn drawn_item(doc: &Document<MockKernel>, id: u64, kind: &str) -> Value {
    let groups =
        query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["groups"].clone();
    groups
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["id"] == format!("A{id}").as_str())
        .flat_map(|g| g["items"].as_array().unwrap())
        .find_map(|i| i.get(kind).cloned())
        .unwrap_or_else(|| panic!("annotation {id} draws no {kind}: {groups}"))
}

/// The texts' anchors of a group, in its order.
fn texts_at(group: &Value) -> Vec<[f64; 2]> {
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i.get("text").is_some())
        .map(|i| point(&i["at"]))
        .collect()
}

/// The texts' anchors of every group of a class on the first sheet.
fn all_texts(doc: &Document<MockKernel>, class: &str) -> Vec<[f64; 2]> {
    let groups =
        query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["groups"].clone();
    groups
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == class)
        .flat_map(texts_at)
        .collect()
}

/// `drawing_snap` of a sheet point: `extra` adds `view` or `along`.
fn snap_point(doc: &Document<MockKernel>, at: [f64; 2], extra: Value, free: bool) -> Value {
    let mut point = json!({"drawing": "D1", "at": at});
    if let Some(fields) = extra.as_object() {
        for (k, v) in fields {
            point[k] = v.clone();
        }
    }
    query(
        doc,
        json!({"query": "drawing_snap", "point": point, "free": free}),
    )
}

/// Where a point lands: snapped, or as given.
fn landed(doc: &Document<MockKernel>, at: [f64; 2], extra: Value) -> [f64; 2] {
    point(&snap_point(doc, at, extra, false)["at"])
}

/// A section A-A across the front view along an upright line; its id.
fn section(doc: &mut Document<MockKernel>) -> u64 {
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[95.3, 105], [95.3, 140]], "at": [250, 120]}),
    )["view"]
        .as_u64()
        .unwrap()
}

/// A detail of the front view's upper right corner, about [120, 130] of
/// radius 5, at [330, 60]; its id.
fn detail(doc: &mut Document<MockKernel>) -> u64 {
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
               "center": [120, 130], "radius": 5, "at": [330, 60]}),
    )["view"]
        .as_u64()
        .unwrap()
}

/// The drag that puts an anchor moved by `by` on the sheet's grid, as the
/// application asks it.
fn snapped_drag(doc: &Document<MockKernel>, anchor: [f64; 2], by: [f64; 2]) -> [f64; 2] {
    minus(landed(doc, plus(anchor, by), json!({})), anchor)
}

#[test]
fn a_point_lands_on_the_sheets_grid_or_its_views() {
    let mut doc = front_view();
    let place = point(&view(&doc, 1)["place"]);
    assert!(!on_grid(place, [0.0, 0.0], 5.0), "{place:?}");

    // Off: as given.
    let answer = snap_point(&doc, [90.7, 125.3], json!({}), false);
    assert_eq!(answer, json!({"at": [90.7, 125.3], "snapped": false}));

    // On: the sheet's grid, the default step and a second one.
    grid_on(&mut doc, 5.0);
    let answer = snap_point(&doc, [90.7, 125.3], json!({}), false);
    assert_eq!(answer["snapped"], true, "{answer}");
    assert!(near(answer["grid"].as_f64().unwrap(), 5.0), "{answer}");
    assert!(near2(point(&answer["at"]), [90.0, 125.0]), "{answer}");
    // A view's grid: through its place, off the sheet's.
    let at = landed(&doc, [90.7, 125.3], json!({"view": 1}));
    assert!(on_grid(at, place, 5.0), "{at:?} {place:?}");
    assert!(!on_grid(at, [0.0, 0.0], 5.0), "{at:?}");
    // Along one axis only: a break's side.
    let at = landed(&doc, [90.7, 125.3], json!({"along": "x"}));
    assert!(near2(at, [90.0, 125.3]), "{at:?}");
    let at = landed(&doc, [90.7, 126.8], json!({"along": "y"}));
    assert!(near2(at, [90.7, 125.0]), "{at:?}");
    // Free (Shift or Alt): as given.
    let answer = snap_point(&doc, [90.7, 125.3], json!({}), true);
    assert_eq!(answer, json!({"at": [90.7, 125.3], "snapped": false}));

    grid_on(&mut doc, 10.0);
    let at = landed(&doc, [93.7, 126.3], json!({}));
    assert!(near2(at, [90.0, 130.0]), "{at:?}");
    let at = landed(&doc, [93.7, 126.3], json!({"view": 1}));
    assert!(on_grid(at, place, 10.0), "{at:?} {place:?}");

    // Refused in words.
    let why = doc
        .query(
            &json!({"query": "drawing_snap", "point": {"drawing": "D1", "at": [1, 1], "view": 9}})
                .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(why.contains("has no view 9"), "{why}");
    let why = doc
        .query(
            &json!({"query": "drawing_snap", "point": {"drawing": "D1", "at": [1, 1]},
                    "command": {"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [1, 1]}})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(why.contains("not both"), "{why}");
}

#[test]
fn line_and_arc_clicks_take_their_views_grid_or_the_sheets() {
    let mut doc = front_view();
    grid_on(&mut doc, 5.0);
    let place = point(&view(&doc, 1)["place"]);
    // In the View Clicked: on the view's grid, so that the line keeps its
    // place on it when the view moves.
    let a = landed(&doc, [87.9, 118.1], json!({"view": 1}));
    let b = landed(&doc, [104.2, 126.6], json!({"view": 1}));
    let line = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": [a, b]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let ends = drawn_item(&doc, line, "line");
    assert!(
        near2(point(&ends[0]), a) && near2(point(&ends[1]), b),
        "{ends}"
    );
    // On the Sheet: the sheet's; an arc's center, start and end target.
    let c = landed(&doc, [40.8, 80.3], json!({}));
    let s = landed(&doc, [51.2, 79.6], json!({}));
    let e = landed(&doc, [39.1, 91.3], json!({}));
    assert!(near2(c, [40.0, 80.0]) && near2(s, [50.0, 80.0]) && near2(e, [40.0, 90.0]));
    let arc = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "arc",
               "points": [c, s, e]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let drawn_arc = drawn_item(&doc, arc, "arc");
    assert!(near2(point(&drawn_arc["center"]), c), "{drawn_arc}");
    assert!(
        near(drawn_arc["radius"].as_f64().unwrap(), 10.0),
        "{drawn_arc}"
    );
    // The view dragged onto the sheet's grid by whole steps: its line
    // keeps its place on the view's grid.
    let drag =
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [21.0, -9.0]});
    let moved = query(
        &doc,
        json!({"query": "drawing_snap", "command": drag, "free": false}),
    )["move"]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": moved}),
    );
    let new_place = point(&view(&doc, 1)["place"]);
    let shift = minus(new_place, place);
    let again = landed(&doc, plus(a, shift), json!({"view": 1}));
    assert!(near2(again, plus(a, shift)), "{again:?} {a:?} {shift:?}");
    assert!(on_grid(again, new_place, 5.0));
    assert!(!near2(shift, [0.0, 0.0]), "the view has moved");
    let ends = drawn_item(&doc, line, "line");
    assert!(
        near2(point(&ends[0]), plus(a, shift)) && near2(point(&ends[1]), plus(b, shift)),
        "{ends}"
    );
    // The arc on the sheet stays.
    assert_eq!(drawn_item(&doc, arc, "arc"), drawn_arc);
}

#[test]
fn a_breaks_sides_land_on_the_sheets_grid_along_its_direction() {
    for (direction, along, k) in [("horizontal", "x", 0), ("vertical", "y", 1)] {
        let mut doc = front_view();
        grid_on(&mut doc, 5.0);
        let (first, second) = if k == 0 {
            ([90.7, 125.3], [101.8, 118.4])
        } else {
            ([92.6, 114.1], [105.3, 128.9])
        };
        let from = landed(&doc, first, json!({"along": along}));
        let to = landed(&doc, second, json!({"along": along}));
        // The other coordinate as clicked.
        assert!(near(from[1 - k], first[1 - k]) && near(to[1 - k], second[1 - k]));
        assert!(on_step(from[k], 0.0, 5.0) && on_step(to[k], 0.0, 5.0));
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
                   "add_break": {"direction": direction, "from": from, "to": to}}),
        );
        let breaks = view(&doc, 1)["breaks"].clone();
        let band = breaks[0]["to"].as_f64().unwrap() - breaks[0]["from"].as_f64().unwrap();
        assert!(near(band, (to[k] - from[k]).abs()), "{breaks}");
        assert!(on_step(band, 0.0, 5.0), "{breaks}");

        // Two sides that land on one place are no band: the application
        // keeps the second click waiting for another place.
        let mut doc = front_view();
        grid_on(&mut doc, 5.0);
        let a = landed(&doc, first, json!({"along": along}));
        let mut near_first = first;
        near_first[k] += 0.9;
        let b = landed(&doc, near_first, json!({"along": along}));
        assert!(near(a[k], b[k]), "{a:?} {b:?}");
        let why = refused(
            &mut doc,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
                   "add_break": {"direction": direction, "from": a, "to": b}}),
        );
        assert!(why.contains("from one place to another"), "{why}");
    }
}

#[test]
fn a_details_circle_takes_its_snapped_middle_and_edge() {
    for step in [5.0, 10.0] {
        let mut doc = front_view();
        grid_on(&mut doc, step);
        let center = landed(&doc, [121.4, 131.1], json!({}));
        // One step to the right of the middle's grid point, well inside its
        // cell for both steps (125.6 and 130.6).
        let edge = landed(&doc, [120.0 + step + 0.6, 131.7], json!({}));
        assert!(on_grid(center, [0.0, 0.0], step) && on_grid(edge, [0.0, 0.0], step));
        let radius = (edge[0] - center[0]).hypot(edge[1] - center[1]);
        assert!(near(radius, step), "{center:?} {edge:?}");
        // An edge that lands on the middle: no circle, the application
        // asks for another click.
        let on_middle = landed(&doc, [center[0] + 0.8, center[1] - 0.6], json!({}));
        assert!(near2(on_middle, center));
        let id = command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
                   "center": center, "radius": radius, "at": [331.7, 62.4], "on_grid": true}),
        )["view"]
            .as_u64()
            .unwrap();
        let circle = group(&doc, "detail-circle");
        let arc = circle["items"]
            .as_array()
            .unwrap()
            .iter()
            .find_map(|i| i.get("arc"))
            .cloned()
            .unwrap_or_else(|| panic!("no circle: {circle}"));
        assert!(near2(point(&arc["center"]), center), "{arc}");
        assert!(near(arc["radius"].as_f64().unwrap(), radius), "{arc}");
        // The enlarged view placed on the grid by its own snap.
        let place = point(&view(&doc, id)["place"]);
        assert!(on_grid(place, [0.0, 0.0], step), "{place:?}");
    }
}

#[test]
fn a_dragged_label_lands_its_anchor_on_the_sheets_grid() {
    let mut doc = front_view();
    let cut = section(&mut doc);
    let enlarged = detail(&mut doc);
    for step in [5.0, 10.0] {
        grid_on(&mut doc, step);
        for id in [cut, enlarged] {
            let anchor = point(&view(&doc, id)["label_at"]);
            // The label's text stands at its anchor.
            let labels = all_texts(&doc, "view-label");
            assert!(
                labels.iter().any(|t| near2(*t, anchor)),
                "{anchor:?} {labels:?}"
            );
            let by = snapped_drag(&doc, anchor, [7.4, -3.3]);
            command(
                &mut doc,
                json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "label_move": by}),
            );
            let now = point(&view(&doc, id)["label_at"]);
            assert!(near2(now, plus(anchor, by)), "{now:?} {anchor:?} {by:?}");
            assert!(on_grid(now, [0.0, 0.0], step), "{now:?}");
        }
    }
    // Off: dragged as dropped.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "snap_grid": false}),
    );
    let anchor = point(&view(&doc, cut)["label_at"]);
    let by = snapped_drag(&doc, anchor, [1.3, 0.4]);
    assert!(near2(by, [1.3, 0.4]), "{by:?}");
}

#[test]
fn each_letter_lands_on_the_sheets_grid_on_its_own() {
    let mut doc = front_view();
    let cut = section(&mut doc);
    grid_on(&mut doc, 5.0);
    let letters = view(&doc, cut)["letter_at"].clone();
    let [first, second] = [point(&letters[0]), point(&letters[1])];
    // As the cutting line draws them.
    let drawn = texts_at(&group(&doc, "section-line"));
    assert!(
        near2(drawn[0], first) && near2(drawn[1], second),
        "{drawn:?}"
    );
    let by = snapped_drag(&doc, first, [-6.2, 4.1]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": cut,
               "letter_move": {"end": 0, "by": by}}),
    );
    let letters = view(&doc, cut)["letter_at"].clone();
    assert!(on_grid(point(&letters[0]), [0.0, 0.0], 5.0), "{letters}");
    assert!(near2(point(&letters[1]), second), "{letters}");
    let by = snapped_drag(&doc, second, [3.3, -2.2]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": cut,
               "letter_move": {"end": 1, "by": by}}),
    );
    let letters = view(&doc, cut)["letter_at"].clone();
    assert!(on_grid(point(&letters[1]), [0.0, 0.0], 5.0), "{letters}");
}

#[test]
fn a_details_letter_is_dragged_and_put_back_on_its_own() {
    let mut doc = front_view();
    let id = detail(&mut doc);
    let entry = view(&doc, id);
    // One letter, up and right of its circle, its box about it.
    let letters = entry["letter_at"].as_array().unwrap().clone();
    assert_eq!(letters.len(), 1, "{entry}");
    let home = point(&letters[0]);
    let boxes = entry["letter_boxes"].as_array().unwrap().clone();
    assert_eq!(boxes.len(), 1, "{entry}");
    let [lo, hi] = [point(&boxes[0][0]), point(&boxes[0][1])];
    assert!(near2(lo, home) && hi[0] > lo[0] && hi[1] > lo[1], "{entry}");
    let drawn = texts_at(&group(&doc, "detail-circle"));
    assert!(near2(drawn[0], home), "{drawn:?} {home:?}");

    // Off: dragged as dropped, the circle staying.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "letter_move": {"end": 0, "by": [4.2, -1.3]}}),
    );
    let undo = query(&doc, json!({"query": "document"}))["undo"].clone();
    assert_eq!(undo, format!("Move a letter of view {id} of Drawing1"));
    let entry = view(&doc, id);
    assert!(
        near2(point(&entry["letter_at"][0]), plus(home, [4.2, -1.3])),
        "{entry}"
    );
    assert_eq!(entry["letter_offsets"], json!([[4.2, -1.3], [0.0, 0.0]]));
    let drawn = texts_at(&group(&doc, "detail-circle"));
    assert!(near2(drawn[0], plus(home, [4.2, -1.3])), "{drawn:?}");

    // On: its anchor on the sheet's grid.
    grid_on(&mut doc, 5.0);
    let anchor = point(&view(&doc, id)["letter_at"][0]);
    let by = snapped_drag(&doc, anchor, [6.3, 3.7]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "letter_move": {"end": 0, "by": by}}),
    );
    let now = point(&view(&doc, id)["letter_at"][0]);
    assert!(on_grid(now, [0.0, 0.0], 5.0), "{now:?}");

    // The circle moved: the letter follows it.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "center": [125, 130]}),
    );
    let followed = point(&view(&doc, id)["letter_at"][0]);
    assert!(
        near2(followed, plus(now, [5.0, 0.0])),
        "{followed:?} {now:?}"
    );
    command(&mut doc, json!({"cmd": "undo"}));

    // Saved and opened again: where it was.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert!(near2(point(&view(&loaded, id)["letter_at"][0]), now));

    // Reset Label Position: back beside its circle.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "letter_reset": 0}),
    );
    let undo = query(&doc, json!({"query": "document"}))["undo"].clone();
    assert_eq!(undo, format!("Reset a letter of view {id} of Drawing1"));
    let entry = view(&doc, id);
    assert!(near2(point(&entry["letter_at"][0]), home), "{entry}");
    assert!(
        entry["letter_offsets"].is_null()
            || entry["letter_offsets"] == json!([[0.0, 0.0], [0.0, 0.0]])
    );

    // A detail has one letter; a base view none.
    let why = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "letter_move": {"end": 1, "by": [1, 1]}}),
    );
    assert!(why.contains("one letter"), "{why}");
    let why = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "letter_reset": 0}),
    );
    assert!(
        why.contains("only a section, a detail or an auxiliary view"),
        "{why}"
    );
}

/// Whether a section's line's corners in the `drawing` query are these.
fn same_corners(value: &Value, corners: &[[f64; 2]]) -> bool {
    let got: Vec<[f64; 2]> = value.as_array().unwrap().iter().map(point).collect();
    got.len() == corners.len() && got.iter().zip(corners).all(|(a, b)| near2(*a, *b))
}

#[test]
fn a_point_slides_along_a_direction_to_the_grids_line() {
    let mut doc = front_view();
    // Off: as given.
    let answer = snap_point(&doc, [95.3, 137.4], json!({"slide": [0, 1]}), false);
    assert_eq!(answer, json!({"at": [95.3, 137.4], "snapped": false}));

    grid_on(&mut doc, 5.0);
    // Along the sheet's y and x: the other coordinate stays.
    let answer = snap_point(&doc, [95.3, 137.4], json!({"slide": [0, 1]}), false);
    assert_eq!(answer["snapped"], true, "{answer}");
    assert!(near(answer["grid"].as_f64().unwrap(), 5.0), "{answer}");
    assert!(near2(point(&answer["at"]), [95.3, 135.0]), "{answer}");
    let at = landed(&doc, [103.9, 117.3], json!({"slide": [-2, 0]}));
    assert!(near2(at, [105.0, 117.3]), "{at:?}");
    // On a diagonal through a grid point: the next grid point on it.
    let at = landed(&doc, [113.6, 123.6], json!({"slide": [1, 1]}));
    assert!(near2(at, [115.0, 125.0]), "{at:?}");
    // Through no grid point: x on the grid, on the line still.
    let at = landed(&doc, [113.6, 122.1], json!({"slide": [1, -1]}));
    assert!(near2(at, [115.0, 120.7]), "{at:?}");
    // Steeper than a diagonal: y on the grid.
    let at = landed(&doc, [100.0, 121.0], json!({"slide": [1, 2]}));
    assert!(near2(at, [99.5, 120.0]), "{at:?}");
    // Free (Shift or Alt): as given.
    let answer = snap_point(&doc, [95.3, 137.4], json!({"slide": [0, 1]}), true);
    assert_eq!(answer, json!({"at": [95.3, 137.4], "snapped": false}));

    // Refused in words.
    for (extra, words) in [
        (json!({"slide": [1, 0], "along": "x"}), "not both"),
        (json!({"slide": [0, 0]}), "has a length"),
    ] {
        let mut wrong = json!({"drawing": "D1", "at": [1, 1]});
        for (k, v) in extra.as_object().unwrap() {
            wrong[k] = v.clone();
        }
        let why = doc
            .query(&json!({"query": "drawing_snap", "point": wrong}).to_string())
            .unwrap_err()
            .to_string();
        assert!(why.contains(words), "{why}");
    }
}

#[test]
fn a_sections_line_is_edited_where_the_grid_puts_its_end_and_its_leg() {
    let mut doc = front_view();
    grid_on(&mut doc, 5.0);
    // A straight section off the grid: its end dragged stays upright and
    // lands on the grid's line across it.
    let straight = section(&mut doc);
    let end = landed(&doc, [95.3, 133.8], json!({"slide": [0, 28.8]}));
    assert!(near2(end, [95.3, 135.0]), "{end:?}");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": straight,
               "line": [[95.3, 105], end]}),
    );
    let corners = view(&doc, straight)["cut_line"]["corners"].clone();
    assert!(
        same_corners(&corners, &[[95.3, 105.0], [95.3, 135.0]]),
        "{corners}"
    );

    // An offset section: its last end along its leg, that leg across
    // itself, the jog following.
    let path = [
        [82.3, 118.4],
        [101.6, 118.4],
        [101.6, 127.2],
        [119.4, 127.2],
    ];
    let offset = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "path": path, "cut": "offset", "at": [101.3, 220]}),
    )["view"]
        .as_u64()
        .unwrap();
    let end = landed(&doc, [116.2, 127.2], json!({"slide": [1, 0]}));
    assert!(near2(end, [115.0, 127.2]), "{end:?}");
    let middle = landed(
        &doc,
        [(101.6 + 115.0) / 2.0, 124.1],
        json!({"slide": [0, 1]}),
    );
    assert!(near2(middle, [108.3, 125.0]), "{middle:?}");
    let moved = [path[0], path[1], [101.6, middle[1]], [end[0], middle[1]]];
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": offset, "path": moved}),
    );
    let corners = view(&doc, offset)["cut_line"]["corners"].clone();
    assert!(same_corners(&corners, &moved), "{corners}");
}
