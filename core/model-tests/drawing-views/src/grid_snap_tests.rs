// SPDX-License-Identifier: MIT
//! Snap to Grid (mitcad#4137) on the mock kernel: a drawing keeps its grid
//! step and its Snap to Grid switch (`edit_drawing`) and saves them; while
//! it is on, the `drawing_snap` query puts a dragged view's place on the
//! sheet's grid (an aligned view's along its parent only), a new view
//! placed `on_grid` likewise, an annotation's place on its view's grid
//! (through the view's place, so that it keeps it when the view moves), a
//! text on the sheet's, a new linear dimension placed `on_grid` with its
//! text on its view's grid nearest the middle between its extension lines
//! (mitcad#4276); free (the application's Alt), and while it is off,
//! everything goes where it is given, a dimension to the spacing of the
//! one before as without a grid.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const STEP: f64 = 5.0;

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

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

fn point(value: &Value) -> [f64; 2] {
    [number(&value[0]), number(&value[1])]
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Whether `v` lies on a grid of [`STEP`] through `origin`.
fn on_step(v: f64, origin: f64) -> bool {
    let k = (v - origin) / STEP;
    (k - k.round()).abs() < 1e-6
}

fn on_grid(p: [f64; 2], origin: [f64; 2]) -> bool {
    on_step(p[0], origin[0]) && on_step(p[1], origin[1])
}

fn drawing(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))
}

fn view_place(doc: &Document<MockKernel>, id: u64) -> [f64; 2] {
    let views = drawing(doc)["sheets"][0]["views"].clone();
    let view = views
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .unwrap_or_else(|| panic!("no view {id}: {views}"))
        .clone();
    point(&view["place"])
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    let annotations = drawing(doc)["sheets"][0]["annotations"].clone();
    annotations
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .unwrap_or_else(|| panic!("no annotation {id}: {annotations}"))
        .clone()
}

fn snap(doc: &Document<MockKernel>, command: &Value, free: bool) -> Value {
    query(
        doc,
        json!({"query": "drawing_snap", "command": command, "free": free}),
    )
}

/// A 40 x 20 front of a block at 1:1 (the kernel listing its left and
/// right upright sides) on an A3 drawing, its middle at (101.3, 122.2):
/// its place off the grid. Returns the edges' names.
fn front_view() -> (Document<MockKernel>, Vec<String>) {
    front_view_with(40.0)
}

/// [`front_view`] with its listed right upright at `right` (mm) instead of
/// 40: a dimension across the uprights has its middle where `right`
/// puts it.
fn front_view_with(right: f64) -> (Document<MockKernel>, Vec<String>) {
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
    assert!(names.len() >= 2, "{names:?}");
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(
            names[0].clone(),
            CurveGeometry::Line {
                start: [0.0, 0.0, 0.0],
                end: [0.0, 0.0, 20.0],
            },
        );
        curves.insert(
            names[1].clone(),
            CurveGeometry::Line {
                start: [right, 0.0, 0.0],
                end: [right, 0.0, 20.0],
            },
        );
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [101.3, 122.2], "scale": "1:1"}),
    );
    (doc, names)
}

fn grid_on(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "grid": STEP, "snap_grid": true}),
    );
}

#[test]
fn the_grid_and_its_switch_are_kept_and_saved_with_the_drawing() {
    let (mut doc, _) = front_view();
    // Off, 5 mm, by default.
    let answer = drawing(&doc);
    assert_eq!(answer["snap_grid"], false, "{answer}");
    assert!(near(number(&answer["grid"]), 5.0), "{answer}");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "grid": 10, "snap_grid": true}),
    );
    let answer = drawing(&doc);
    assert_eq!(answer["snap_grid"], true, "{answer}");
    assert!(near(number(&answer["grid"]), 10.0), "{answer}");
    // A step of nothing, or past 100 mm, is refused.
    for wrong in [json!(0), json!(-5), json!(1000)] {
        let refused = doc
            .command(&json!({"cmd": "edit_drawing", "drawing": "D1", "grid": wrong}).to_string());
        assert!(refused.is_err(), "{wrong}: {refused:?}");
    }
    // Saved with the design and read back.
    let saved = doc.to_json();
    let opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    let answer = drawing(&opened);
    assert_eq!(answer["snap_grid"], true, "{answer}");
    assert!(near(number(&answer["grid"]), 10.0), "{answer}");
    // Undone, back to the default.
    command(&mut doc, json!({"cmd": "undo"}));
    let answer = drawing(&doc);
    assert_eq!(answer["snap_grid"], false, "{answer}");
}

