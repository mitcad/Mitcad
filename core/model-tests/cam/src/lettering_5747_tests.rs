// SPDX-License-Identifier: MIT
//! A Pocket on the floor of a recessed plaque with raised lettering, from
//! the face to the posted program (mitcad#5747), on the mock kernel: the
//! floor face's boundary gives the plaque's rounded recess, the round
//! opening left of the L, the L, a y as two overlapping outlines (its arm
//! laid over its stem, the stem's tail curves as the font's quadratic
//! curves), the same y as one concave outline, and an i with its separate
//! dot. The toolpath the preview shows keeps the tool's radius and the
//! stock to leave from every stroke at every depth, its rapids go over
//! them, the floor the tool reaches is cleared, and the posted program has
//! the preview's coordinates and no feed through a stroke or low rapid.

use std::collections::HashMap;

use serde_json::{Value, json};

use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, EdgeName, FaceName};
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The floor's height in the model; the work zero is 1 mm above the
/// block's top (z 10), so the floor is at work Z -1.
const FLOOR_Z: f64 = 10.0;

/// The tool's radius and the stock to leave.
const RADIUS: f64 = 1.0;
const STOCK: f64 = 0.2;

/// How much nearer the cuts may come to a stroke as drawn: the floor's
/// curves read as lines within a few ten-thousandths, the post's three
/// decimals.
const NEAR: f64 = 2e-3;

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

/// A piece of a stroke's outline in the plaque's plane.
#[derive(Clone, Copy)]
enum Piece {
    Line([f64; 2], [f64; 2]),
    /// A quadratic curve of the font: its ends and its control point.
    Quad([f64; 2], [f64; 2], [f64; 2]),
}

/// An outline: pieces end to end, or a circle.
#[derive(Clone)]
enum Outline {
    Pieces(Vec<Piece>),
    Circle([f64; 2], f64),
}

fn polygon(points: &[[f64; 2]]) -> Vec<Piece> {
    (0..points.len())
        .map(|i| Piece::Line(points[i], points[(i + 1) % points.len()]))
        .collect()
}

fn shifted(p: [f64; 2], dx: f64) -> [f64; 2] {
    [p[0] + dx, p[1]]
}

