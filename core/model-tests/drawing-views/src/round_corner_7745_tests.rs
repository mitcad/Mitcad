// SPDX-License-Identifier: MIT
//! The corners where a round seen from the side ends (mitcad#7745, GitHub
//! mitcad/Mitcad#2067) on the mock kernel: a plate whose top is an arc
//! tangent to its two sides, seen from its side as a thin rectangle. No
//! vertex lies at the rectangle's upper corners: the arcs, seen edge on, and
//! the round top's outline end there. Each is a point as a sharp corner is;
//! a hidden hole's rim on the plate's edge ends in none.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The plate's sides: its foot, its right, its round top, its left.
const FOOT: &str = "side(c1[c4,c2])";
const RIGHT: &str = "side(c2[c1,c3])";
const TOP: &str = "side(c3[c2,c4])";
const LEFT: &str = "side(c4[c3,c1])";

/// The plate: x from -28.46 to 28.46, its straight sides up to y 50, the
/// arc of 28.46 on them, 4.75 thick along z.
const HALF: f64 = 28.46;
const STRAIGHT: f64 = 50.0;
const HEIGHT: f64 = STRAIGHT + HALF;
const THICK: f64 = 4.75;

/// A hole of 5 in the plate, at this y.
const HOLE_AT: f64 = 20.0;
const HOLE_RADIUS: f64 = 5.0;

/// The second block's thickness: its line crosses the round top's outline.
const LOW: f64 = 3.0;

/// The view's scale, 2:1.
const SCALE: f64 = 2.0;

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

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn same(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6
}

fn line(start: [f64; 3], end: [f64; 3]) -> CurveGeometry {
    CurveGeometry::Line { start, end }
}

fn edges(doc: &Document<MockKernel>, body: &str) -> Vec<String> {
    let body: BodyUid = body.parse().unwrap();
    doc.kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect()
}

fn extrude(sketch: &str, distance: f64) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
           "extent": {"type": "distance", "distance": distance}, "operation": "new_body"})
}

/// Puts the plate's curves with a top of `radius` and its round face, `thick`
/// along z; the hole's rim on its upper side in place of its left foot's
/// edge along z.
fn place_plate(doc: &Document<MockKernel>, radius: f64, thick: f64) {
    let names = edges(doc, "F2.b0");
    let mut curves = doc.kernel().edge_curves.borrow_mut();
    for name in names {
        let on = |side: &str| name.contains(side);
        let level = if on(":start(") {
            Some(0.0)
        } else if on(":end(") {
            Some(thick)
        } else {
            None
        };
        let curve = match level {
            Some(z) if on(TOP) => CurveGeometry::Circle {
                center: [0.0, STRAIGHT, z],
                normal: [0.0, 0.0, 1.0],
                radius,
                start: [radius, STRAIGHT, z],
                end: [-radius, STRAIGHT, z],
            },
            Some(z) if on(FOOT) => line([-radius, 0.0, z], [radius, 0.0, z]),
            Some(z) => {
                let x = if on(RIGHT) { radius } else { -radius };
                line([x, 0.0, z], [x, STRAIGHT, z])
            }
            None if on(FOOT) && on(LEFT) => {
                let rim = [HOLE_RADIUS, HOLE_AT, thick];
                CurveGeometry::Circle {
                    center: [0.0, HOLE_AT, thick],
                    normal: [0.0, 0.0, 1.0],
                    radius: HOLE_RADIUS,
                    start: rim,
                    end: rim,
                }
            }
            None => {
                let x = if on(RIGHT) { radius } else { -radius };
                let y = if on(TOP) { STRAIGHT } else { 0.0 };
                line([x, y, 0.0], [x, y, thick])
            }
        };
        curves.insert(name, curve);
    }
    doc.kernel().surfaces.borrow_mut().insert(
        format!("F2:{TOP}"),
        SurfaceGeometry::Cylinder {
            origin: [0.0, STRAIGHT, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius,
        },
    );
}

/// The plate and a drawing with its side view (view 1: y to the right, z
/// up) at 2:1; `block`: with a second body from y 70 to 90 whose upper
/// line, at z 3, runs across the plate's round end.
struct Side {
    doc: Document<MockKernel>,
    /// Where y 0, z 0 is on the sheet.
    low: [f64; 2],
}

fn side(block: bool) -> Side {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-HALF, 0],
             "width": 2.0 * HALF, "height": HEIGHT},
            {"cmd": "add_feature", "def": extrude("F1", THICK)},
        ]),
    );
    if block {
        command(
            &mut doc,
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [-10, 70],
                 "width": 20, "height": 20},
                {"cmd": "add_feature", "def": extrude("F3", LOW)},
            ]),
        );
        let names = edges(&doc, "F4.b0");
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        for (k, name) in names.into_iter().enumerate() {
            let curve = if name.contains(":end(") && name.contains(RIGHT) {
                line([10.0, 70.0, LOW], [10.0, 90.0, LOW])
            } else {
                let x = 300.0 + 5.0 * k as f64;
                line([x, 300.0, 300.0], [x + 1.0, 300.0, 300.0])
            };
            curves.insert(name, curve);
        }
    }
    doc.kernel().lists_geometry.set(true);
    place_plate(&doc, HALF, THICK);
    let low = add_view(&mut doc, "right");
    Side { doc, low }
}

