// SPDX-License-Identifier: MIT
//! Picks on a body whose edges and faces are stored as splines
//! (mitcad#3178, GitHub #1115: a folded sheet's holes, bend arcs and
//! flange edges) on the mock kernel: those that lie on circles, lines and
//! cylinders are picked as what they are, as the `edges` and `faces`
//! queries read them, so that a diameter, a radius and an angle can be
//! placed on them by `drawing_pick` and `add_drawing_annotation`; a
//! genuinely free-form edge's chord is no straight edge for an angle. The
//! dimensions stay valid when the design is saved and opened again, and
//! follow a model edit that keeps the picked geometry's names.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The hole's radius and centre on the top (z 20), and the bend arc's.
const HOLE: f64 = 3.0;
const HOLE_AT: [f64; 2] = [10.0, 8.0];
const BEND: f64 = 5.0;
const BEND_AT: [f64; 2] = [30.0, 8.0];
/// The flange edges' corner on the top and the angle between them.
const CORNER: [f64; 2] = [5.0, 20.0];
const FLANGE_DEGREES: f64 = 105.0;
/// The free-form edge runs 1.5 mm beside the first flange edge.
const FREE_Y: f64 = 18.5;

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

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: &Value) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == *id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

fn value(entry: &Value) -> f64 {
    entry["value"].as_f64().unwrap()
}

fn spline(start: [f64; 3], end: [f64; 3]) -> CurveGeometry {
    CurveGeometry::Other {
        kind: "bspline".to_owned(),
        start,
        end,
    }
}

fn top(at: [f64; 2]) -> [f64; 3] {
    [at[0], at[1], 20.0]
}

/// A circle (whole when `from` equals `to`) about `center` at height `z`,
/// counter-clockwise seen from above from `from` to `to` degrees.
fn arc(center: [f64; 2], z: f64, radius: f64, from: f64, to: f64) -> CurveGeometry {
    let at = |degrees: f64| {
        let (s, c) = degrees.to_radians().sin_cos();
        [center[0] + radius * c, center[1] + radius * s, z]
    };
    CurveGeometry::Circle {
        center: [center[0], center[1], z],
        normal: [0.0, 0.0, 1.0],
        radius,
        start: at(from),
        end: at(to),
    }
}

fn at_angle(from: [f64; 2], degrees: f64, length: f64) -> [f64; 2] {
    let (s, c) = degrees.to_radians().sin_cos();
    [from[0] + length * c, from[1] + length * s]
}

/// The picked edges' names.
struct Edges {
    hole: String,
    bend: String,
    flange_a: String,
    flange_b: String,
    free: String,
}