#[test]
fn a_dragged_view_lands_its_place_on_the_sheets_grid() {
    let (mut doc, _) = front_view();
    let drag =
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [13.1, -7.4]});
    // Off: as dragged.
    let answer = snap(&doc, &drag, false);
    assert_eq!(answer, json!({"move": [13.1, -7.4], "snapped": false}));
    grid_on(&mut doc);
    let place = view_place(&doc, 1);
    let answer = snap(&doc, &drag, false);
    assert_eq!(answer["snapped"], true, "{answer}");
    assert!(near(number(&answer["grid"]), STEP), "{answer}");
    let to = point(&answer["move"]);
    // Near where it was dropped, its place on a 5 mm point.
    assert!((to[0] - 13.1).abs() <= STEP / 2.0 && (to[1] + 7.4).abs() <= STEP / 2.0);
    assert!(
        on_grid([place[0] + to[0], place[1] + to[1]], [0.0, 0.0]),
        "{place:?} {answer}"
    );
    // Free (Alt): as dragged.
    let free = snap(&doc, &drag, true);
    assert_eq!(free, json!({"move": [13.1, -7.4], "snapped": false}));
    // The command moves it where the answer said.
    let mut moved = drag.clone();
    moved["move"] = answer["move"].clone();
    command(&mut doc, moved);
    assert!(on_grid(view_place(&doc, 1), [0.0, 0.0]));
    // A view that is not there.
    let wrong = doc.query(
        &json!({"query": "drawing_snap",
                "command": {"cmd": "edit_drawing_view", "drawing": "D1", "view": 9, "move": [1, 1]}})
        .to_string(),
    );
    assert!(wrong.is_err(), "{wrong:?}");
}

#[test]
fn a_projected_view_snaps_along_its_parent_only() {
    let (mut doc, _) = front_view();
    grid_on(&mut doc);
    let projected = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "right"}),
    )["view"]
        .as_u64()
        .unwrap();
    let before = view_place(&doc, projected);
    let drag = json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": projected,
                      "move": [8.2, 6.3]});
    let answer = snap(&doc, &drag, false);
    assert_eq!(answer["snapped"], true, "{answer}");
    let to = point(&answer["move"]);
    // Across its parent as dragged (the model keeps it in line), along
    // its parent onto the grid.
    assert!(near(to[1], 6.3), "{answer}");
    assert!(on_step(before[0] + to[0], 0.0), "{before:?} {answer}");
    let mut moved = drag.clone();
    moved["move"] = answer["move"].clone();
    command(&mut doc, moved);
    let after = view_place(&doc, projected);
    assert!(on_step(after[0], 0.0), "{after:?}");
    // Still in line with its parent, which stayed.
    assert!(near(after[1], before[1]), "{after:?} {before:?}");
}

#[test]
fn a_new_view_placed_on_the_grid_takes_a_grid_point() {
    let (mut doc, _) = front_view();
    grid_on(&mut doc);
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [251.3, 82.9], "scale": "1:1", "on_grid": true}),
    )["view"]
        .as_u64()
        .unwrap();
    let place = view_place(&doc, added);
    assert!(on_grid(place, [0.0, 0.0]), "{place:?}");
    // Its projected view beside it: its place along its parent on the
    // grid (across it, in line with its parent).
    let projected = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": added,
               "at": [331.7, 83.4], "on_grid": true}),
    )["view"]
        .as_u64()
        .unwrap();
    let side = view_place(&doc, projected);
    assert!(on_step(side[0], 0.0), "{side:?}");
}

