// SPDX-License-Identifier: MIT
//! A model space view turned on the sheet (mitcad#6837): the 2D drafting it
//! shows, its frame, its annotations and its drawing sketches turn
//! together about the frame's middle.
//!
//! - Turned a quarter either way, by half a turn and back: the drafting as
//!   the sheet draws it, a line drawn in the view, a drawing sketch's
//!   projected and own lines, the snaps and picks of the drafting and the
//!   frame's `VIEWPORT` are where the turn puts them; the place stays.
//! - A linked leader stays on the drafted point and an offset moves the
//!   view so that it holds.
//! - The frame resized, the window moved and the view placed by a point of
//!   a turned view.
//! - Another angle is refused in words, the view as it was.
//! - Written to DXF as a turned `VIEWPORT` and read back as the same view.
//! - A design saved with the view turned and its frame not has the frame
//!   turned when opened.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::dxf::read_file;
use mitcad_model::drafting::entity::EntityKind;
use mitcad_model::drafting::kinds::Viewport;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

type P2 = [f64; 2];

/// The view's place, the middle of its window and its scale.
const PLACE: P2 = [200.0, 150.0];
const MIDDLE: P2 = [90.0, 50.0];
const SCALE: f64 = 0.5;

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

#[track_caller]
fn point(value: &Value) -> P2 {
    match (value[0].as_f64(), value[1].as_f64()) {
        (Some(x), Some(y)) => [x, y],
        _ => panic!("no point: {value}"),
    }
}

fn at(p: P2, q: P2) -> bool {
    (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6
}

#[track_caller]
fn near(p: P2, q: P2) {
    assert!(at(p, q), "{p:?} is not {q:?}");
}

/// Where a view at `place` turned by `degrees` shows a model point.
fn shown(place: P2, degrees: i32, p: P2) -> P2 {
    let (x, y) = (SCALE * (p[0] - MIDDLE[0]), SCALE * (p[1] - MIDDLE[1]));
    let [x, y] = match degrees.rem_euclid(360) {
        0 => [x, y],
        90 => [-y, x],
        180 => [-x, -y],
        270 => [y, -x],
        _ => panic!("no quarter turn: {degrees}"),
    };
    [place[0] + x, place[1] + y]
}

/// A drawing with a drafted line from (0, 0) to (100, 0) and an arc, shown
/// 200 by 120 at 1:2 in view 1.
fn plan() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 0]},
            {"type": "ARC", "center": [40, 60], "radius": 10,
             "start_angle": 0.0, "end_angle": std::f64::consts::FRAC_PI_2}
        ]}),
    );
    let view = command(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[-10, -10], [190, 110]], "scale": SCALE, "place": PLACE}),
    );
    assert_eq!(view["view"], 1, "{view}");
    doc
}

fn turn(doc: &mut Document<MockKernel>, degrees: i32) {
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "rotation": degrees}),
    );
}

fn viewport(doc: &mut Document<MockKernel>, change: Value) -> Value {
    let mut asked = json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": 1});
    for (key, value) in change.as_object().unwrap() {
        asked[key] = value.clone();
    }
    command(doc, asked)
}

/// The view's place and turn, and its frame's `VIEWPORT`.
fn view(doc: &Document<MockKernel>, drawing: &str) -> (P2, f64, Viewport) {
    let drawing = doc.find_drawing(drawing).unwrap();
    let view = &drawing.sheets[0].views[0];
    let handle = drawing.view_frame(0, view.id).expect("the view's frame");
    match &drawing.paper(0).unwrap().get(handle).unwrap().kind {
        EntityKind::Viewport(vp) => (view.place, view.rotation, (**vp).clone()),
        other => panic!("no VIEWPORT: {other:?}"),
    }
}

/// The lines the sheet draws, those of the group `id` alone when given.
fn lines(doc: &Document<MockKernel>, id: Option<&str>) -> Vec<(P2, P2)> {
    let sheet = query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone();
    sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| id.is_none_or(|id| g["id"] == id))
        .flat_map(|g| g["items"].as_array().cloned().unwrap_or_default())
        .filter(|item| item["line"].is_array())
        .map(|item| (point(&item["line"][0]), point(&item["line"][1])))
        .collect()
}

