// SPDX-License-Identifier: MIT
//! A local section's boundary (mitcad#3589, follow-up of mitcad#3519):
//! drawn on its view as a thin line along the boundary, which is a thin
//! freehand line through the corners clicked (in gentle waves, as drawing
//! conventions draw a local section's limit), a spline through them,
//! straight, or the closed loop of lines and arcs drawn in the view. The
//! kernel is given the boundary's own sides, so that the cut follows the
//! line drawn; the mock kernel's cut face is the points along them within
//! the block's outline.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drawing::BoundarySide;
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

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2], tolerance: f64) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= tolerance
}

/// A block 40 x 30 x 20 from the origin and a drawing with its front view
/// at 1:1 at [100, 120] on an A3 sheet: the view's point (x, y) on the
/// sheet at (x + 80, y + 110), the block's front nearest the eye.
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

/// The corners clicked on the sheet: the view's x 10..30 and y 5..15.
const SQUARE: [[f64; 2]; 4] = [[90.0, 115.0], [110.0, 115.0], [110.0, 125.0], [90.0, 125.0]];
const IN_VIEW: [[f64; 2]; 4] = [[10.0, 5.0], [30.0, 5.0], [30.0, 15.0], [10.0, 15.0]];

fn on_sheet(p: [f64; 2]) -> [f64; 2] {
    [p[0] + 80.0, p[1] + 110.0]
}

fn cut(doc: &mut Document<MockKernel>, shape: &str) {
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_local_section": {"boundary": SQUARE, "depth": 10, "shape": shape}}),
    );
}

fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// The items of the view group `id` on the first sheet.
fn items(doc: &Document<MockKernel>, id: &str) -> Vec<Value> {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["groups"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter(|g| g["id"] == id)
        .flat_map(|g| g["items"].as_array().cloned().unwrap_or_default())
        .collect()
}

/// The thin polylines of a view group, each its points on the sheet.
fn thin_polylines(doc: &Document<MockKernel>, id: &str) -> Vec<Vec<[f64; 2]>> {
    items(doc, id)
        .iter()
        .filter(|item| item.get("polyline").is_some() && item["pen"] == "thin")
        .map(|item| {
            item["polyline"]
                .as_array()
                .unwrap()
                .iter()
                .map(point)
                .collect()
        })
        .collect()
}

/// The ends of the hatch lines of a view group.
fn hatch_ends(doc: &Document<MockKernel>, id: &str) -> Vec<[f64; 2]> {
    items(doc, id)
        .iter()
        .filter(|item| item.get("line").is_some() && item["pen"] == "hatch")
        .flat_map(|item| [point(&item["line"][0]), point(&item["line"][1])])
        .collect()
}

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

/// How far a point lies from the square's straight sides in the view.
fn off_square(p: [f64; 2]) -> f64 {
    (0..4)
        .map(|i| {
            let (a, b) = (IN_VIEW[i], IN_VIEW[(i + 1) % 4]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let l2 = d[0] * d[0] + d[1] * d[1];
            let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0);
            (p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1])
        })
        .fold(f64::INFINITY, f64::min)
}

/// Each side starts where the one before it ends.
fn joined(sides: &[BoundarySide]) -> bool {
    let n = sides.len();
    (0..n).all(|i| near(sides[i].end(), sides[(i + 1) % n].start(), 1e-5))
}

#[test]
fn a_straight_boundary_is_drawn_as_a_thin_line_through_its_corners() {
    let mut doc = front_view();
    assert!(thin_polylines(&doc, "view-front").is_empty());
    cut(&mut doc, "straight");
    // Kept as before: its corners, no shape or sides written.
    let local = &view(&doc, 1)["local_sections"][0];
    assert!(
        local.get("shape").is_none() && local.get("sides").is_none(),
        "{local}"
    );
    let given = last_locals(&doc);
    assert!(given[0].sides.is_empty());
    // The thin closed line through the corners on the sheet.
    let drawn = thin_polylines(&doc, "view-front");
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    let want: Vec<[f64; 2]> = SQUARE.iter().chain(&SQUARE[..1]).copied().collect();
    assert_eq!(drawn[0].len(), want.len(), "{drawn:?}");
    assert!(
        drawn[0].iter().zip(&want).all(|(a, b)| near(*a, *b, 1e-6)),
        "{drawn:?}"
    );
}