/// A drawing with view 1 along `direction` at 2:1: its box's lower corner.
fn add_view(doc: &mut Document<MockKernel>, direction: &str) -> [f64; 2] {
    command(doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "direction": direction, "at": [210, 150], "scale": "2:1"}),
    );
    let sheet = query(doc, json!({"query": "drawing", "drawing": "D1"}));
    point(&sheet["sheets"][0]["views"][0]["box"][0])
}

/// The shaft's radius, how far its flat lies from its axis, its length.
const SHAFT: f64 = 10.0;
const FLAT: f64 = 7.0;
const LENGTH: f64 = 30.0;

/// A shaft along z with a flat, seen square to the flat: x (from the axis)
/// to the right in place of y. Its arcs turn 268.9 degrees, so that the
/// widest points lie at no even share of the turn.
fn shaft() -> Side {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-SHAFT, -FLAT],
             "width": 2.0 * SHAFT, "height": SHAFT + FLAT},
            {"cmd": "add_feature", "def": extrude("F1", LENGTH)},
        ]),
    );
    let half = (SHAFT * SHAFT - FLAT * FLAT).sqrt();
    for (k, name) in edges(&doc, "F2.b0").into_iter().enumerate() {
        let z = if name.contains(":end(") { LENGTH } else { 0.0 };
        let level = name.contains(":end(") || name.contains(":start(");
        let curve = if level && name.contains(TOP) {
            CurveGeometry::Circle {
                center: [0.0, 0.0, z],
                normal: [0.0, 0.0, 1.0],
                radius: SHAFT,
                start: [half, -FLAT, z],
                end: [-half, -FLAT, z],
            }
        } else {
            let x = 300.0 + 5.0 * k as f64;
            line([x, 300.0, 300.0], [x + 1.0, 300.0, 300.0])
        };
        doc.kernel().edge_curves.borrow_mut().insert(name, curve);
    }
    doc.kernel().surfaces.borrow_mut().insert(
        format!("F2:{TOP}"),
        SurfaceGeometry::Cylinder {
            origin: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: SHAFT,
        },
    );
    doc.kernel().lists_geometry.set(true);
    let low = add_view(&mut doc, "front");
    Side {
        doc,
        low: [low[0] + SCALE * SHAFT, low[1]],
    }
}

impl Side {
    /// Where the model's (y, z) is on the sheet.
    fn at(&self, y: f64, z: f64) -> [f64; 2] {
        [self.low[0] + SCALE * y, self.low[1] + SCALE * z]
    }

