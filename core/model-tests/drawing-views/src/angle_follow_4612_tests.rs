// SPDX-License-Identifier: MIT
//! An angle on an Edge Extension's line or on a Line drawn in the view
//! follows the part and the view (mitcad#4612, the line of mitcad#4500's
//! Done-when that had no test), on the mock kernel: a 100 x 60 x 20 plate
//! (F2.b0) seen from the top at 1:1, its corner (0, 0) chamfered from
//! (0, `rise`) to (8, 0); an Edge Extension runs its bottom edge on past
//! both ends, and a Line drawn in the view runs from the chamfer's upper
//! end (its reference) to a free point.
//!
//! One angle measures the chamfer from the bottom edge's extension line
//! (the sector its placing click chose: the line's run-on beyond the
//! chamfer), the other the drawn Line against the chamfer. The chamfer
//! made steeper (the part changed), the view moved and then scaled: after
//! each step each angle has the new value, its arc about the corner where
//! the view draws it now from one ray to the other, every extension line
//! on one of its rays reaching the arc, and no error or warning.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

type P2 = [f64; 2];

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The chamfer's run along the bottom edge (x), mm.
const RUN: f64 = 8.0;

/// The plate's edges among its block's: their places in `names`.
const RIGHT: usize = 0;
const TOP: usize = 1;
const BOTTOM: usize = 2;
const LEFT: usize = 3;
const BEVEL: usize = 4;
const OTHERS: usize = 5;

/// The drawn Line's free end, in the model's (x, y).
const FREE: P2 = [-20.0, 0.0];

/// How far a placing click lies from an angle's corner (sheet mm): its
/// arc's radius.
const PLACED: f64 = 15.0;

/// How far an angle's extension line runs past its arc (sheet mm, the
/// drawing crate's `EXTENSION_BEYOND`).
const BEYOND: f64 = 2.0;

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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn point(value: &Value) -> P2 {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn unit(v: P2) -> P2 {
    let length = v[0].hypot(v[1]);
    [v[0] / length, v[1] / length]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// The items the annotation `id` draws (its group `A<id>`), on the sheet.
fn items(doc: &Document<MockKernel>, id: u64) -> Vec<Value> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .and_then(|g| g["items"].as_array().cloned())
        .unwrap_or_default()
}

/// Where the top view puts the model's origin on the sheet.
fn place(doc: &Document<MockKernel>) -> P2 {
    let view = sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == 1)
        .cloned()
        .expect("the top view");
    point(&view["place"])
}

/// Where the top view at `scale` puts a point of the plate's top.
fn on_top(doc: &Document<MockKernel>, at: P2, scale: f64) -> P2 {
    let o = place(doc);
    [o[0] + scale * at[0], o[1] + scale * at[1]]
}

/// The chamfer's upper end: where it meets the left edge.
fn upper(rise: f64) -> P2 {
    [0.0, rise]
}

/// The plate's top with its corner (0, 0) chamfered from (0, `rise`) to
/// (`RUN`, 0); the block's other edges on a hole's circle in its middle.
fn shape(doc: &Document<MockKernel>, names: &[String], rise: f64) {
    let line = |a: P2, b: P2| CurveGeometry::Line {
        start: [a[0], a[1], 20.0],
        end: [b[0], b[1], 20.0],
    };
    let hole = CurveGeometry::Circle {
        center: [50.0, 30.0, 20.0],
        normal: [0.0, 0.0, 1.0],
        radius: 5.0,
        start: [55.0, 30.0, 20.0],
        end: [55.0, 30.0, 20.0],
    };
    let mut curves = doc.kernel().edge_curves.borrow_mut();
    let mut set = |i: usize, curve: CurveGeometry| {
        curves.insert(names[i].clone(), curve);
    };
    set(RIGHT, line([100.0, 0.0], [100.0, 60.0]));
    set(TOP, line([100.0, 60.0], [0.0, 60.0]));
    set(BOTTOM, line([RUN, 0.0], [100.0, 0.0]));
    set(LEFT, line([0.0, 60.0], upper(rise)));
    set(BEVEL, line(upper(rise), [RUN, 0.0]));
    for i in OTHERS..names.len() {
        set(i, hole.clone());
    }
}