#[test]
fn a_freehand_boundary_is_a_thin_wavy_line_the_cut_follows() {
    let mut doc = front_view();
    cut(&mut doc, "freehand");
    // Kept as the corners clicked and the shape.
    let local = &view(&doc, 1)["local_sections"][0];
    assert_eq!(local["shape"], "freehand", "{local}");
    let kept: Vec<[f64; 2]> = local["boundary"]
        .as_array()
        .unwrap()
        .iter()
        .map(point)
        .collect();
    assert!(
        kept.iter().zip(&IN_VIEW).all(|(a, b)| near(*a, *b, 1e-6)),
        "{kept:?}"
    );

    // Given to the kernel as Bézier curves joined end to end through the
    // corners, off the straight sides in waves no deeper than a
    // millimetre; the points along them its boundary.
    let given = last_locals(&doc);
    assert_eq!(given.len(), 1);
    let sides = &given[0].sides;
    assert!(sides.len() > 4, "{sides:?}");
    assert!(sides.iter().all(|s| matches!(s, BoundarySide::Bezier(_))));
    assert!(joined(sides));
    for c in IN_VIEW {
        assert!(sides.iter().any(|s| near(s.start(), c, 1e-9)), "{c:?}");
    }
    let off = given[0]
        .boundary
        .iter()
        .map(|p| off_square(*p))
        .fold(0.0, f64::max);
    assert!(off > 0.05 && off < 1.0, "{off}");

    // Drawn as a thin line along those points, closed.
    let drawn = thin_polylines(&doc, "view-front");
    assert_eq!(drawn.len(), 1);
    assert_eq!(drawn[0].len(), given[0].boundary.len() + 1);
    assert!(
        drawn[0]
            .iter()
            .zip(&given[0].boundary)
            .all(|(a, b)| near(*a, on_sheet(*b), 1e-6))
    );
    assert!(near(drawn[0][0], *drawn[0].last().unwrap(), 1e-9));

    // Hatched within the wavy boundary only.
    let hatch = hatch_ends(&doc, "view-front");
    assert!(!hatch.is_empty());
    for p in &hatch {
        assert!(
            p[0] > 89.0 && p[0] < 111.0 && p[1] > 114.0 && p[1] < 126.0,
            "{p:?}"
        );
    }

    // Turned a quarter turn: the corners turn, the line with them.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "rotation": 90}),
    );
    let turned = &view(&doc, 1)["local_sections"][0];
    assert_eq!(turned["shape"], "freehand");
    assert!(
        near(point(&turned["boundary"][0]), [-5.0, 10.0], 1e-6),
        "{turned}"
    );
}

#[test]
fn a_spline_boundary_runs_smoothly_through_the_corners_and_is_reopened() {
    let mut doc = front_view();
    cut(&mut doc, "spline");
    let given = last_locals(&doc);
    let sides = &given[0].sides;
    assert_eq!(sides.len(), 4, "{sides:?}");
    assert!(joined(sides));
    for (side, corner) in sides.iter().zip(&IN_VIEW) {
        assert!(near(side.start(), *corner, 1e-9));
    }
    // Smooth through each corner: the directions in and out the same.
    for i in 0..4 {
        let (BoundarySide::Bezier(a), BoundarySide::Bezier(b)) = (&sides[i], &sides[(i + 1) % 4])
        else {
            panic!("not Bézier curves: {sides:?}");
        };
        let into = [a[3][0] - a[2][0], a[3][1] - a[2][1]];
        let out = [b[1][0] - b[0][0], b[1][1] - b[0][1]];
        let cross = into[0] * out[1] - into[1] * out[0];
        assert!(cross.abs() < 1e-9, "{i}: {into:?} {out:?}");
        assert!(into[0] * out[0] + into[1] * out[1] > 0.0, "{i}");
    }
    // Rounder than the square: its middle sides bulge out past it.
    assert!(
        given[0].boundary.iter().any(|p| p[1] < IN_VIEW[0][1] - 0.1),
        "{:?}",
        given[0].boundary
    );
    assert_eq!(thin_polylines(&doc, "view-front").len(), 1);

    // Saved with its shape, and cut the same after opening.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let stored = &file["drawings"][0]["sheets"][0]["views"][0]["local_sections"][0];
    assert_eq!(stored["shape"], "spline", "{stored}");
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(
        thin_polylines(&loaded, "view-front"),
        thin_polylines(&doc, "view-front")
    );
    assert_eq!(last_locals(&loaded)[0].sides, given[0].sides);

    // Still at least three corners.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_local_section": {"boundary": [[82, 112], [88, 112]], "depth": 5, "shape": "spline"}}),
    );
    assert!(error.contains("three corners"), "{error}");
}

/// Lines and a half circle drawn in the front view, closing a boundary
/// in the view from (14, 4) to (26, 10) with the half circle about
/// (20, 10) above it; and a line apart.
fn drawn_loop(doc: &mut Document<MockKernel>) {
    for points in [
        json!([[94, 114], [106, 114]]),
        json!([[106, 114], [106, 120]]),
        json!([[94, 120], [94, 114]]),
        json!([[84, 126], [88, 126]]),
    ] {
        command(
            doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
                   "points": points}),
        );
    }
    command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "arc",
               "points": [[100, 120], [106, 120], [94, 120]]}),
    );
}

