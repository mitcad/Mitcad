// SPDX-License-Identifier: MIT
//! A circle or an arc seen tilted is picked and marked on the ellipse the
//! view draws (mitcad#6148), on the mock kernel: on an isometric view and
//! on a front view of a face that leans to it, a hover anywhere on the
//! drawn rim of a hole of radius 20 mm on paper picks the hole's circle and
//! marks the ellipse, an arc only where it is drawn, and a point on the
//! long axis inside picks nothing of it. A diameter keeps its value and
//! its place along the long axis; a note's arrow stands on the rim clicked.

use std::f64::consts::{FRAC_1_SQRT_2, PI, TAU};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

const FRONT: u64 = 1;
const ISO: u64 = 2;

/// Every rim's radius: 20 mm on paper at 1:1.
const RADIUS: f64 = 20.0;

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

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The part's round edges by their names.
struct Edges {
    /// A hole's rim in the top face.
    hole: String,
    /// Half a circle in the bottom face, on the side of its centre towards
    /// +x -y (the lower half on the isometric view).
    half: String,
    /// A hole's rim in a face that leans 45 degrees to the front view.
    leaning: String,
}

/// A 100 x 100 x 80 block with a drawing on A2, [`FRONT`] and [`ISO`] at
/// 1:1, whose view draws the block's box and the round edges.
fn part() -> (Document<MockKernel>, Edges) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 100, "height": 100},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 80}, "operation": "new_body"}},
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
    assert!(names.len() > 3, "{names:?}");
    // Each circle's centre, its plane's axes and its angles.
    let up = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let lean = [[1.0, 0.0, 0.0], [0.0, FRAC_1_SQRT_2, -FRAC_1_SQRT_2]];
    let rounds = [
        ([50.0, 50.0, 80.0], up, 0.0, TAU),
        ([50.0, 50.0, 0.0], up, -0.75 * PI, 0.25 * PI),
        ([50.0, 30.0, 40.0], lean, 0.0, TAU),
    ];
    let at = |(center, [x, y], ..): &([f64; 3], [[f64; 3]; 2], f64, f64), t: f64| -> [f64; 3] {
        let (s, c) = t.sin_cos();
        std::array::from_fn(|k| center[k] + RADIUS * (c * x[k] + s * y[k]))
    };
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        let mut drawn = doc.kernel().drawn_curves.borrow_mut();
        for (name, round) in names.iter().zip(&rounds) {
            let (center, [x, y], from, to) = *round;
            curves.insert(
                name.clone(),
                CurveGeometry::Circle {
                    center,
                    normal: [
                        x[1] * y[2] - x[2] * y[1],
                        x[2] * y[0] - x[0] * y[2],
                        x[0] * y[1] - x[1] * y[0],
                    ],
                    radius: RADIUS,
                    start: at(round, from),
                    end: if to - from < TAU {
                        at(round, to)
                    } else {
                        at(round, from)
                    },
                },
            );
            drawn.push(
                (0..=360)
                    .map(|i| at(round, from + (to - from) * f64::from(i) / 360.0))
                    .collect(),
            );
        }
        // The other edges far from what the views show.
        for (k, name) in names.iter().enumerate().skip(rounds.len()) {
            let x = 900.0 + 5.0 * k as f64;
            curves.insert(
                name.clone(),
                CurveGeometry::Line {
                    start: [x, 0.0, 900.0],
                    end: [x + 1.0, 0.0, 900.0],
                },
            );
        }
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A2"}));
    for (direction, at) in [("front", [120, 150]), ("iso", [400, 250])] {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
                   "direction": direction, "at": at, "scale": "1:1"}),
        );
    }
    let name = |i: usize| names[i].clone();
    (
        doc,
        Edges {
            hole: name(0),
            half: name(1),
            leaning: name(2),
        },
    )
}

/// What a hover at a sheet point picks.
fn hover(doc: &Document<MockKernel>, view: u64, at: [f64; 2]) -> Value {
    query(
        doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": view, "at": at}),
    )
}

/// Where a view draws an edge's centre on the sheet.
fn center(doc: &Document<MockKernel>, view: u64, name: &str) -> [f64; 2] {
    let answer = query(
        doc,
        json!({"query": "drawing_pick", "drawing": "D1", "view": view,
               "pick": {"body": "F2.b0", "edge": name, "point": "center"}}),
    );
    point(&answer["at"])
}

/// A point of the ellipse about `c` whose long axis is level: `t` from its
/// right end, its half height `minor`; `out` further from the centre.
fn on_ellipse(c: [f64; 2], minor: f64, t: f64, out: f64) -> [f64; 2] {
    let (s, x) = t.sin_cos();
    let d = [RADIUS * x, minor * s];
    let k = 1.0 + out / d[0].hypot(d[1]);
    [c[0] + d[0] * k, c[1] + d[1] * k]
}

/// That an answer picks the whole edge `name` as a circle and marks the
/// ellipse about `c` with its lines' pen: every point of the mark on it.
fn assert_marked(answer: &Value, name: &str, c: [f64; 2], minor: f64, closed: bool) {
    assert_eq!(answer["pick"]["edge"], name, "{answer}");
    assert!(answer["pick"].get("point").is_none(), "{answer}");
    assert_eq!(answer["seen"], "circle", "{answer}");
    assert!(answer.get("edge_on").is_none(), "{answer}");
    let items = answer["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{answer}");
    assert_eq!(items[0]["closed"], closed, "{answer}");
    assert_eq!(items[0]["pen"], "thick", "{answer}");
    let mark = items[0]["polyline"].as_array().unwrap();
    assert!(mark.len() > 16, "{answer}");
    for p in mark.iter().map(point) {
        let on = ((p[0] - c[0]) / RADIUS).hypot((p[1] - c[1]) / minor);
        assert!((on - 1.0).abs() < 1e-9, "{p:?} off the ellipse: {on}");
    }
}