/// The plate chamfered at 45° (`rise` 8) and Drawing1's top view of it at
/// 1:1 (view 1), with an Edge Extension of its bottom edge: the document,
/// the edges' names and the extension's id.
fn plate() -> (Document<MockKernel>, Vec<String>, u64) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 100, "height": 60},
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
    assert!(names.len() > OTHERS, "{names:?}");
    shape(&doc, &names, RUN);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [200, 150], "scale": "1:1"}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
               "type": "edge_extension", "picks": [{"body": "F2.b0", "edge": names[BOTTOM]}]}),
    );
    let extension = added["annotation"].as_u64().expect("an edge extension");
    assert_eq!(annotation(&doc, extension)["broken"], false);
    (doc, names, extension)
}

/// What a click of Angle at a point of the plate's top (1:1) picks.
fn angle_pick(doc: &Document<MockKernel>, at: P2) -> Value {
    query(
        doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "type": "angle",
               "at": on_top(doc, at, 1.0)}),
    )
}

/// An angle of two picks placed by a click `PLACED` from its corner (a
/// point of the top, 1:1) between the rays `rays`: its id.
fn placed_angle(doc: &mut Document<MockKernel>, picks: Value, corner: P2, rays: [P2; 2]) -> u64 {
    let middle = unit([rays[0][0] + rays[1][0], rays[0][1] + rays[1][1]]);
    let c = on_top(doc, corner, 1.0);
    let at = [c[0] + PLACED * middle[0], c[1] + PLACED * middle[1]];
    let added = command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "angle",
               "picks": picks, "at": at}),
    );
    added["annotation"].as_u64().expect("an angle")
}

/// The first angle's corner and rays at a chamfer's `rise`: from where the
/// chamfer meets the bottom edge's line, back along that line's run-on and
/// up the chamfer.
fn on_extension(rise: f64) -> (P2, [P2; 2]) {
    let corner = [RUN, 0.0];
    (corner, [[-1.0, 0.0], unit(sub(upper(rise), corner))])
}

/// The second angle's corner and rays: from the chamfer's upper end, along
/// the drawn Line to its free end and down the chamfer.
fn on_drawn_line(rise: f64) -> (P2, [P2; 2]) {
    let corner = upper(rise);
    (
        corner,
        [unit(sub(FREE, corner)), unit(sub([RUN, 0.0], corner))],
    )
}

/// Whether an arc's angle `a` (radians) points along the unit `ray`.
fn along(a: f64, ray: P2) -> bool {
    near(a.cos(), ray[0]) && near(a.sin(), ray[1])
}