/// A 40 x 30 x 20 block (F2.b0) standing for a folded sheet, its edges and
/// faces stored as splines as a folded sheet's are: of the top face (also
/// stored as a spline, on a cylinder of radius 3 round the hole's axis) a
/// hole's circle of radius 3 at (10, 8) on the top and the same circle at
/// the bottom; a bend's arc of radius 5 at (30, 8) seen end on from above;
/// two flange edges from (5, 20) along x and at 105 degrees to it; a
/// genuinely free-form edge 1.5 mm beside the first flange edge; the other
/// edges far away. A drawing's front view (view 1: the model's x and z) and
/// top view (view 2: x and y), at 1:1.
fn folded() -> (Document<MockKernel>, Edges) {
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
    let face = format!("F2:end({R})");
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    let (own, others): (Vec<String>, Vec<String>) =
        names.iter().cloned().partition(|n| n.contains(&face));
    assert!(own.len() >= 2 && others.len() >= 4, "{names:?}");
    let flange_b_end = at_angle(CORNER, FLANGE_DEGREES, 10.0);
    let free_ends = (top([8.0, FREE_Y]), top([25.0, FREE_Y]));
    // Each edge's curve, and whether it is stored as a spline.
    let mut curves: Vec<(String, CurveGeometry, bool)> = vec![
        (own[0].clone(), arc(HOLE_AT, 20.0, HOLE, 0.0, 0.0), true),
        (own[1].clone(), arc(HOLE_AT, 0.0, HOLE, 0.0, 0.0), true),
        (others[0].clone(), arc(BEND_AT, 20.0, BEND, 0.0, 90.0), true),
        (
            others[1].clone(),
            CurveGeometry::Line {
                start: top(CORNER),
                end: top([25.0, CORNER[1]]),
            },
            true,
        ),
        (
            others[2].clone(),
            CurveGeometry::Line {
                start: top(CORNER),
                end: top(flange_b_end),
            },
            true,
        ),
        (others[3].clone(), spline(free_ends.0, free_ends.1), true),
    ];
    for (k, other) in own[2..].iter().chain(&others[4..]).enumerate() {
        let x = 300.0 + 5.0 * k as f64;
        curves.push((
            other.clone(),
            CurveGeometry::Line {
                start: [x, 300.0, 300.0],
                end: [x + 1.0, 300.0, 300.0],
            },
            false,
        ));
    }
    {
        let mut true_curves = doc.kernel().edge_curves.borrow_mut();
        let mut stored = doc.kernel().stored_curves.borrow_mut();
        for (name, curve, as_spline) in curves {
            if as_spline {
                let (start, end) = match &curve {
                    CurveGeometry::Line { start, end }
                    | CurveGeometry::Circle { start, end, .. }
                    | CurveGeometry::Other { start, end, .. } => (*start, *end),
                };
                stored.insert(name.clone(), spline(start, end));
            }
            true_curves.insert(name, curve);
        }
    }
    // The free-form edge's S, 1 mm either side of its chord (mitcad#6832:
    // one drawn as its chord is a straight edge).
    doc.kernel().curve_points.borrow_mut().insert(
        others[3].clone(),
        vec![
            free_ends.0,
            top([12.0, FREE_Y - 1.0]),
            top([16.5, FREE_Y]),
            top([21.0, FREE_Y + 1.0]),
            free_ends.1,
        ],
    );
    doc.kernel().surfaces.borrow_mut().insert(
        face.clone(),
        SurfaceGeometry::Cylinder {
            origin: [HOLE_AT[0], HOLE_AT[1], 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: HOLE,
        },
    );
    doc.kernel().stored_surfaces.borrow_mut().insert(
        face,
        SurfaceGeometry::Other {
            kind: "bspline".to_owned(),
        },
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    );
    let edges = Edges {
        hole: own[0].clone(),
        bend: others[0].clone(),
        flange_a: others[1].clone(),
        flange_b: others[2].clone(),
        free: others[3].clone(),
    };
    (doc, edges)
}

/// Where a model point of view `id` (1: x and z, 2: x and y) is on the
/// sheet.
fn on_view(doc: &Document<MockKernel>, id: u32, at: [f64; 2]) -> [f64; 2] {
    let view = sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"));
    let place = point(&view["place"]);
    [place[0] + at[0], place[1] + at[1]]
}

fn pick(doc: &Document<MockKernel>, view: u32, at: [f64; 2], kind: Option<&str>) -> Value {
    let mut asked = json!({"query": "drawing_pick", "drawing": "D1", "view": view,
                           "at": on_view(doc, view, at)});
    if let Some(kind) = kind {
        asked["type"] = json!(kind);
    }
    query(doc, asked)
}

fn add(
    doc: &mut Document<MockKernel>,
    view: u32,
    kind: &str,
    picks: Value,
    placed: [f64; 2],
) -> Value {
    let at = on_view(doc, view, placed);
    let added = command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": view, "type": kind,
               "picks": picks, "at": at}),
    );
    added["annotation"].clone()
}

/// Clicks on the top view at model points, as `add_drawing_annotation`
/// takes them.
fn clicks(doc: &Document<MockKernel>, points: &[[f64; 2]]) -> Value {
    json!(
        points
            .iter()
            .map(|p| on_view(doc, 2, *p))
            .collect::<Vec<_>>()
    )
}