/// Where the line through `a` and `b` meets the one through `c` and `d`.
fn meet(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> [f64; 2] {
    let r = [b[0] - a[0], b[1] - a[1]];
    let s = [d[0] - c[0], d[1] - c[1]];
    let t = ((c[0] - a[0]) * s[1] - (c[1] - a[1]) * s[0]) / (r[0] * s[1] - r[1] * s[0]);
    [a[0] + t * r[0], a[1] + t * r[1]]
}

/// The y's stem with its tail, `dx` to the right; with `arm`, the arm's
/// outline taken in at the fork (the whole y as one outline).
fn y_outline(dx: f64, arm: bool) -> Outline {
    let p = |x: f64, y: f64| shifted([x, y], dx);
    let stem_left = ([32.2, 11.0], [39.5, 28.0]);
    let mut pieces = vec![
        Piece::Line(p(27.0, 4.0), p(31.0, 4.0)),
        Piece::Quad(p(31.0, 4.0), p(33.3, 4.3), p(34.0, 7.0)),
        Piece::Line(p(34.0, 7.0), p(43.0, 28.0)),
        Piece::Line(p(43.0, 28.0), p(39.5, 28.0)),
    ];
    if arm {
        let fork = meet(stem_left.0, stem_left.1, [36.0, 14.0], [33.5, 28.0]);
        let foot = meet(stem_left.0, stem_left.1, [34.2, 14.0], [30.0, 28.0]);
        let (fork, foot) = (shifted(fork, dx), shifted(foot, dx));
        pieces.extend([
            Piece::Line(p(39.5, 28.0), fork),
            Piece::Line(fork, p(33.5, 28.0)),
            Piece::Line(p(33.5, 28.0), p(30.0, 28.0)),
            Piece::Line(p(30.0, 28.0), foot),
            Piece::Line(foot, p(32.2, 11.0)),
        ]);
    } else {
        pieces.push(Piece::Line(p(39.5, 28.0), p(32.2, 11.0)));
    }
    pieces.extend([
        Piece::Line(p(32.2, 11.0), p(31.0, 8.0)),
        Piece::Quad(p(31.0, 8.0), p(30.0, 6.3), p(27.0, 6.5)),
        Piece::Line(p(27.0, 6.5), p(27.0, 4.0)),
    ]);
    Outline::Pieces(pieces)
}

/// The plaque's raised strokes by name, in work coordinates.
fn strokes() -> Vec<(&'static str, Outline)> {
    vec![
        ("the round opening", Outline::Circle([6.0, 18.0], 3.0)),
        (
            "the L",
            Outline::Pieces(polygon(&[
                [12.0, 8.0],
                [24.0, 8.0],
                [24.0, 11.0],
                [15.5, 11.0],
                [15.5, 28.0],
                [12.0, 28.0],
            ])),
        ),
        ("the stem and tail of the y", y_outline(0.0, false)),
        (
            "the arm of the y",
            Outline::Pieces(polygon(&[
                [34.2, 14.0],
                [36.0, 14.0],
                [33.5, 28.0],
                [30.0, 28.0],
            ])),
        ),
        ("the whole y", y_outline(20.0, true)),
        (
            "the stem of the i",
            Outline::Pieces(polygon(&[
                [67.0, 4.0],
                [70.5, 4.0],
                [70.5, 20.0],
                [67.0, 20.0],
            ])),
        ),
        ("the dot of the i", Outline::Circle([68.75, 25.5], 2.0)),
    ]
}

/// The quarter circles of the recess's corners: center, start angle.
const CORNERS: [([f64; 2], f64); 4] = [
    ([4.0, 4.0], std::f64::consts::PI),
    ([76.0, 4.0], 1.5 * std::f64::consts::PI),
    ([76.0, 32.0], 0.0),
    ([4.0, 32.0], 0.5 * std::f64::consts::PI),
];

/// The recess: 80 x 36 mm, its corners rounded 4 mm, as lines between the
/// corners (its quarter circles in [`CORNERS`]).
fn recess_lines() -> Vec<([f64; 2], [f64; 2])> {
    vec![
        ([4.0, 0.0], [76.0, 0.0]),
        ([80.0, 4.0], [80.0, 32.0]),
        ([76.0, 36.0], [4.0, 36.0]),
        ([0.0, 32.0], [0.0, 4.0]),
    ]
}

/// A point of the plaque's plane in the model (the work zero at the model
/// origin, 11 mm up).
fn model(p: [f64; 2]) -> [f64; 3] {
    [p[0], p[1], FLOOR_Z]
}

fn circle(center: [f64; 2], radius: f64, start: f64, end: f64, closed: bool) -> Curve3 {
    Curve3::Conic {
        center: model(center),
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: radius,
        minor: radius,
        start,
        end,
        closed,
    }
}

/// The floor face's boundary as the kernel gives it.
fn floor_boundary(face: &str) -> Vec<(EdgeName, Curve3)> {
    let face: FaceName = face.parse().unwrap();
    let edge = EdgeName::new(face.clone(), face);
    let mut curves = Vec::new();
    for (a, b) in recess_lines() {
        curves.push(Curve3::Line {
            start: model(a),
            end: model(b),
        });
    }
    for (center, start) in CORNERS {
        curves.push(circle(
            center,
            4.0,
            start,
            start + 0.5 * std::f64::consts::PI,
            false,
        ));
    }
    for (_, outline) in strokes() {
        match outline {
            Outline::Circle(c, r) => curves.push(circle(c, r, 0.0, std::f64::consts::TAU, true)),
            Outline::Pieces(pieces) => {
                for piece in pieces {
                    curves.push(match piece {
                        Piece::Line(a, b) => Curve3::Line {
                            start: model(a),
                            end: model(b),
                        },
                        Piece::Quad(a, c, b) => Curve3::BSpline {
                            degree: 2,
                            poles: vec![model(a), model(c), model(b)],
                            weights: Vec::new(),
                            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                        },
                    });
                }
            }
        }
    }
    curves.into_iter().map(|c| (edge.clone(), c)).collect()
}

/// The outline as dense points (the curves and circles within a few
/// hundred-thousandths).
fn points_of(outline: &Outline) -> Vec<[f64; 2]> {
    match outline {
        Outline::Circle(c, r) => (0..720)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / 720.0;
                [c[0] + r * a.cos(), c[1] + r * a.sin()]
            })
            .collect(),
        Outline::Pieces(pieces) => {
            let mut out = Vec::new();
            for piece in pieces {
                match *piece {
                    Piece::Line(a, _) => out.push(a),
                    Piece::Quad(a, c, b) => {
                        for i in 0..400 {
                            let t = f64::from(i) / 400.0;
                            let u = 1.0 - t;
                            out.push([
                                u * u * a[0] + 2.0 * u * t * c[0] + t * t * b[0],
                                u * u * a[1] + 2.0 * u * t * c[1] + t * t * b[1],
                            ]);
                        }
                    }
                }
            }
            out
        }
    }
}