#[test]
fn a_sketched_boundary_follows_the_lines_and_arcs_drawn_in_the_view() {
    let mut doc = front_view();
    drawn_loop(&mut doc);
    // A click near the lower line: the loop through it.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_local_section": {"sketch_at": [100, 114.5], "depth": 10}}),
    );
    let local = &view(&doc, 1)["local_sections"][0];
    assert_eq!(local["shape"], "sketched", "{local}");
    assert!(local.get("boundary").is_none(), "{local}");
    let kept = local["sides"].as_array().unwrap();
    assert_eq!(kept.len(), 4, "{local}");
    assert_eq!(
        kept.iter().filter(|s| s.get("arc").is_some()).count(),
        1,
        "{local}"
    );

    // The kernel cuts along the lines and the half circle.
    let given = last_locals(&doc);
    let sides = &given[0].sides;
    assert_eq!(sides.len(), 4);
    assert!(joined(sides));
    assert!(sides.iter().any(|s| matches!(
        s,
        BoundarySide::Arc { center, radius, .. } if near(*center, [20.0, 10.0], 1e-9) && (radius - 6.0).abs() < 1e-9
    )));
    // Hatched within it; its line drawn thin over the view.
    let hatch = hatch_ends(&doc, "view-front");
    assert!(!hatch.is_empty());
    for p in &hatch {
        assert!(
            p[0] > 94.0 - 1e-6 && p[0] < 106.0 + 1e-6 && p[1] > 114.0 - 1e-6 && p[1] < 126.0 + 1e-6,
            "{p:?}"
        );
    }
    assert_eq!(thin_polylines(&doc, "view-front").len(), 1);

    // Saved and opened again: its sides kept.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(
        thin_polylines(&loaded, "view-front"),
        thin_polylines(&doc, "view-front")
    );

    // Turned a quarter turn: the half circle's centre and angles turn.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "rotation": 90}),
    );
    let turned = view(&doc, 1)["local_sections"][0]["sides"].clone();
    let arc = turned
        .as_array()
        .unwrap()
        .iter()
        .find_map(|s| s.get("arc"))
        .cloned()
        .unwrap_or_else(|| panic!("{turned}"));
    assert!(near(point(&arc["center"]), [-10.0, 20.0], 1e-6), "{arc}");
    assert!(
        (arc["start"].as_f64().unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-9,
        "{arc}"
    );
}

#[test]
fn a_sketched_boundary_needs_a_closed_loop_drawn_where_it_is_picked() {
    let mut doc = front_view();
    drawn_loop(&mut doc);
    let local = |section: Value| json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "add_local_section": section});
    // Nothing drawn there.
    let error = refused(
        &mut doc,
        local(json!({"sketch_at": [115, 128], "depth": 10})),
    );
    assert!(error.contains("no line or arc"), "{error}");
    // The line apart closes nothing.
    let error = refused(
        &mut doc,
        local(json!({"sketch_at": [86, 126], "depth": 10})),
    );
    assert!(error.contains("do not close"), "{error}");
    // Sketched without a point; a point with corners joined.
    let error = refused(&mut doc, local(json!({"shape": "sketched", "depth": 10})));
    assert!(error.contains("picked on a line or arc"), "{error}");
    let error = refused(
        &mut doc,
        local(json!({"sketch_at": [100, 114], "shape": "freehand", "depth": 10})),
    );
    assert!(error.contains("sketched boundary only"), "{error}");
    let error = refused(
        &mut doc,
        local(json!({"sketch_at": [100, 114], "boundary": SQUARE, "depth": 10})),
    );
    assert!(error.contains("not corners"), "{error}");
    assert_eq!(view(&doc, 1)["local_sections"], json!([]));
}

/// The ids of the lines and arcs a view's first local section runs along
/// (its `sketch`).
fn linked(doc: &Document<MockKernel>) -> Vec<u64> {
    view(doc, 1)["local_sections"][0]["sketch"]
        .as_array()
        .unwrap_or_else(|| panic!("{}", view(doc, 1)))
        .iter()
        .map(|id| id.as_u64().unwrap())
        .collect()
}

/// Whether the view's first local section has a straight side from `a` to
/// `b` (view coordinates), in the `drawing` query and as the kernel cuts.
fn has_line(doc: &Document<MockKernel>, a: [f64; 2], b: [f64; 2]) -> bool {
    let listed = view(doc, 1)["local_sections"][0]["sides"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s.get("line"))
        .any(|l| near(point(&l["from"]), a, 1e-6) && near(point(&l["to"]), b, 1e-6));
    let cut = last_locals(doc)[0].sides.iter().any(|s| {
        matches!(s, BoundarySide::Line { from, to } if near(*from, a, 1e-6) && near(*to, b, 1e-6))
    });
    assert_eq!(listed, cut, "the query and the kernel's cut agree");
    listed
}