/// That a hover anywhere on a whole rim picks and marks it, and none on the
/// long axis inside it does.
fn assert_picked_all_round(doc: &Document<MockKernel>, view: u64, name: &str, minor: f64) {
    let c = center(doc, view, name);
    for i in 0..24 {
        let t = TAU * f64::from(i) / 24.0;
        for out in [-1.0, 0.0, 1.0] {
            let answer = hover(doc, view, on_ellipse(c, minor, t, out));
            assert_marked(&answer, name, c, minor, true);
        }
    }
    for along in [-12.0, -6.0, 6.0, 12.0] {
        let answer = hover(doc, view, [c[0] + along, c[1]]);
        assert_ne!(answer["pick"]["edge"], name, "{along}: {answer}");
    }
}

#[test]
fn a_hover_anywhere_on_a_holes_rim_on_an_isometric_view_picks_and_marks_it() {
    let (doc, edges) = part();
    assert_picked_all_round(&doc, ISO, &edges.hole, RADIUS / 3f64.sqrt());
}

#[test]
fn a_hover_anywhere_on_the_rim_of_a_hole_in_a_leaning_face_picks_and_marks_it() {
    let (doc, edges) = part();
    assert_picked_all_round(&doc, FRONT, &edges.leaning, RADIUS * FRAC_1_SQRT_2);
    // The hole of the top face lies along the line of sight there: the
    // straight line it was.
    let c = center(&doc, FRONT, &edges.hole);
    let front = hover(&doc, FRONT, [c[0] + 7.0, c[1]]);
    assert_eq!(front["pick"]["edge"], edges.hole.as_str(), "{front}");
    assert_eq!(front["edge_on"], true, "{front}");
    assert!(front["items"][0].get("line").is_some(), "{front}");
}

#[test]
fn a_tilted_arc_is_picked_only_where_it_is_drawn() {
    let (doc, edges) = part();
    let minor = RADIUS / 3f64.sqrt();
    let c = center(&doc, ISO, &edges.half);
    // Its lower half on the sheet, clear of its ends, which are points.
    for i in 1..12 {
        let at = on_ellipse(c, minor, -PI * f64::from(i) / 12.0, 0.0);
        assert_marked(&hover(&doc, ISO, at), &edges.half, c, minor, false);
        let missing = on_ellipse(c, minor, PI * f64::from(i) / 12.0, 0.0);
        if missing[1] - c[1] > 6.0 {
            let answer = hover(&doc, ISO, missing);
            assert_ne!(answer["pick"]["edge"], edges.half.as_str(), "{answer}");
        }
    }
    // Its mark runs from one end to the other, on the lower half alone.
    let answer = hover(&doc, ISO, on_ellipse(c, minor, -PI / 2.0, 0.0));
    let mark: Vec<[f64; 2]> = answer["items"][0]["polyline"]
        .as_array()
        .unwrap()
        .iter()
        .map(point)
        .collect();
    let ends = [mark[0], mark[mark.len() - 1]];
    assert!((distance(ends[0], ends[1]) - 2.0 * RADIUS).abs() < 1e-6);
    assert!(mark.iter().all(|p| p[1] <= c[1] + 1e-6), "{mark:?}");
}

#[test]
fn a_diameter_keeps_its_place_and_a_notes_arrow_stands_on_the_rim() {
    let (mut doc, edges) = part();
    let minor = RADIUS / 3f64.sqrt();
    let c = center(&doc, ISO, &edges.hole);
    let rim = on_ellipse(c, minor, 1.2, 0.0);
    let add = |doc: &mut Document<MockKernel>, kind: &str, more: Value| {
        let mut add = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": ISO,
                             "type": kind, "picks": [rim]});
        add.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        command(doc, add)["annotation"].as_u64().unwrap()
    };
    // Auto on the rim: the hole's diameter.
    let dimension = add(&mut doc, "dimension", json!({"at": [c[0], c[1] + 60.0]}));
    let note = add(&mut doc, "note", json!({"text": "REAM"}));

    let sheet = query(&doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone();
    let of = |list: &str, id: Value| {
        sheet[list]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["id"] == id)
            .cloned()
            .unwrap_or_else(|| panic!("no {id} in {list}"))
    };
    let entry = of("annotations", json!(dimension));
    assert_eq!(entry["type"], "diameter", "{entry}");
    assert!((entry["value"].as_f64().unwrap() - 2.0 * RADIUS).abs() < 1e-9);
    // Its extension lines start over the ends of the long axis, and nothing
    // of it reaches past them sideways but its arrows' line.
    let group = of("groups", json!(format!("A{dimension}")));
    let ends: Vec<[f64; 2]> = group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item.get("line"))
        .flat_map(|line| [point(&line[0]), point(&line[1])])
        .collect();
    for x in [c[0] - RADIUS, c[0] + RADIUS] {
        let level = ends
            .iter()
            .filter(|p| (p[0] - x).abs() < 1e-6)
            .map(|p| p[1])
            .fold(f64::INFINITY, f64::min);
        assert!(
            level >= c[1] - 1e-6 && level < c[1] + 5.0,
            "no extension line from {x}, {}: {ends:?}",
            c[1]
        );
    }

    let group = of("groups", json!(format!("A{note}")));
    let arrow = group["items"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|item| item.get("fill"))
        .unwrap_or_else(|| panic!("no arrowhead: {group}"));
    let tip = point(&arrow[0]);
    assert!(distance(tip, rim) < 1e-6, "{tip:?}, want {rim:?}");
}