/// The recess as dense points.
fn recess_points() -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let lines = recess_lines();
    for (k, (center, start)) in CORNERS.iter().enumerate() {
        for i in 0..90 {
            let a = start + 0.5 * std::f64::consts::PI * f64::from(i) / 90.0;
            out.push([center[0] + 4.0 * a.cos(), center[1] + 4.0 * a.sin()]);
        }
        // The straight side after the corner.
        out.push(lines[k].0);
    }
    out
}

fn distance_to(polygon: &[[f64; 2]], p: [f64; 2]) -> f64 {
    let n = polygon.len();
    (0..n)
        .map(|i| {
            let (a, b) = (polygon[i], polygon[(i + 1) % n]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            let t = if len2 > 0.0 {
                (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1])
        })
        .fold(f64::INFINITY, f64::min)
}

fn contains(polygon: &[[f64; 2]], p: [f64; 2]) -> bool {
    let n = polygon.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            inside = !inside;
        }
    }
    inside
}

/// The plaque: a block 84 x 40 x 10, its top face standing for the
/// recess's floor (its boundary the plaque's outlines), a router with a
/// 2 mm flat end mill, a setup (the stock 1 mm above the block, the work
/// zero at its top's front left corner) and the Pocket of the floor.
fn plaque(order_by_depth: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 84, "height": 40},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
    let top = format!("F2:end({R})");
    doc.kernel()
        .face_boundaries
        .borrow_mut()
        .insert(top.clone(), floor_boundary(&top));
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "router",
            "machine": {
                "name": "Bench router",
                "controller": "grbl",
                "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                            "nose_diameter": 50, "nose_length": 80},
                "max_feed": 5000,
                "rapid_feed": 6000,
                "tool_changer": {"kind": "manual"}
            },
            "tools": {"tools": [
                {"number": 1, "name": "2 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 2,
                 "flute_length": 8, "length": 20,
                 "cutting": {"spindle_rpm": 18000, "feed": 800, "plunge_feed": 200}}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Lettering", "kind": {"type": "pocket"}, "tool": 1,
            "inputs": [{"kind": "face", "body": "F2.b0", "face": top}],
            "depths": {"bottom": -2, "step_down": 1},
            "stepover": 0.8, "stock_to_leave": STOCK, "entry": {"kind": "plunge"},
            "order_by_depth": order_by_depth}}),
    );
    doc
}

/// The preview's moves of the setup's one operation: (kind, from, to,
/// arc center and direction).
type Moved = (String, [f64; 3], [f64; 3], Option<([f64; 2], bool)>);

fn preview(doc: &Document<MockKernel>) -> Vec<Moved> {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let op = &paths["operations"][0];
    assert!(op.get("error").is_none(), "{op}");
    let n = |v: &Value| v.as_f64().unwrap();
    let mut out = Vec::new();
    let mut at: Option<[f64; 3]> = None;
    for m in op["toolpath"]["moves"].as_array().unwrap() {
        let to = [n(&m["to"][0]), n(&m["to"][1]), n(&m["to"][2])];
        let kind = m["kind"].as_str().unwrap().to_owned();
        let arc = (kind == "arc").then(|| {
            (
                [n(&m["center"][0]), n(&m["center"][1])],
                m["ccw"] == json!(true),
            )
        });
        if let Some(from) = at {
            out.push((kind, from, to, arc));
        }
        at = Some(to);
    }
    assert!(!out.is_empty());
    out
}