/// A sketched boundary is linked to the lines and arcs drawn in the view
/// that it runs along (mitcad#3614, follow-up of mitcad#3589): editing them
/// moves the local section, a line drawn since does not change it, one of
/// them deleted is refused while the local section is there, and
/// `local_sections` gives it again by their ids.
#[test]
fn a_sketched_boundary_follows_its_drawn_lines_when_they_are_edited() {
    let mut doc = front_view();
    drawn_loop(&mut doc);
    // The drawn items in order: the lower, the right and the left line, the
    // line apart and the half circle.
    let drawn: Vec<u64> = view(&doc, 1)["sketch"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_u64().unwrap())
        .collect();
    let &[lower, right, left, apart, arc] = drawn.as_slice() else {
        panic!("{drawn:?}");
    };
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "add_local_section": {"sketch_at": [100, 114.5], "depth": 10}}),
    );
    // Linked to the four of the loop, from the lower line clicked on.
    assert_eq!(linked(&doc), vec![lower, right, arc, left]);
    assert!(has_line(&doc, [14.0, 4.0], [26.0, 4.0]));
    let before = view(&doc, 1)["local_sections"][0]["sides"].clone();

    // The lower left corner moved to (12, 2), one line after the other:
    // after the first the lines do not close (the left line still ends at
    // (14, 4)), and the local section stays as it was.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": lower,
               "points": [[92, 112], [106, 114]]}),
    );
    assert_eq!(view(&doc, 1)["local_sections"][0]["sides"], before);
    // The left line to the corner too: they close again, and the local
    // section follows them.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": left,
               "points": [[94, 120], [92, 112]]}),
    );
    assert!(has_line(&doc, [12.0, 2.0], [26.0, 4.0]));
    assert!(has_line(&doc, [14.0, 10.0], [12.0, 2.0]));
    assert!(!has_line(&doc, [14.0, 4.0], [26.0, 4.0]));
    assert_eq!(linked(&doc), vec![lower, right, arc, left]);

    // A line drawn since from the lower right corner: a click there would
    // find the loop branching, but the linked boundary keeps to its own.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": [[106, 114], [115, 105]]}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "local_sections": [{"sketch_at": [100, 113.5], "depth": 10}]}),
    );
    assert!(error.contains("branch"), "{error}");
    let after = view(&doc, 1)["local_sections"][0]["sides"].clone();

    // Given again by its lines and arcs, with another depth: the same loop.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "local_sections": [{"sketch": [lower, right, arc, left], "depth": 5}]}),
    );
    let local = view(&doc, 1)["local_sections"][0].clone();
    assert_eq!(local["depth"], 5.0, "{local}");
    assert_eq!(local["sides"], after, "{local}");
    assert_eq!(linked(&doc), vec![lower, right, arc, left]);

    // One of its lines deleted: refused while the local section is there;
    // the line apart goes.
    let error = refused(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": right}),
    );
    assert!(error.contains("remove the local section first"), "{error}");
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": apart}),
    );

    // The view at 2:1: the drawn lines and the local section scale alike,
    // its sides in the view's coordinates as they were.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "scale": "2:1"}),
    );
    assert_eq!(view(&doc, 1)["local_sections"][0]["sides"], after);

    // Saved and opened again: linked as before, and still following.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(linked(&loaded), vec![lower, right, arc, left]);

    // Given again wrongly: lines that close nothing, an id twice, one not
    // drawn in the view, both a point and lines, another shape.
    let again = |section: Value| json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "local_sections": [section]});
    let new_line = view(&loaded, 1)["sketch"]
        .as_array()
        .unwrap()
        .last()
        .and_then(Value::as_u64)
        .unwrap();
    let error = refused(
        &mut loaded,
        again(json!({"sketch": [new_line], "depth": 10})),
    );
    assert!(error.contains("do not close"), "{error}");
    let error = refused(
        &mut loaded,
        again(json!({"sketch": [lower, right, arc, left, lower], "depth": 10})),
    );
    assert!(error.contains("once"), "{error}");
    let error = refused(&mut loaded, again(json!({"sketch": [999], "depth": 10})));
    assert!(error.contains("drawn in its view"), "{error}");
    let error = refused(
        &mut loaded,
        again(json!({"sketch": [lower, right, arc, left], "sketch_at": [100, 113.5], "depth": 10})),
    );
    assert!(error.contains("not both"), "{error}");
    let error = refused(
        &mut loaded,
        again(json!({"sketch": [lower, right, arc, left], "shape": "spline", "depth": 10})),
    );
    assert!(error.contains("sketched boundary only"), "{error}");
}