#[test]
fn annotations_land_on_their_views_grid_and_keep_it_when_the_view_moves() {
    let (mut doc, names) = front_view();
    grid_on(&mut doc);
    let place = view_place(&doc, 1);
    assert!(!on_grid(place, [0.0, 0.0]), "{place:?}");

    // A horizontal dimension clicked below the view: its line on the
    // view's grid (through the view's place, not the sheet's origin).
    let add = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
                     "picks": [{"body": "F2.b0", "edge": names[0]}, {"body": "F2.b0", "edge": names[1]}],
                     "at": [93.7, 88.8]});
    let answer = snap(&doc, &add, false);
    assert_eq!(answer["snapped"], true, "{answer}");
    assert!(near(number(&answer["grid"]), STEP), "{answer}");
    let at = point(&answer["at"]);
    assert!(on_grid(at, place), "{place:?} {answer}");
    assert!(answer.get("spacing").is_none(), "{answer}");
    // Free (Alt): where it is clicked.
    let free = snap(&doc, &add, true);
    assert_eq!(free["snapped"], false, "{free}");
    assert_eq!(free["at"], json!([93.7, 88.8]), "{free}");
    let mut placed = add.clone();
    placed["at"] = answer["at"].clone();
    let dimension = command(&mut doc, placed)["annotation"].as_u64().unwrap();
    // Its line stays: a drag of nothing leaves it across.
    let still = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": dimension,
                       "move": [0, 0]});
    let answer = snap(&doc, &still, false);
    assert!(near(number(&answer["move"][1]), 0.0), "{answer}");
    // Its text dragged along its line lands on a grid point: a drag of
    // nothing then leaves it where it is.
    let along = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": dimension,
                       "move": [3.4, 0.6]});
    let answer = snap(&doc, &along, false);
    assert_eq!(answer["snapped"], true, "{answer}");
    let mut moved = along.clone();
    moved["move"] = answer["move"].clone();
    command(&mut doc, moved);
    let answer = snap(&doc, &still, false);
    assert!(
        near(number(&answer["move"][0]), 0.0) && near(number(&answer["move"][1]), 0.0),
        "{answer}"
    );

    // A note on a leader, clicked left of the view: its text on the grid.
    let add = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "note",
                     "picks": [{"body": "F2.b0", "edge": names[0]}], "text": "A",
                     "at": [41.2, 96.1]});
    let answer = snap(&doc, &add, false);
    assert_eq!(answer["snapped"], true, "{answer}");
    assert!(on_grid(point(&answer["at"]), place), "{answer}");
    let mut placed = add.clone();
    placed["at"] = answer["at"].clone();
    let note = command(&mut doc, placed)["annotation"].as_u64().unwrap();
    let still_note = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": note,
                            "move": [0, 0]});
    let answer = snap(&doc, &still_note, false);
    assert!(
        near(number(&answer["move"][0]), 0.0) && near(number(&answer["move"][1]), 0.0),
        "{answer}"
    );
    let line_offset = number(&annotation(&doc, dimension)["line_offset"]);
    let text_offset = annotation(&doc, note)["text_offset"].clone();

    // The view dragged onto the sheet's grid: its annotations move with
    // it and stay on its grid, which is now the sheet's.
    let drag =
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [21.0, -9.0]});
    let mut moved = drag.clone();
    moved["move"] = snap(&doc, &drag, false)["move"].clone();
    command(&mut doc, moved);
    let place = view_place(&doc, 1);
    assert!(on_grid(place, [0.0, 0.0]), "{place:?}");
    assert!(near(
        number(&annotation(&doc, dimension)["line_offset"]),
        line_offset
    ));
    assert_eq!(annotation(&doc, note)["text_offset"], text_offset);
    for still in [still, still_note] {
        let answer = snap(&doc, &still, false);
        assert!(
            near(number(&answer["move"][0]), 0.0) && near(number(&answer["move"][1]), 0.0),
            "{answer}"
        );
    }

    // Off: a note's place as clicked again, as without a grid.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "snap_grid": false}),
    );
    let answer = snap(&doc, &add, false);
    assert_eq!(answer, json!({"at": [41.2, 96.1], "snapped": false}));
}

/// The `text_offset` along a linear dimension's line (its first value),
/// null when its text is in the middle.
fn text_along(value: &Value) -> Option<f64> {
    value["text_offset"].as_array().map(|t| number(&t[0]))
}