    /// What a click picks `off` (sheet mm) beside the model's (y, z).
    fn pick(&self, y: f64, z: f64, off: [f64; 2], want: &str) -> Value {
        let at = self.at(y, z);
        query(
            &self.doc,
            json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "want": want,
                   "at": [at[0] + off[0], at[1] + off[1]]}),
        )
    }

    /// A horizontal dimension between two picks: its annotation's id.
    fn dimension(&mut self, first: &Value, second: &Value) -> Value {
        let at = self.at(HEIGHT / 2.0, -10.0);
        command(
            &mut self.doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                   "type": "linear", "along": "horizontal",
                   "picks": [first["pick"], second["pick"]], "at": at}),
        )["annotation"]
            .clone()
    }

    fn assert_measures(&self, id: &Value, value: f64) {
        let sheet = query(&self.doc, json!({"query": "drawing", "drawing": "D1"}));
        let entry = sheet["sheets"][0]["annotations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == *id)
            .cloned()
            .unwrap_or_else(|| panic!("no annotation {id}"));
        assert_eq!(entry["broken"], false, "{entry}");
        let measured = entry["value"].as_f64().unwrap();
        assert!((measured - value).abs() < 1e-6, "{value}: {entry}");
    }

    /// The plate's top made an arc of `radius`, the plate thicker.
    fn set_radius(&mut self, radius: f64) {
        place_plate(&self.doc, radius, THICK + 1.0);
        command(
            &mut self.doc,
            json!({"cmd": "edit_feature", "uid": "F2", "def": extrude("F1", THICK + 1.0)}),
        );
        command(&mut self.doc, json!({"cmd": "recompute"}));
    }
}

#[test]
fn the_corners_where_a_round_top_ends_are_picked_as_points() {
    let mut part = side(false);
    // Beside each upper corner, along either of the lines that end there and
    // outside them, for every kind of click that takes a sharp corner.
    for want in ["dimension", "any", "datum", "point", "snap"] {
        for (z, inward) in [(0.0, 1.0), (THICK, -1.0)] {
            for off in [[-0.8, 0.0], [0.0, 0.7 * inward], [0.6, -0.6 * inward]] {
                let picked = part.pick(HEIGHT, z, off, want);
                assert_eq!(picked["seen"], "point", "{want} {off:?}: {picked}");
                assert!(same(point(&picked["at"]), part.at(HEIGHT, z)), "{picked}");
                // The arc's edge, not the round face that ends there too.
                assert!(picked["pick"]["edge"].is_string(), "{picked}");
                assert_eq!(picked["corner"], true, "{picked}");
            }
        }
    }
    // Farther along the lines the arc and the round face stay in reach.
    let rim = part.pick(HEIGHT - 10.0, 0.0, [0.0, 0.0], "dimension");
    assert_eq!(rim["edge_on"], true, "{rim}");
    let top = part.pick(HEIGHT, THICK / 2.0, [0.0, 0.0], "dimension");
    assert_eq!(top["seen"], "axis", "{top}");

    // Their middles, which a drawn line snaps to as a straight edge's.
    for (y, z, off) in [
        (STRAIGHT + HALF / 2.0, 0.0, [0.5, 0.4]),
        (HEIGHT, THICK / 2.0, [-0.5, 0.3]),
    ] {
        let middle = part.pick(y, z, off, "snap");
        assert_eq!(middle["middle"], true, "{middle}");
        assert!(same(point(&middle["at"]), part.at(y, z)), "{middle}");
    }

    // The full height, which follows the radius: the upper corner clicked
    // second, the one farthest from the first click (`from`) too.
    let lower = part.pick(0.0, 0.0, [0.5, 0.0], "dimension");
    let near_far = part.at(HEIGHT - 0.25, THICK);
    let far = query(
        &part.doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "at": near_far,
               "from": lower["at"]}),
    );
    assert!(far["pick"]["edge"].is_string(), "{far}");
    assert_eq!(far["corner"], true, "{far}");
    let upper = part.pick(HEIGHT, 0.0, [-0.5, 0.0], "dimension");
    let id = part.dimension(&upper, &lower);
    part.assert_measures(&id, HEIGHT);
    part.set_radius(30.0);
    part.assert_measures(&id, STRAIGHT + 30.0);
}