#[track_caller]
fn has_line(lines: &[(P2, P2)], a: P2, b: P2) {
    assert!(
        lines
            .iter()
            .any(|&(p, q)| (at(p, a) && at(q, b)) || (at(p, b) && at(q, a))),
        "no line {a:?} to {b:?}: {lines:?}"
    );
}

#[test]
fn the_drafting_the_annotations_and_the_sketches_turn_together() {
    let mut doc = plan();
    // A line drawn in the view along the drafted one's right half and up.
    let (from, to) = ([50.0, 0.0], [100.0, 30.0]);
    let note = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": [shown(PLACE, 0, from), shown(PLACE, 0, to)]}),
    );
    let note = format!("A{}", note["annotation"]);
    // A sketch with the drafted line and arc, and a line of its own.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sketch", "drawing": "D1", "view": 1, "project": true}),
    );
    let own = ([10.0, 85.0], [30.0, 90.0]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1, "edits": [
            {"op": "line", "points": [shown(PLACE, 0, own.0), shown(PLACE, 0, own.1)]}]}),
    );
    let before = view(&doc, "D1");

    let turned = |doc: &Document<MockKernel>, degrees: i32| {
        let on = |p: P2| shown(PLACE, degrees, p);
        // The frame about the same middle.
        let (place, rotation, frame) = view(doc, "D1");
        assert_eq!((place, rotation), (PLACE, f64::from(degrees)));
        let across = degrees.rem_euclid(180) == 90;
        let (size, height) = if across {
            ([60.0, 100.0], 200.0)
        } else {
            ([100.0, 60.0], 120.0)
        };
        assert_eq!(frame.center, PLACE, "{degrees}");
        near([frame.width, frame.height], size);
        assert_eq!((frame.view_center, frame.twist), (MIDDLE, 0.0));
        assert!((frame.view_height - height).abs() < 1e-9, "{frame:?}");
        // What the sheet is drawn from: the tiles' map, and the lines.
        let drawn = query(
            doc,
            json!({"query": "drafting_view", "drawing": "D1", "sheet": 0, "view": 1, "pixel": 1}),
        )["viewport"]
            .clone();
        assert_eq!(drawn["rotation"].as_f64(), Some(f64::from(degrees)));
        near(point(&drawn["place"]), PLACE);
        near(point(&drawn["middle"]), MIDDLE);
        has_line(&lines(doc, None), on([0.0, 0.0]), on([100.0, 0.0]));
        // The line drawn in the view.
        has_line(&lines(doc, Some(note.as_str())), on(from), on(to));
        // The sketch: the drafted line and arc, and its own line.
        let sketch = query(
            doc,
            json!({"query": "drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1}),
        );
        assert_eq!(sketch["warnings"], json!([]), "{sketch}");
        let curves = sketch["curves"].as_array().unwrap();
        let sketched: Vec<(P2, P2)> = curves
            .iter()
            .filter(|c| c["line"].is_array())
            .map(|c| (point(&c["line"][0]), point(&c["line"][1])))
            .collect();
        assert_eq!(sketched.len(), 2, "{sketch}");
        has_line(&sketched, on([0.0, 0.0]), on([100.0, 0.0]));
        has_line(&sketched, on(own.0), on(own.1));
        let arc = curves
            .iter()
            .find(|c| c["arc"].is_object())
            .unwrap_or_else(|| panic!("no arc: {sketch}"));
        near(point(&arc["arc"]["center"]), on([40.0, 60.0]));
        // A click finds the drafting where it is drawn.
        let end = on([100.0, 0.0]);
        let snapped = query(
            doc,
            json!({"query": "drafting_viewport_snap", "drawing": "D1", "view": 1, "at": end}),
        );
        near(point(&snapped["point"]), [100.0, 0.0]);
        near(point(&snapped["at"]), end);
        let picked = query(
            doc,
            json!({"query": "drafting_viewport_curve", "drawing": "D1", "view": 1,
                   "at": on([20.0, 0.0])}),
        );
        let mark = &picked["items"][0]["line"];
        has_line(
            &[(point(&mark[0]), point(&mark[1]))],
            on([0.0, 0.0]),
            on([100.0, 0.0]),
        );
        // The arc from its start, to the right of its center, a quarter on.
        let (c, r) = ([40.0, 60.0], 10.0);
        let half = std::f64::consts::FRAC_PI_4;
        let picked = query(
            doc,
            json!({"query": "drafting_viewport_curve", "drawing": "D1", "view": 1,
                   "at": on([c[0] + r * half.cos(), c[1] + r * half.sin()])}),
        );
        let arc = &picked["items"][0]["arc"];
        let (center, radius) = (point(&arc["center"]), arc["radius"].as_f64().unwrap());
        for (angle, p) in [
            (&arc["start"], [c[0] + r, c[1]]),
            (&arc["end"], [c[0], c[1] + r]),
        ] {
            let (s, k) = angle.as_f64().unwrap().sin_cos();
            near([center[0] + radius * k, center[1] + radius * s], on(p));
        }
    };
    turned(&doc, 0);
    for degrees in [90, 180, -90, 0] {
        turn(&mut doc, degrees);
        turned(&doc, degrees);
    }
    assert_eq!(view(&doc, "D1"), before, "turned back");
    // One Undo takes the turn and the frame's back together.
    command(&mut doc, json!({"cmd": "undo"}));
    turned(&doc, -90);
}

#[test]
fn links_follow_the_turn() {
    let mut doc = plan();
    let corner = shown(PLACE, 0, [100.0, 0.0]);
    let leader = command(
        &mut doc,
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "leader",
               "first": {"view": 1, "at": corner}, "second": {"at": [10, 10]}, "text": "End"}),
    );
    let ends = |doc: &Document<MockKernel>, id: &Value| {
        let all = query(
            doc,
            json!({"query": "drawing_links", "drawing": "D1", "sheet": 0}),
        );
        let link = all["links"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["id"] == *id)
            .unwrap_or_else(|| panic!("no link {id}: {all}"));
        (point(&link["ends"][0]), point(&link["ends"][1]))
    };
    turn(&mut doc, 90);
    near(
        ends(&doc, &leader["link"]).0,
        shown(PLACE, 90, [100.0, 0.0]),
    );
    turn(&mut doc, 0);
    // An offset that holds the corner 215 mm right of a point of the sheet.
    let offset = command(
        &mut doc,
        json!({"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "offset",
               "first": {"at": [10, 20]}, "second": {"view": 1, "at": corner},
               "axis": "x", "distance": 215}),
    );
    turn(&mut doc, 90);
    let (first, second) = ends(&doc, &offset["link"]);
    assert!((second[0] - first[0] - 215.0).abs() < 1e-6, "{second:?}");
    let (place, _, frame) = view(&doc, "D1");
    near(second, shown(place, 90, [100.0, 0.0]));
    near(frame.center, place);
    near(ends(&doc, &leader["link"]).0, second);
}

