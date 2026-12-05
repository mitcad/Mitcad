// SPDX-License-Identifier: MIT
//! Project far from the sketch's origin (mitcad#3422, GitHub
//! mitcad/Mitcad#1155), with the mock kernel's round faces and named
//! edge curves. Three placements: the body and the sketch's origin at the
//! design origin; the body 215 km away along X (a drawing inserted at its
//! own coordinates and extruded there); the body at the origin and the
//! sketch's origin 215 km away (a construction point as its origin). In
//! each:
//!
//! - a bore seen from the side is its rectangle: the two rims and the two
//!   silhouettes 16 mm apart (215 km away they were one silhouette);
//! - the same projection again adds nothing and says the curves are in
//!   the sketch already, linked or not;
//! - a linked outline follows a radius change, the same entities moved;
//! - the side edges of an extrusion picked one at a time each come in as
//!   their line, and one that lies on a line already projected is that
//!   line (215 km away a side edge 10 mm from another was taken for it).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::{MockKernel, RoundFace};
use mitcad_model::topo::TopoName;
use mitcad_model_api::DocumentApi;

/// The reported distance of the geometry from the sketch's origin.
const FAR: f64 = 215_000_000.0;

const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    let query = json!({"query": "sketch", "uid": uid}).to_string();
    serde_json::from_str(&doc.query(&query).unwrap()).unwrap()
}

/// Where the body and the sketch's origin are along X.
#[derive(Debug, Clone, Copy)]
struct Placement {
    body: f64,
    origin: f64,
}

const PLACEMENTS: [Placement; 3] = [
    Placement {
        body: 0.0,
        origin: 0.0,
    },
    Placement {
        body: -FAR,
        origin: 0.0,
    },
    Placement {
        body: 0.0,
        origin: FAR,
    },
];

impl Placement {
    /// The sketch's x of the model's X = `x` on the body.
    fn x(&self, x: f64) -> f64 {
        self.body + x - self.origin
    }
}

/// The face of the block over c3, which the tests make a bore.
fn bore() -> String {
    "F2:side(c3[c2,c4])"
        .parse::<TopoName>()
        .unwrap()
        .to_string()
}

/// The block's side edge where its sides over `a` and `b` meet.
fn side_edge(a: &str, b: &str) -> String {
    format!("E{{F2:side({a})|F2:side({b})}}")
        .parse::<TopoName>()
        .unwrap()
        .to_string()
}

/// A 60 x 40 block 20 high (F1, F2).
fn block() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40}),
    );
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": REGION}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    d
}

/// A block whose face [`bore`] is a bore 16 mm across and 50 long along
/// Z, its axis at X = `p.body`.
fn bored(p: Placement) -> Document<MockKernel> {
    let d = block();
    let round = RoundFace::cylinder([p.body, 0.0, 0.0], 8.0, 50.0, [0.0, -1.0, 0.0]);
    d.kernel().round_faces.borrow_mut().insert(bore(), round);
    d
}

/// A new sketch on XZ (x = X, y = -Z) whose origin is at X = `p.origin`
/// (the plane's own origin for none, a construction point there for one
/// above it).
fn side_sketch(d: &mut Document<MockKernel>, p: Placement) -> String {
    let made = if p.origin <= 0.0 {
        command(d, json!({"cmd": "sketch.create", "plane": "xz"}))
    } else {
        let point = command(
            d,
            json!({"cmd": "add_feature", "def": {"type": "construction_point",
                   "definition": {"type": "fixed", "point": [p.origin, 0.0, 0.0]}}}),
        );
        command(
            d,
            json!({"cmd": "sketch.create", "plane": "xz",
                   "origin": {"point": point["uid"].as_str().unwrap()}}),
        )
    };
    made["uid"].as_str().unwrap().to_owned()
}

fn project(d: &mut Document<MockKernel>, sketch: &str, source: &str, linked: bool) -> Value {
    let result = command(
        d,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": source, "body": "F2.b0",
               "linked": linked}),
    );
    assert_eq!(result["error"], Value::Null, "{result}");
    result
}

fn of_type<'a>(s: &'a Value, kind: &str) -> Vec<&'a Value> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == kind)
        .collect()
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

/// Within a micrometre, wherever it is.
fn near(p: [f64; 2], q: [f64; 2]) -> bool {
    (p[0] - q[0]).abs() <= 1e-6 && (p[1] - q[1]).abs() <= 1e-6
}