/// Points along a move every 0.05 mm, an arc on the arc.
fn along(m: &Moved) -> Vec<[f64; 3]> {
    let (_, from, to, arc) = m;
    let mut sweep_of = None;
    if let Some((c, ccw)) = arc {
        let a0 = (from[1] - c[1]).atan2(from[0] - c[0]);
        let mut a1 = (to[1] - c[1]).atan2(to[0] - c[0]);
        if *ccw {
            while a1 <= a0 + 1e-12 {
                a1 += std::f64::consts::TAU;
            }
        } else {
            while a1 >= a0 - 1e-12 {
                a1 -= std::f64::consts::TAU;
            }
        }
        let r = (from[0] - c[0]).hypot(from[1] - c[1]);
        sweep_of = Some((*c, r, a0, a1));
    }
    let length = match sweep_of {
        Some((_, r, a0, a1)) => r * (a1 - a0).abs(),
        None => (to[0] - from[0]).hypot(to[1] - from[1]),
    };
    let n = (length / 0.05).ceil().max(1.0) as usize;
    (0..=n)
        .map(|k| {
            let t = k as f64 / n as f64;
            let z = from[2] + (to[2] - from[2]) * t;
            match sweep_of {
                Some((c, r, a0, a1)) => {
                    let a = a0 + (a1 - a0) * t;
                    [c[0] + r * a.cos(), c[1] + r * a.sin(), z]
                }
                None => [
                    from[0] + (to[0] - from[0]) * t,
                    from[1] + (to[1] - from[1]) * t,
                    z,
                ],
            }
        })
        .collect()
}

/// An outline as dense points with the corners of its box, so that a point
/// far from it is not measured against every one of its pieces.
struct Dense {
    name: &'static str,
    points: Vec<[f64; 2]>,
    lo: [f64; 2],
    hi: [f64; 2],
}

impl Dense {
    fn of(name: &'static str, points: Vec<[f64; 2]>) -> Dense {
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in &points {
            lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            hi = [hi[0].max(p[0]), hi[1].max(p[1])];
        }
        Dense {
            name,
            points,
            lo,
            hi,
        }
    }

    /// Outside the box by more than `wall`: outside the outline and farther
    /// than `wall` from it.
    fn clear_of(&self, p: [f64; 2], wall: f64) -> bool {
        (0..2).any(|k| p[k] < self.lo[k] - wall || p[k] > self.hi[k] + wall)
    }

    /// For the recess, a rectangle with 4 mm corners: inside its box by
    /// more than those and `wall`, so inside it and farther than `wall`
    /// from its outline.
    fn deep_in(&self, p: [f64; 2], wall: f64) -> bool {
        let edge = wall + 4.0;
        (0..2).all(|k| p[k] > self.lo[k] + edge && p[k] < self.hi[k] - edge)
    }
}

/// Whether a point below the top keeps off every stroke and inside the
/// recess, `wall` from all of them: what is wrong, if anything.
fn fault(p: [f64; 3], wall: f64, outlines: &[Dense], recess: &Dense) -> Option<String> {
    let xy = [p[0], p[1]];
    if !recess.deep_in(xy, wall)
        && (!contains(&recess.points, xy) || distance_to(&recess.points, xy) < wall - NEAR)
    {
        return Some(format!("a cut at {p:?} out of the recess or into its wall"));
    }
    for outline in outlines.iter().filter(|o| !o.clear_of(xy, wall)) {
        let name = outline.name;
        if contains(&outline.points, xy) {
            return Some(format!("a cut through {name} at {p:?}"));
        }
        let d = distance_to(&outline.points, xy);
        if d < wall - NEAR {
            return Some(format!("a cut {d} mm from {name} at {p:?}"));
        }
    }
    None
}

fn dense_strokes() -> Vec<Dense> {
    strokes()
        .iter()
        .map(|(name, outline)| Dense::of(name, points_of(outline)))
        .collect()
}