/// The Dimension tool's Auto on the top view: clicks at model points.
fn by_auto(doc: &mut Document<MockKernel>, points: &[[f64; 2]], placed: [f64; 2]) -> Value {
    let picks = clicks(doc, points);
    add(doc, 2, "dimension", picks, placed)
}

#[test]
fn a_spline_stored_hole_bend_and_flange_are_picked_as_circle_arc_and_lines() {
    let (mut doc, edges) = folded();
    // The hole's rim seen end on: a circle, for a diameter.
    let rim = [HOLE_AT[0] + HOLE, HOLE_AT[1]];
    // (The hole's edge or its wall, seen end on: both are its circle.)
    let hole = pick(&doc, 2, rim, Some("diameter"));
    assert_eq!(hole["seen"], "circle", "{hole}");
    let any = pick(&doc, 2, rim, None);
    assert_eq!(any["seen"], "circle", "{any}");
    let diameter = add(&mut doc, 2, "diameter", json!([hole["pick"]]), [25.0, 25.0]);
    let entry = annotation(&doc, &diameter);
    assert_eq!(entry["broken"], false, "{entry}");
    assert!(near(value(&entry), 2.0 * HOLE), "{entry}");
    assert_eq!(entry["label"], "Ø6", "{entry}");
    // The Dimension tool's Auto on it: a diameter too.
    let auto = by_auto(&mut doc, &[rim], [20.0, 2.0]);
    let entry = annotation(&doc, &auto);
    assert_eq!(entry["type"], "diameter", "{entry}");
    assert!(near(value(&entry), 2.0 * HOLE), "{entry}");

    // The bend's arc seen end on: its true radius.
    let on_bend = at_angle(BEND_AT, 45.0, BEND);
    let bend = pick(&doc, 2, on_bend, Some("radius"));
    assert_eq!(bend["seen"], "circle", "{bend}");
    assert_eq!(bend["pick"]["edge"], edges.bend.as_str(), "{bend}");
    let radius = by_auto(&mut doc, &[on_bend], [38.0, 18.0]);
    let entry = annotation(&doc, &radius);
    assert_eq!(entry["broken"], false, "{entry}");
    assert_eq!(entry["type"], "radius", "{entry}");
    assert!(near(value(&entry), BEND), "{entry}");

    // The hole's wall seen from the side in the front view: a round face,
    // its diameter.
    let wall = pick(&doc, 1, [HOLE_AT[0] + HOLE, 10.0], Some("diameter"));
    assert!(wall["pick"]["face"].is_string(), "{wall}");
    let across = add(
        &mut doc,
        1,
        "diameter",
        json!([wall["pick"]]),
        [HOLE_AT[0], 30.0],
    );
    let entry = annotation(&doc, &across);
    assert_eq!(entry["broken"], false, "{entry}");
    assert!(near(value(&entry), 2.0 * HOLE), "{entry}");

    // The two flange edges: an angle between them, by the Angle type and
    // by Auto.
    let on_a = [20.0, CORNER[1]];
    let on_b = at_angle(CORNER, FLANGE_DEGREES, 6.0);
    let a = pick(&doc, 2, on_a, Some("angle"));
    assert_eq!(a["pick"]["edge"], edges.flange_a.as_str(), "{a}");
    let b = pick(&doc, 2, on_b, Some("angle"));
    assert_eq!(b["pick"]["edge"], edges.flange_b.as_str(), "{b}");
    let inside = at_angle(CORNER, FLANGE_DEGREES / 2.0, 8.0);
    let flange = FLANGE_DEGREES.to_radians();
    let typed = add(&mut doc, 2, "angle", json!([a["pick"], b["pick"]]), inside);
    let auto = by_auto(&mut doc, &[on_a, on_b], inside);
    for id in [&typed, &auto] {
        let entry = annotation(&doc, id);
        assert_eq!(entry["broken"], false, "{entry}");
        assert_eq!(entry["type"], "angle", "{entry}");
        // Placed between the edges: their own angle, not its supplement.
        assert!(near(value(&entry), flange), "{entry}");
    }

    // A linear control: one flange edge's length, between its ends.
    let length = by_auto(&mut doc, &[on_a], [15.0, 26.0]);
    let entry = annotation(&doc, &length);
    assert_eq!(entry["type"], "linear", "{entry}");
    assert!(near(value(&entry), 20.0), "{entry}");
}