#[test]
fn a_new_linear_dimensions_text_lands_on_its_views_grid_nearest_its_middle() {
    // Uprights 27 mm apart: their middle is off the view's 5 mm grid
    // whichever point of the view its place is.
    let (mut doc, names) = front_view_with(27.0);
    grid_on(&mut doc);
    let place = view_place(&doc, 1);
    let add = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
                     "picks": [{"body": "F2.b0", "edge": names[0]}, {"body": "F2.b0", "edge": names[1]}],
                     "at": [93.7, 88.8]});
    let answer = snap(&doc, &add, false);
    assert_eq!(answer["snapped"], true, "{answer}");
    let at = point(&answer["at"]);
    assert!(on_grid(at, place), "{place:?} {answer}");
    // Its text on the grid point of its line nearest the middle between
    // its extension lines, not in the middle.
    let (a, b) = (point(&answer["ends"][0]), point(&answer["ends"][1]));
    let middle = (a[0] + b[0]) / 2.0;
    assert!(!on_step(middle, place[0]), "{middle} {place:?}");
    let text = point(&answer["text_at"]);
    assert!(on_grid(text, place), "{place:?} {answer}");
    assert!(near(text[1], at[1]), "{answer}");
    assert!(
        (text[0] - middle).abs() <= STEP / 2.0 + 1e-9,
        "{middle} {answer}"
    );
    let along = text_along(&answer).unwrap_or_else(|| panic!("{answer}"));
    assert!(near(along.abs(), (text[0] - middle).abs()), "{answer}");

    // Placed with on_grid, as the application places it: line and text
    // where the answer said.
    let mut placed = add.clone();
    placed["at"] = answer["at"].clone();
    placed["on_grid"] = json!(true);
    let dimension = command(&mut doc, placed)["annotation"].as_u64().unwrap();
    let made = annotation(&doc, dimension);
    assert!(
        near(text_along(&made).unwrap_or(0.0), along),
        "{made} {answer}"
    );
    // A drag of nothing leaves its line and its text where they are: both
    // on the grid already.
    let still = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": dimension,
                       "move": [0, 0]});
    let moved = snap(&doc, &still, false);
    assert!(
        near(number(&moved["move"][0]), 0.0) && near(number(&moved["move"][1]), 0.0),
        "{moved}"
    );

    // on_grid with the click off the grid: the command puts its line and
    // text on the grid itself.
    let mut raw = add.clone();
    raw["on_grid"] = json!(true);
    let own = command(&mut doc, raw)["annotation"].as_u64().unwrap();
    let own = annotation(&doc, own);
    assert!(
        near(number(&own["line_offset"]), number(&made["line_offset"])),
        "{own} {made}"
    );
    assert!(near(text_along(&own).unwrap_or(0.0), along), "{own}");

    // Placed freely (Alt): without on_grid, its text in the middle.
    let mut free = add.clone();
    free["at"] = answer["at"].clone();
    let free = command(&mut doc, free)["annotation"].as_u64().unwrap();
    let free = annotation(&doc, free);
    assert_eq!(text_along(&free), None, "{free}");

    // Snap to Grid off: on_grid changes nothing, its text in the middle.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "snap_grid": false}),
    );
    let answer = snap(&doc, &add, false);
    assert!(answer.get("text_at").is_none(), "{answer}");
    let mut off = add.clone();
    off["on_grid"] = json!(true);
    let off = command(&mut doc, off)["annotation"].as_u64().unwrap();
    let off = annotation(&doc, off);
    assert_eq!(text_along(&off), None, "{off}");
}