#[test]
fn a_turned_view_is_resized_panned_and_placed_by_a_point() {
    let mut doc = plan();
    turn(&mut doc, 90);
    // 20 mm higher on the sheet: 40 more of the model to the right.
    let edited = viewport(&mut doc, json!({"frame": [[170, 100], [230, 220]]}));
    let window = &edited["window"];
    near(point(&window[0]), [-10.0, -10.0]);
    near(point(&window[1]), [230.0, 110.0]);
    near(point(&edited["place"]), [200.0, 160.0]);
    near(point(&edited["frame"][0]), [170.0, 100.0]);
    near(point(&edited["frame"][1]), [230.0, 220.0]);
    let on = |doc: &Document<MockKernel>, p: P2| {
        query(
            doc,
            json!({"query": "drafting_viewport_snap", "drawing": "D1", "view": 1, "at": p}),
        )
    };
    // The model stayed where it was.
    let end = shown(PLACE, 90, [100.0, 0.0]);
    near(point(&on(&doc, end)["point"]), [100.0, 0.0]);
    // The window 10 to the right: the model 5 mm down in the same frame.
    let edited = viewport(&mut doc, json!({"pan": [10, 0]}));
    near(point(&edited["frame"][1]), [230.0, 220.0]);
    let down = [end[0], end[1] - 5.0];
    near(point(&on(&doc, down)["point"]), [100.0, 0.0]);
    // Placed by the drafted line's end.
    viewport(
        &mut doc,
        json!({"anchor": {"model": [100, 0], "at": [220, 140]}}),
    );
    near(point(&on(&doc, [220.0, 140.0])["point"]), [100.0, 0.0]);
    let (place, rotation, frame) = view(&doc, "D1");
    assert_eq!(rotation, 90.0);
    near(frame.center, place);
    near([frame.width, frame.height], [60.0, 120.0]);
}