#[test]
fn a_flatted_shafts_corners_lie_at_its_full_diameter() {
    let mut part = shaft();
    let [left, right] = [-1.0, 1.0].map(|side| {
        let picked = part.pick(side * SHAFT, 0.0, [-0.5 * side, 0.0], "dimension");
        assert_eq!(picked["corner"], true, "{picked}");
        // The round face's outline is there on that side too.
        let middle = part.pick(side * SHAFT, LENGTH / 2.0, [0.4, 0.3], "snap");
        assert_eq!(middle["middle"], true, "{middle}");
        picked
    });
    let id = part.dimension(&left, &right);
    part.assert_measures(&id, 2.0 * SHAFT);
}

#[test]
fn a_drawing_sketch_gets_the_round_tops_line_with_its_corner() {
    let mut part = side(false);
    let sketch = command(
        &mut part.doc,
        json!({"cmd": "add_drawing_sketch", "drawing": "D1", "view": 1}),
    )["sketch"]
        .clone();
    let on_rim = part.at(HEIGHT - 10.0, 0.0);
    command(
        &mut part.doc,
        json!({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 1, "sketch": sketch,
               "edits": [{"op": "project", "at": on_rim}]}),
    );
    // Its points on the sheet (`at` is in the sketch's own coordinates).
    let ends = |part: &Side| -> Vec<[f64; 2]> {
        let answer = query(
            &part.doc,
            json!({"query": "drawing_sketch", "drawing": "D1", "view": 1, "sketch": sketch}),
        );
        let points = answer["points"].as_array().unwrap().clone();
        points.iter().map(|p| point(&p["sheet"])).collect()
    };
    let corner = part.at(HEIGHT, 0.0);
    let drawn = ends(&part);
    assert!(
        drawn.iter().any(|p| same(*p, corner)),
        "{corner:?}: {drawn:?}"
    );
    // It follows the radius.
    part.set_radius(30.0);
    let corner = part.at(STRAIGHT + 30.0, 0.0);
    let drawn = ends(&part);
    assert!(
        drawn.iter().any(|p| same(*p, corner)),
        "{corner:?}: {drawn:?}"
    );
}

#[test]
fn only_a_corner_the_view_draws_is_one() {
    let part = side(false);
    // The hole's rim lies on the plate's own edge, which runs on past it;
    // the round top has no outline below its axis.
    let rim_end = [HOLE_AT + HOLE_RADIUS, THICK];
    let below = [STRAIGHT - HALF, 0.0];
    for [y, z] in [rim_end, below] {
        let picked = part.pick(y, z, [-0.4, 0.0], "dimension");
        assert_ne!(picked["seen"], "point", "{picked}");
    }
    let answer = query(
        &part.doc,
        json!({"query": "drawing_corners", "drawing": "D1"}),
    );
    let corners: Vec<[f64; 2]> = answer["views"][0]["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(point)
        .collect();
    let shown = |[y, z]: [f64; 2]| corners.iter().any(|p| same(*p, part.at(y, z)));
    assert!(shown([HEIGHT, 0.0]) && shown([HEIGHT, THICK]), "{answer}");
    assert!(!shown(rim_end) && !shown(below), "{answer}");
}

#[test]
fn a_line_across_a_round_faces_outline_crosses_it() {
    let mut part = side(true);
    let held = query(
        &part.doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": 1, "choices": true,
               "at": part.at(HEIGHT, LOW)}),
    );
    let crossing = held["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c.get("intersection").is_some())
        .cloned()
        .unwrap_or_else(|| panic!("no intersection listed: {held}"));
    assert!(
        same(point(&crossing["at"]), part.at(HEIGHT, LOW)),
        "{crossing}"
    );
    assert_eq!(crossing["intersection"]["one_body"], false, "{crossing}");
    let lower = part.pick(0.0, 0.0, [0.5, 0.0], "dimension");
    let id = part.dimension(&crossing, &lower);
    part.assert_measures(&id, HEIGHT);
    part.set_radius(30.0);
    part.assert_measures(&id, STRAIGHT + 30.0);
}