#[test]
fn center_dimension_text_keeps_a_linear_dimensions_text_in_the_middle() {
    let (mut doc, names) = front_view_with(27.0);
    grid_on(&mut doc);
    let place = view_place(&doc, 1);
    let pick = |edge: usize| json!({"body": "F2.b0", "edge": names[edge]});
    let add = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
                     "picks": [pick(0), pick(1)], "at": [93.7, 88.8], "on_grid": true});
    // Off, the default: its text on the grid, off the middle.
    let dimension = command(&mut doc, add.clone())["annotation"]
        .as_u64()
        .unwrap();
    assert_eq!(drawing(&doc)["center_dimension_text"], false);
    assert!(text_along(&annotation(&doc, dimension)).is_some());
    let edit = |more: Value| {
        let mut edit = json!({"cmd": "edit_drawing_annotation", "drawing": "D1",
                              "annotation": dimension});
        for (key, value) in more.as_object().unwrap() {
            edit[key] = value.clone();
        }
        edit
    };
    // `on_grid` changes nothing of a drag while it is off.
    let drag = edit(json!({"move": [2.0, -6.4]}));
    let off = snap(&doc, &drag, false);
    assert!(text_along(&off).is_some(), "{off}");

    // On: a click puts the line on a row of its view's grid, the text in
    // the middle, the preview as the command.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "center_dimension_text": true}),
    );
    assert_eq!(drawing(&doc)["center_dimension_text"], true);
    // The one there stays until it is moved.
    assert!(text_along(&annotation(&doc, dimension)).is_some());
    let answer = snap(&doc, &add, false);
    let (a, b) = (point(&answer["ends"][0]), point(&answer["ends"][1]));
    let text = point(&answer["text_at"]);
    assert!(near(text[0], (a[0] + b[0]) / 2.0), "{answer}");
    assert!(on_step(text[1], place[1]), "{place:?} {answer}");
    assert!((text[1] - 88.8).abs() <= STEP / 2.0, "{answer}");
    let mut placed = add.clone();
    placed["at"] = answer["at"].clone();
    let own = command(&mut doc, placed)["annotation"].as_u64().unwrap();
    let own = annotation(&doc, own);
    assert_eq!(text_along(&own), None, "{own}");
    assert!(
        near(number(&own["line_offset"]), number(&answer["line_offset"])),
        "{own} {answer}"
    );
    // Free (Alt): where it is clicked.
    assert_eq!(snap(&doc, &add, true)["at"], json!([93.7, 88.8]));

    // The first one's line is on the grid; `offset` from it by whole rows.
    let first = number(&annotation(&doc, dimension)["line_offset"]);
    let on_row = |offset: f64| on_step(offset, first);
    // Dragged: back in the middle, its line a row further out.
    let answer = snap(&doc, &drag, false);
    let mut moved = drag.clone();
    moved["move"] = answer["move"].clone();
    moved["on_grid"] = json!(true);
    command(&mut doc, moved);
    let made = annotation(&doc, dimension);
    assert_eq!(text_along(&made), None, "{made}");
    let offset = number(&made["line_offset"]);
    assert!(near(offset, number(&answer["line_offset"])), "{answer}");
    assert!(
        on_row(offset) && near((offset - first).abs(), STEP),
        "{made}"
    );

    // Re-attached with its line between two rows and its text aside: on
    // the nearest row, in the middle.
    let aside = edit(json!({"line_offset": offset + 1.7, "text_offset": [6.0, 0.0]}));
    command(&mut doc, aside.clone());
    command(
        &mut doc,
        edit(json!({"picks": [pick(1), pick(0)], "type": "dimension", "on_grid": true})),
    );
    let made = annotation(&doc, dimension);
    assert_eq!(text_along(&made), None, "{made}");
    assert!(near(number(&made["line_offset"]), offset), "{made}");

    // Center Text: the same, in one step.
    command(&mut doc, aside.clone());
    command(&mut doc, edit(json!({"center_text": true})));
    let made = annotation(&doc, dimension);
    assert_eq!(text_along(&made), None, "{made}");
    assert!(near(number(&made["line_offset"]), offset), "{made}");
    command(&mut doc, json!({"cmd": "undo"}));
    let back = annotation(&doc, dimension);
    assert!(near(text_along(&back).unwrap(), 6.0), "{back}");
    // With Snap to Grid off the text alone.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "snap_grid": false}),
    );
    command(&mut doc, edit(json!({"center_text": true})));
    let made = annotation(&doc, dimension);
    assert_eq!(text_along(&made), None, "{made}");
    assert!(near(number(&made["line_offset"]), offset + 1.7), "{made}");

    // Another kind has no middle between extension lines.
    let note = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "note",
               "picks": [pick(0)], "text": "A", "at": [41.2, 96.1]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let refused = doc.command(
        &json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": note,
                "center_text": true})
        .to_string(),
    );
    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn a_text_on_the_sheet_snaps_to_the_sheets_grid() {
    let (mut doc, _) = front_view();
    grid_on(&mut doc);
    let add = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "text",
                     "text": "NOTES", "at": [22.4, 31.6]});
    let answer = snap(&doc, &add, false);
    assert_eq!(
        answer,
        json!({"at": [20.0, 30.0], "snapped": true, "grid": STEP})
    );
    let free = snap(&doc, &add, true);
    assert_eq!(free, json!({"at": [22.4, 31.6], "snapped": false}));
    let mut placed = add.clone();
    placed["at"] = answer["at"].clone();
    let text = command(&mut doc, placed)["annotation"].as_u64().unwrap();
    let drag = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": text,
                      "move": [11.6, 3.2]});
    let answer = snap(&doc, &drag, false);
    assert_eq!(answer["snapped"], true, "{answer}");
    let to = point(&answer["move"]);
    assert!(near(to[0], 10.0) && near(to[1], 5.0), "{answer}");
}