/// The id of the line from `a` to `b` (either way round).
fn line_id(s: &Value, a: [f64; 2], b: [f64; 2]) -> String {
    of_type(s, "line")
        .into_iter()
        .find(|e| {
            let (p, q) = (xy(&e["geometry"]["start"]), xy(&e["geometry"]["end"]));
            (near(p, a) && near(q, b)) || (near(p, b) && near(q, a))
        })
        .unwrap_or_else(|| panic!("no line {a:?}-{b:?} in {s}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The sketch's curves are exactly these lines.
fn assert_lines(s: &Value, expected: &[([f64; 2], [f64; 2])]) {
    for (a, b) in expected {
        line_id(s, *a, *b);
    }
    let curves = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] != "point")
        .count();
    assert_eq!(curves, expected.len(), "{s}");
}

/// The bore's rectangle of `radius` in the sketch: its rims at y = 0 and
/// -50, its silhouettes `radius` on each side of its axis.
fn rectangle(p: Placement, radius: f64) -> Vec<([f64; 2], [f64; 2])> {
    let (l, r) = (p.x(-radius), p.x(radius));
    vec![
        ([l, 0.0], [r, 0.0]),
        ([l, -50.0], [r, -50.0]),
        ([l, 0.0], [l, -50.0]),
        ([r, 0.0], [r, -50.0]),
    ]
}

fn mentions(result: &Value, text: &str) -> bool {
    result["warnings"].as_array().is_some_and(|w| {
        w.iter()
            .any(|w| w.as_str().is_some_and(|w| w.contains(text)))
    })
}

#[test]
fn a_bore_seen_from_the_side_far_from_the_origin_is_its_rectangle_and_comes_once() {
    for p in PLACEMENTS {
        for linked in [true, false] {
            let mut d = bored(p);
            let f = side_sketch(&mut d, p);
            project(&mut d, &f, &bore(), linked);
            let s = sketch(&d, &f);
            assert_lines(&s, &rectangle(p, 8.0));
            // The four corners, shared.
            assert_eq!(of_type(&s, "point").len(), 4, "{p:?}: {s}");
            let records = s["projections"].as_array().map_or(0, Vec::len);
            assert_eq!(records, usize::from(linked), "{p:?}: {s}");
            // The same again: nothing new, and the warning says why (in
            // `warnings` the agents' text, "c5 is in the sketch already: not
            // projected again", mitcad#1612).
            let again = project(&mut d, &f, &bore(), linked);
            assert_eq!(
                again["entities"],
                json!([]),
                "{p:?}, linked {linked}: {again}"
            );
            assert!(
                mentions(&again, "is in the sketch already: not projected again"),
                "{p:?}, linked {linked}: {again}"
            );
            let s = sketch(&d, &f);
            assert_lines(&s, &rectangle(p, 8.0));
            assert_eq!(of_type(&s, "point").len(), 4, "{p:?}: {s}");
            let records = s["projections"].as_array().map_or(0, Vec::len);
            assert_eq!(records, usize::from(linked), "{p:?}: {s}");
        }
    }
}

#[test]
fn a_linked_bore_outline_far_from_the_origin_follows_its_radius() {
    for p in PLACEMENTS {
        let mut d = bored(p);
        let f = side_sketch(&mut d, p);
        project(&mut d, &f, &bore(), true);
        let s = sketch(&d, &f);
        let silhouette = line_id(&s, [p.x(-8.0), 0.0], [p.x(-8.0), -50.0]);
        let rim = line_id(&s, [p.x(-8.0), 0.0], [p.x(8.0), 0.0]);
        // The bore made 12 mm in radius, and the model computed again.
        let round = d.kernel().round_faces.borrow()[&bore()];
        d.kernel().round_faces.borrow_mut().insert(
            bore(),
            RoundFace {
                radius: 12.0,
                top_radius: 12.0,
                ..round
            },
        );
        let changed = command(
            &mut d,
            json!({"cmd": "set_parameter", "name": "d1", "value": 80}),
        );
        assert_eq!(changed["error"], Value::Null, "{changed}");
        let s = sketch(&d, &f);
        assert_lines(&s, &rectangle(p, 12.0));
        // The same entities, moved.
        let moved = line_id(&s, [p.x(-12.0), 0.0], [p.x(-12.0), -50.0]);
        assert_eq!(moved, silhouette, "{p:?}: {s}");
        assert_eq!(
            line_id(&s, [p.x(-12.0), 0.0], [p.x(12.0), 0.0]),
            rim,
            "{p:?}: {s}"
        );
        assert_eq!(s["warnings"], json!([]), "{p:?}: {s}");
        assert_eq!(s["projections"][0].get("unmatched"), None, "{p:?}: {s}");
    }
}

#[test]
fn side_edges_picked_one_at_a_time_far_from_the_origin_each_come_in() {
    // A 10 x 10 extrusion 20 high: its side edges at its corners (X = 0
    // and 10 on the body, Y = 0 and 10), seen from the side two by two on
    // one line.
    let sides = ["c1[c4,c2]", "c2[c1,c3]", "c3[c2,c4]", "c4[c3,c1]"];
    let corners = [(10.0, 0.0), (10.0, 10.0), (0.0, 10.0), (0.0, 0.0)];
    for p in PLACEMENTS {
        for linked in [true, false] {
            let mut d = block();
            let mut edges = Vec::new();
            for (k, (x, y)) in corners.into_iter().enumerate() {
                let name = side_edge(sides[k], sides[(k + 1) % 4]);
                d.kernel().named_curves.borrow_mut().insert(
                    name.clone(),
                    Curve3::Line {
                        start: [p.body + x, y, 0.0],
                        end: [p.body + x, y, 20.0],
                    },
                );
                edges.push(name);
            }
            let f = side_sketch(&mut d, p);
            // The edges at X = 10 and X = 0, 10 mm apart: each its line.
            for edge in [&edges[0], &edges[2]] {
                let made = project(&mut d, &f, edge, linked);
                assert!(!mentions(&made, "in the sketch already"), "{p:?}: {made}");
            }
            // The other two lie on those lines: those lines.
            for edge in [&edges[1], &edges[3]] {
                let made = project(&mut d, &f, edge, linked);
                assert!(mentions(&made, "in the sketch already"), "{p:?}: {made}");
            }
            let s = sketch(&d, &f);
            assert_lines(
                &s,
                &[
                    ([p.x(10.0), 0.0], [p.x(10.0), -20.0]),
                    ([p.x(0.0), 0.0], [p.x(0.0), -20.0]),
                ],
            );
            assert_eq!(of_type(&s, "point").len(), 4, "{p:?}: {s}");
        }
    }
}