/// The preview: every cutting move below the top, along its whole length,
/// keeps the tool's radius and the stock to leave from every stroke and
/// the recess's wall; every rapid move that goes sideways is above the
/// top; the floor the tool reaches is cleared at the bottom.
fn assert_preview_safe(moves: &[Moved]) {
    let outlines = dense_strokes();
    let recess = Dense::of("the recess", recess_points());
    let wall = RADIUS + STOCK;
    let mut floor: HashMap<(i64, i64), Vec<[f64; 2]>> = HashMap::new();
    let key = |q: [f64; 2]| {
        (
            (q[0] / RADIUS).floor() as i64,
            (q[1] / RADIUS).floor() as i64,
        )
    };
    for m in moves {
        let (kind, from, to, _) = m;
        if kind == "rapid" {
            if (to[0] - from[0]).hypot(to[1] - from[1]) > 1e-9 {
                assert!(
                    from[2] >= -1e-9 && to[2] >= -1e-9,
                    "a rapid from {from:?} to {to:?} below the top"
                );
            }
            continue;
        }
        for p in along(m) {
            if p[2] < -1e-9
                && let Some(why) = fault(p, wall, &outlines, &recess)
            {
                panic!("{why}");
            }
            if (p[2] + 2.0).abs() < 1e-9 {
                floor
                    .entry(key([p[0], p[1]]))
                    .or_default()
                    .push([p[0], p[1]]);
            }
        }
    }
    // Every point of a 0.5 mm grid the tool fits is within its radius of
    // the center's way at the bottom.
    let mut checked = 0;
    for i in 0..=160 {
        for j in 0..=72 {
            let q = [f64::from(i) * 0.5, f64::from(j) * 0.5];
            let in_recess = recess.deep_in(q, RADIUS)
                || (contains(&recess.points, q) && distance_to(&recess.points, q) >= RADIUS);
            let fits = in_recess
                && outlines.iter().all(|o| {
                    o.clear_of(q, RADIUS)
                        || (!contains(&o.points, q) && distance_to(&o.points, q) >= RADIUS)
                });
            if !fits {
                continue;
            }
            checked += 1;
            let (a, b) = key(q);
            let near = (a - 1..=a + 1).any(|x| {
                (b - 1..=b + 1).any(|y| {
                    floor.get(&(x, y)).is_some_and(|v| {
                        v.iter()
                            .any(|c| (c[0] - q[0]).hypot(c[1] - q[1]) <= RADIUS + NEAR)
                    })
                })
            });
            assert!(near, "floor left at {q:?}");
        }
    }
    assert!(checked > 1000, "{checked}");
}

/// The posted program's moves of the operation: (G word, the point after
/// the line), modal axes carried.
fn posted(text: &str) -> Vec<(u32, [f64; 3])> {
    let mut out = Vec::new();
    let mut mode = 0;
    let mut at = [0.0, 0.0, 100.0];
    let mut seen = false;
    for line in text.lines() {
        if line.trim() == "(Lettering)" {
            seen = true;
            continue;
        }
        if !seen || line.starts_with('(') {
            continue;
        }
        let mut moved = false;
        for word in line.split_whitespace() {
            let (Some(letter), Some(value)) = (word.get(..1), word.get(1..)) else {
                continue;
            };
            match (letter, value.parse::<f64>()) {
                ("G", Ok(g)) if [0.0, 1.0, 2.0, 3.0].contains(&g) => mode = g as u32,
                ("X", Ok(v)) => {
                    at[0] = v;
                    moved = true;
                }
                ("Y", Ok(v)) => {
                    at[1] = v;
                    moved = true;
                }
                ("Z", Ok(v)) => {
                    at[2] = v;
                    moved = true;
                }
                _ => {}
            }
        }
        if moved {
            out.push((mode, at));
        }
    }
    assert!(seen, "{text}");
    out
}

/// The posted program: its feed moves end where the preview's do, none
/// through a stroke, no rapid sideways below the top.
fn assert_post_safe(doc: &Document<MockKernel>, moves: &[Moved]) {
    let post = query(doc, json!({"query": "cam_post", "setup": 1}));
    let text = post["text"].as_str().unwrap();
    let ends: Vec<[f64; 3]> = moves.iter().map(|m| m.2).collect();
    let outlines = dense_strokes();
    let recess = Dense::of("the recess", recess_points());
    let mut prev: Option<[f64; 3]> = None;
    let mut feeds = 0;
    for (mode, p) in posted(text) {
        if mode == 0 {
            if let Some(q) = prev
                && (p[0] - q[0]).hypot(p[1] - q[1]) > 1e-9
            {
                assert!(
                    p[2] >= -1e-9 && q[2] >= -1e-9,
                    "a rapid below the top to {p:?}"
                );
            }
        } else {
            feeds += 1;
            assert!(
                ends.iter()
                    .any(|e| (0..3).all(|k| (e[k] - p[k]).abs() <= NEAR)),
                "a posted point not in the preview: {p:?}"
            );
            if p[2] < -NEAR
                && let Some(why) = fault(p, RADIUS + STOCK - NEAR, &outlines, &recess)
            {
                panic!("posted: {why}");
            }
        }
        prev = Some(p);
    }
    assert!(feeds > 100, "{feeds}");
}

/// The reported case through Generate, the preview and the post.
#[test]
fn a_pocket_round_raised_lettering_keeps_every_stroke_from_the_face_to_the_post() {
    for order_by_depth in [false, true] {
        let mut doc = plaque(order_by_depth);
        let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
        let op = &generated["setups"][0]["operations"][0];
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
        let moves = preview(&doc);
        assert_preview_safe(&moves);
        assert_post_safe(&doc, &moves);
    }
}