#[test]
fn a_free_form_edges_chord_is_no_straight_edge_for_an_angle() {
    let (mut doc, edges) = folded();
    // A click nearer the free-form edge than the flange edge beside it:
    // Auto picks the free-form edge, the Angle type the straight one.
    let between = [16.0, FREE_Y + 0.5];
    let any = pick(&doc, 2, between, None);
    assert_eq!(any["pick"]["edge"], edges.free.as_str(), "{any}");
    let straight = pick(&doc, 2, between, Some("angle"));
    assert_eq!(
        straight["pick"]["edge"],
        edges.flange_a.as_str(),
        "{straight}"
    );
    // Alone, beyond the flange edge's reach, it gives the Angle type
    // nothing.
    let alone = pick(&doc, 2, [24.0, FREE_Y - 2.0], Some("angle"));
    assert!(alone["pick"].is_null(), "{alone}");
    // An angle on it is refused, and Auto makes a linear dimension of it
    // and a flange edge.
    let on_b = at_angle(CORNER, FLANGE_DEGREES, 6.0);
    let b = pick(&doc, 2, on_b, Some("angle"));
    let placed = on_view(&doc, 2, [10.0, 24.0]);
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": "angle",
               "picks": [any["pick"], b["pick"]], "at": placed}),
    );
    assert!(error.contains("curved edge"), "{error}");
    let auto = by_auto(&mut doc, &[between, on_b], [10.0, 40.0]);
    let entry = annotation(&doc, &auto);
    assert_eq!(entry["type"], "linear", "{entry}");
}

#[test]
fn dimensions_on_spline_stored_edges_survive_reopening_and_follow_an_edit() {
    let (mut doc, edges) = folded();
    let hole = json!({"body": "F2.b0", "edge": edges.hole});
    let diameter = add(&mut doc, 2, "diameter", json!([hole]), [25.0, 25.0]);
    let on_bend = at_angle(BEND_AT, 45.0, BEND);
    let radius = by_auto(&mut doc, &[on_bend], [38.0, 18.0]);

    // Saved and opened again on a kernel that stores the same geometry.
    let saved = doc.to_json();
    let kernel = MockKernel::default();
    kernel.lists_geometry.set(true);
    *kernel.edge_curves.borrow_mut() = doc.kernel().edge_curves.borrow().clone();
    *kernel.stored_curves.borrow_mut() = doc.kernel().stored_curves.borrow().clone();
    *kernel.surfaces.borrow_mut() = doc.kernel().surfaces.borrow().clone();
    *kernel.stored_surfaces.borrow_mut() = doc.kernel().stored_surfaces.borrow().clone();
    let mut opened = Document::from_json(&saved, kernel).unwrap();
    opened.recompute();
    for (id, expected) in [(&diameter, 2.0 * HOLE), (&radius, BEND)] {
        let entry = annotation(&opened, id);
        assert_eq!(entry["broken"], false, "{entry}");
        assert!(near(value(&entry), expected), "{entry}");
    }

    // The block made taller and the hole wider: the same edge, its new
    // size.
    opened
        .kernel()
        .edge_curves
        .borrow_mut()
        .insert(edges.hole.clone(), arc(HOLE_AT, 20.0, 4.0, 0.0, 0.0));
    command(
        &mut opened,
        json!({"cmd": "edit_feature", "uid": "F2", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": R}],
               "extent": {"type": "distance", "distance": 25}, "operation": "new_body"}}),
    );
    let entry = annotation(&opened, &diameter);
    assert_eq!(entry["broken"], false, "{entry}");
    assert!(near(value(&entry), 8.0), "{entry}");
    assert_eq!(entry["picks"][0]["edge"], edges.hole.as_str(), "{entry}");
}