#[test]
fn another_angle_is_refused_in_words() {
    let mut doc = plan();
    turn(&mut doc, 90);
    let before = doc.to_json();
    let asked = json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "rotation": 30});
    let error = doc.command(&asked.to_string()).unwrap_err().to_string();
    assert!(error.contains("quarter turns only"), "{error}");
    assert_eq!(doc.to_json(), before);
}

/// The `VIEWPORT`s of a DXF file's one layout, its own left out.
fn written(path: &std::path::Path) -> Vec<Viewport> {
    let file = read_file(path).unwrap();
    assert!(file.defects.is_empty(), "{:?}", file.defects);
    file.drafting.papers[&file.layouts[0].key]
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Viewport(vp) if vp.id != 1 => Some((**vp).clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_dxf_file_has_the_turn_and_gives_it_back() {
    let mut doc = plan();
    turn(&mut doc, 90);
    let dir = unique_temp_dir("turned-view-6837");
    let first = dir.join("turned.dxf");
    let second = dir.join("again.dxf");
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": first.to_str().unwrap()}),
    );
    let imported = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": first.to_str().unwrap()}),
    );
    let uid = imported["drawing"].as_str().unwrap().to_owned();
    // The same view of its own, its frame the file's.
    let (_, _, frame) = view(&doc, "D1");
    let (place, rotation, read) = view(&doc, &uid);
    near(place, PLACE);
    assert_eq!(rotation, 90.0);
    assert_eq!(read.twist, 0.0);
    near(read.view_center, frame.view_center);
    near([read.width, read.height], [frame.width, frame.height]);
    let drawing = doc.find_drawing(&uid).unwrap();
    assert_eq!(drawing.sheets[0].views.len(), 1);
    let subject = drawing.sheets[0].views[0].subject.as_ref().unwrap();
    let (window, scale, _) = subject.model_space().unwrap();
    near(window.min, [-10.0, -10.0]);
    near(window.max, [190.0, 110.0]);
    assert!((scale - SCALE).abs() < 1e-9, "{scale}");
    // Written again as it was: turned a quarter, 200 of the model high, its
    // view center in the turned view's coordinates.
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": uid, "path": second.to_str().unwrap()}),
    );
    for path in [&first, &second] {
        let found = written(path);
        assert_eq!(found.len(), 1, "{found:?}");
        let vp = &found[0];
        near(vp.center, PLACE);
        near([vp.width, vp.height], [60.0, 100.0]);
        near(vp.view_center, [-MIDDLE[1], MIDDLE[0]]);
        assert!((vp.view_height - 200.0).abs() < 1e-6, "{vp:?}");
        assert!(
            (vp.twist - std::f64::consts::FRAC_PI_2).abs() < 1e-9,
            "{vp:?}"
        );
    }
}

#[test]
fn a_frame_saved_unturned_is_turned_when_opened() {
    let mut doc = plan();
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    // As a design was saved before its frames turned: the view alone.
    file["drawings"][0]["sheets"][0]["views"][0]["rotation"] = json!(90.0);
    let opened = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    turn(&mut doc, 90);
    assert_eq!(view(&opened, "D1"), view(&doc, "D1"));
}