/// Checks that the angle `id` follows: no error or warning, the value
/// between `rays`, its arc about `corner` (model) where the view at `scale`
/// draws it from one ray to the other, every line it draws on one of its
/// rays and reaching its arc. How many lines it draws along each ray.
fn follows(
    doc: &Document<MockKernel>,
    id: u64,
    corner: P2,
    rays: [P2; 2],
    scale: f64,
    step: &str,
) -> [usize; 2] {
    let entry = annotation(doc, id);
    assert_eq!(entry["broken"], false, "{step}: {entry}");
    assert!(entry.get("error").is_none(), "{step}: {entry}");
    let value = entry["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("{step}: no value: {entry}"));
    let expected = dot(rays[0], rays[1]).clamp(-1.0, 1.0).acos();
    assert!(near(value, expected), "{step}: {value} not {expected}");
    let warnings = sheet(doc)["warnings"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let own = format!("annotation {id} ");
    assert!(
        !warnings
            .iter()
            .any(|w| w.as_str().is_some_and(|w| w.starts_with(&own))),
        "{step}: {warnings:?}"
    );
    let center = on_top(doc, corner, scale);
    let drawn = items(doc, id);
    // Its arc about the corner as the view draws it now, from one ray to
    // the other (in pieces where its value breaks it).
    let arcs: Vec<(P2, f64, f64, f64)> = drawn
        .iter()
        .filter_map(|i| {
            let arc = i.get("arc")?;
            Some((
                point(&arc["center"]),
                arc["radius"].as_f64()?,
                arc["start"].as_f64()?,
                arc["end"].as_f64()?,
            ))
        })
        .collect();
    assert!(!arcs.is_empty(), "{step}: no arc: {drawn:?}");
    for (c, ..) in &arcs {
        assert!(
            near(c[0], center[0]) && near(c[1], center[1]),
            "{step}: arc about {c:?}, not the corner {center:?}"
        );
    }
    let from = |ray: P2| arcs.iter().find(|(_, _, s, _)| along(*s, ray));
    let to = |ray: P2| arcs.iter().any(|(_, _, _, e)| along(*e, ray));
    let radius = match (from(rays[0]), from(rays[1])) {
        (Some(arc), _) if to(rays[1]) => arc.1,
        (_, Some(arc)) if to(rays[0]) => arc.1,
        _ => panic!("{step}: no arc from one ray to the other: {arcs:?} {rays:?}"),
    };
    assert!(
        arcs.iter().all(|(_, r, ..)| near(*r, radius)),
        "{step}: {arcs:?}"
    );
    // Every line it draws: an extension line on one of its rays, running
    // to just past its arc (or from just inside it towards the corner).
    let mut counts = [0; 2];
    for item in &drawn {
        let Some(line) = item.get("line") else {
            continue;
        };
        let (a, b) = (point(&line[0]), point(&line[1]));
        let (da, db) = (sub(a, center), sub(b, center));
        let k = (0..2)
            .find(|k| cross(da, rays[*k]).abs() < 1e-6 && cross(db, rays[*k]).abs() < 1e-6)
            .unwrap_or_else(|| panic!("{step}: a line off both rays: {a:?} {b:?}"));
        let (sa, sb) = (dot(da, rays[k]), dot(db, rays[k]));
        assert!(
            near(sa.max(sb), radius + BEYOND) || near(sa.min(sb), radius - BEYOND),
            "{step}: a line along ray {k} not reaching the arc of {radius}: {sa} {sb}"
        );
        counts[k] += 1;
    }
    counts
}

#[test]
fn angles_on_an_extension_line_and_a_drawn_line_follow_the_part_and_the_view() {
    let (mut doc, names, extension) = plate();
    let bevel = json!({"body": "F2.b0", "edge": names[BEVEL]});

    // The bottom edge's extension line, clicked where it runs on beyond
    // the plate's right side, away from every edge.
    let on_line = angle_pick(&doc, [108.0, 0.0]);
    let run_on = on_line["pick"].clone();
    assert_eq!(run_on["drawn"]["kind"], "extension_line", "{on_line}");
    assert_eq!(run_on["drawn"]["extension"], extension, "{on_line}");
    assert_eq!(run_on["edge"], names[BOTTOM].as_str(), "{on_line}");
    // The chamfer's 45° from the line's run-on beyond it: placed in that
    // sector, its first ray turned.
    let (corner, rays) = on_extension(RUN);
    let first = placed_angle(&mut doc, json!([run_on, bevel]), corner, rays);
    let entry = annotation(&doc, first);
    assert_eq!(entry["reverse_a"], true, "{entry}");
    assert!(entry.get("reverse_b").is_none(), "{entry}");
    assert_eq!(entry["picks"][0]["drawn"]["kind"], "extension_line");
    assert!(near(entry["value"].as_f64().unwrap(), 45f64.to_radians()));
    // The arc 15 mm out lies beyond the chamfer (11.3 mm) and the line's
    // run-on (11 mm): an extension line along each.
    assert_eq!(
        follows(&doc, first, corner, rays, 1.0, "placed"),
        [1, 1],
        "placed"
    );

    // A Line drawn in the view from the chamfer's upper end (the left
    // edge's end there), referring to it, to a free point left of the
    // plate.
    let ends = [on_top(&doc, upper(RUN), 1.0), on_top(&doc, FREE, 1.0)];
    let line = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "line",
               "points": ends,
               "refs": [{"body": "F2.b0", "edge": names[LEFT], "point": "end"}, null]}),
    )["annotation"]
        .as_u64()
        .expect("a line");
    assert_eq!(annotation(&doc, line)["broken"], false);
    let halfway = [
        (FREE[0] + upper(RUN)[0]) / 2.0,
        (FREE[1] + upper(RUN)[1]) / 2.0,
    ];
    let on_drawn = angle_pick(&doc, halfway);
    let drawn = on_drawn["pick"].clone();
    assert_eq!(drawn["drawn"]["kind"], "view_line", "{on_drawn}");
    assert_eq!(drawn["drawn"]["line"], line, "{on_drawn}");
    assert_eq!(drawn["edge"], names[LEFT].as_str(), "{on_drawn}");
    let (corner, rays) = on_drawn_line(RUN);
    let second = placed_angle(&mut doc, json!([drawn, bevel]), corner, rays);
    let entry = annotation(&doc, second);
    assert!(
        entry.get("reverse_a").is_none() && entry.get("reverse_b").is_none(),
        "{entry}"
    );
    assert_eq!(entry["picks"][0]["drawn"]["kind"], "view_line");
    follows(&doc, second, corner, rays, 1.0, "placed");

    // 1. The part changed: the chamfer made 60° steep. The first angle
    // measures 60°, still from the run-on; the drawn Line's referenced end
    // moves up the left edge with the chamfer, its free end stays.
    let rise = RUN * 3f64.sqrt();
    shape(&doc, &names, rise);
    for id in [extension, line] {
        let entry = annotation(&doc, id);
        assert_eq!(entry["broken"], false, "{entry}");
        assert!(entry.get("error").is_none(), "{entry}");
    }
    let (corner, rays) = on_extension(rise);
    follows(&doc, first, corner, rays, 1.0, "the part changed");
    assert!(near(
        annotation(&doc, first)["value"].as_f64().unwrap(),
        60f64.to_radians()
    ));
    let (corner, rays) = on_drawn_line(rise);
    let before = on_drawn_line(RUN).1;
    let was = dot(before[0], before[1]).acos();
    let now = annotation(&doc, second)["value"].as_f64().unwrap();
    assert!((now - was).abs() > 0.1, "{was} {now}");
    follows(&doc, second, corner, rays, 1.0, "the part changed");

    // 2. The view moved: everything with it, the values as they were.
    let o = place(&doc);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [30, -20]}),
    );
    let moved = place(&doc);
    assert!(
        near(moved[0], o[0] + 30.0) && near(moved[1], o[1] - 20.0),
        "{o:?} {moved:?}"
    );
    let (corner, rays) = on_extension(rise);
    follows(&doc, first, corner, rays, 1.0, "the view moved");
    let (corner, rays) = on_drawn_line(rise);
    follows(&doc, second, corner, rays, 1.0, "the view moved");

    // 3. The view scaled to 2:1: the corners twice as far from the view's
    // place, the values as they were.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "scale": "2:1"}),
    );
    let (corner, rays) = on_extension(rise);
    follows(&doc, first, corner, rays, 2.0, "the view scaled");
    let (corner, rays) = on_drawn_line(rise);
    follows(&doc, second, corner, rays, 2.0, "the view scaled");
    for id in [extension, line] {
        assert_eq!(annotation(&doc, id)["broken"], false);
    }
}
