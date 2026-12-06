// SPDX-License-Identifier: MIT
//! The other paths that share Project's tolerance far from the sketch's
//! origin (mitcad#3555, a follow-up of mitcad#3422), with the mock kernel.
//! Each at the three placements of `far_projection_3422_tests`: the
//! geometry and the sketch's origin at the design origin; the geometry
//! 215 km away along X (a drawing inserted at its own coordinates and
//! extruded there); the geometry at the origin and the sketch's origin
//! 215 km away (a construction point as its origin). 215 km from the origin
//! the old tolerance was 21.5 mm, a share of that distance: the 10 mm
//! shapes below became one line or one point, and a curve or point beside
//! one projected before was taken for it.
//!
//! - Intersection Curves: a curve's three 10 mm pieces projected along the
//!   sketch's normal come in as three lines (and again, nothing new, with
//!   the warning that they are in the sketch already); where a plane
//!   crosses it, two points 10 mm apart.
//! - Intersect: a 10 x 5 section of a block is its rectangle, and again
//!   nothing new.
//! - The automatic outline of a planar face a sketch is made on: its four
//!   lines, and the face projected again adds nothing.
//! - Project Again: a projected circle whose source became a slot is
//!   projected again as the slot's two arcs and two lines.
//! - The body references that sketch snaps and dimensions materialize
//!   (what `SketchOp::projectBody` sends: a linked `sketch.project` of a
//!   vertex or an edge): two corners 10 mm apart are two points, the edge
//!   between them a line on them, a corner again nothing new, and a
//!   dimension between the corners measures 10 mm.
//! - Project of an earlier sketch: its 10 mm square is four lines, and
//!   again nothing new.
//!
//! The application's own matching of body items to the projections there
//! (`existingProjection`, `projectedLike`) is tested by
//! `app/tests/body_projection_far.cpp`; the reported case with the real
//! kernel by `tools/cli/project-far-origin-test.py`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName, RegionKey, TopoName, VertexName};
use mitcad_model_api::DocumentApi;

/// The reported distance of the geometry from the sketch's origin.
const FAR: f64 = 215_000_000.0;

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

fn text(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_else(|| panic!("not a text: {value}"))
        .to_owned()
}

/// Where the geometry and the sketch's origin are along X.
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
    /// The sketch's x of the model's X = `x` on the geometry.
    fn x(&self, x: f64) -> f64 {
        self.body + x - self.origin
    }
}

/// A new sketch on `plane` (`"xy"`, `"xz"` or a face's `{"face", "body"}`
/// at height `z`) whose origin is at X = `p.origin`: the plane's own origin
/// for none, a construction point there (at `z`) for one away from it.
/// `extra` adds fields to `sketch.create`.
fn new_sketch(
    d: &mut Document<MockKernel>,
    plane: Value,
    z: f64,
    p: Placement,
    extra: Value,
) -> Value {
    let mut create = json!({"cmd": "sketch.create", "plane": plane});
    if p.origin != 0.0 {
        let point = command(
            d,
            json!({"cmd": "add_feature", "def": {"type": "construction_point",
                   "definition": {"type": "fixed", "point": [p.origin, 0.0, z]}}}),
        );
        create["origin"] = json!({"point": text(&point["uid"])});
    }
    if let (Some(fields), Some(more)) = (create.as_object_mut(), extra.as_object()) {
        for (key, value) in more {
            fields.insert(key.clone(), value.clone());
        }
    }
    command(d, create)
}

fn new_sketch_uid(d: &mut Document<MockKernel>, plane: Value, z: f64, p: Placement) -> String {
    text(&new_sketch(d, plane, z, p, json!({}))["uid"])
}

/// Sketch1 (F1) on XY: a `w` x `h` rectangle of free points and lines (p5
/// to p8; c1 along its bottom, c2, c3, c4), its corner at (p.body, `y0`);
/// Extrude1 (F2) of it `height` up. Its region's key.
fn block(
    d: &mut Document<MockKernel>,
    p: Placement,
    w: f64,
    h: f64,
    y0: f64,
    height: f64,
) -> String {
    let (x0, x1, y1) = (p.body, p.body + w, y0 + h);
    command(
        d,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p5", "type": "point", "at": [x0, y0]},
            {"id": "p6", "type": "point", "at": [x1, y0]},
            {"id": "p7", "type": "point", "at": [x1, y1]},
            {"id": "p8", "type": "point", "at": [x0, y1]},
            {"id": "c1", "type": "line", "start": "p5", "end": "p6"},
            {"id": "c2", "type": "line", "start": "p6", "end": "p7"},
            {"id": "c3", "type": "line", "start": "p7", "end": "p8"},
            {"id": "c4", "type": "line", "start": "p8", "end": "p5"}]}}),
    );
    let s = sketch(d, "F1");
    let regions = s["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 1, "{p:?}: {s}");
    let key = text(&regions[0]["key"]);
    let made = command(
        d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": key}],
               "extent": {"type": "distance", "distance": height}, "operation": "new_body"}}),
    );
    assert_eq!(made["uid"], "F2", "{made}");
    key
}

/// The block's top face (at `z`, its region `key`): its name, its edges
/// with their lines and its corners with their places, the corners of the
/// rectangle given in order along its sides c1 to c4.
struct Top {
    face: String,
    edges: Vec<(String, Curve3)>,
    corners: Vec<(String, [f64; 3])>,
}

fn top(key: &str, corners: [[f64; 2]; 4], z: f64) -> Top {
    let region: RegionKey = key.parse().unwrap();
    let face = FaceName::end(FeatureUid(2), region.clone());
    let sides: Vec<FaceName> = region
        .segments()
        .map(|s| FaceName::side(FeatureUid(2), s.clone()))
        .collect();
    assert_eq!(sides.len(), 4, "{key}");
    let at = |c: [f64; 2]| [c[0], c[1], z];
    let edges = (0..4)
        .map(|i| {
            let name = TopoName::Edge(EdgeName::new(face.clone(), sides[i].clone()));
            let line = Curve3::Line {
                start: at(corners[i]),
                end: at(corners[(i + 1) % 4]),
            };
            (name.to_string(), line)
        })
        .collect();
    // Corner k + 1 is where sides k and k + 1 meet.
    let corners = (0..4)
        .map(|i| {
            let faces = [face.clone(), sides[i].clone(), sides[(i + 1) % 4].clone()];
            let name = TopoName::Vertex(VertexName::new(faces).unwrap());
            (name.to_string(), at(corners[(i + 1) % 4]))
        })
        .collect();
    Top {
        face: TopoName::Face(face).to_string(),
        edges,
        corners,
    }
}

/// The mock's geometry of the top face: its boundary, its outline (Project
/// of the face), each edge's line and each corner's point.
fn give_top(d: &Document<MockKernel>, top: &Top) {
    let kernel = d.kernel();
    let edges: Vec<(EdgeName, Curve3)> = top
        .edges
        .iter()
        .map(|(name, line)| match name.parse::<TopoName>().unwrap() {
            TopoName::Edge(edge) => (edge, line.clone()),
            other => panic!("not an edge: {other}"),
        })
        .collect();
    kernel
        .face_boundaries
        .borrow_mut()
        .insert(top.face.clone(), edges);
    *kernel.curves.borrow_mut() = top.edges.iter().map(|(_, c)| c.clone()).collect();
    let mut named = kernel.named_curves.borrow_mut();
    for (name, line) in &top.edges {
        named.insert(name.clone(), line.clone());
    }
    for (name, at) in &top.corners {
        named.insert(name.clone(), Curve3::Point(*at));
    }
}

fn project(d: &mut Document<MockKernel>, request: Value) -> Value {
    let result = command(d, request);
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
    text(
        &of_type(s, "line")
            .into_iter()
            .find(|e| {
                let (p, q) = (xy(&e["geometry"]["start"]), xy(&e["geometry"]["end"]));
                (near(p, a) && near(q, b)) || (near(p, b) && near(q, a))
            })
            .unwrap_or_else(|| panic!("no line {a:?}-{b:?} in {s}"))["id"],
    )
}

/// The id of the `kind` (arc or circle) about `center` of `radius`.
fn round_id(s: &Value, kind: &str, center: [f64; 2], radius: f64) -> String {
    let found: Vec<&Value> = of_type(s, kind)
        .into_iter()
        .filter(|e| {
            near(xy(&e["geometry"]["center"]), center)
                && (e["geometry"]["radius"].as_f64().unwrap() - radius).abs() <= 1e-6
        })
        .collect();
    assert_eq!(found.len(), 1, "{kind} at {center:?} r {radius} in {s}");
    text(&found[0]["id"])
}

/// The id of the point at `at`; there is exactly one.
fn point_id(s: &Value, at: [f64; 2]) -> String {
    let found: Vec<&Value> = of_type(s, "point")
        .into_iter()
        .filter(|e| near(xy(&e["at"]), at))
        .collect();
    assert_eq!(found.len(), 1, "one point at {at:?} in {s}");
    text(&found[0]["id"])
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

fn points(s: &Value) -> usize {
    of_type(s, "point").len()
}

fn records(s: &Value) -> usize {
    s["projections"].as_array().map_or(0, Vec::len)
}

fn made(result: &Value) -> Vec<String> {
    result["entities"]
        .as_array()
        .map(|e| e.iter().map(text).collect())
        .unwrap_or_default()
}

/// The warning of a curve left out as in the sketch already (in
/// `warnings` the agents' text, "c5 is in the sketch already: not
/// projected again", mitcad#1612).
fn says_in_the_sketch_already(result: &Value) -> bool {
    result["warnings"].as_array().is_some_and(|w| {
        w.iter().any(|w| {
            w.as_str()
                .is_some_and(|w| w.contains("is in the sketch already: not projected again"))
        })
    })
}

/// The same projection again: nothing new, with the warning.
fn again_adds_nothing(d: &mut Document<MockKernel>, request: Value, what: &str) {
    let again = project(d, request);
    assert_eq!(again["entities"], json!([]), "{what}: {again}");
    assert!(says_in_the_sketch_already(&again), "{what}: {again}");
}

/// Sketch1 (F1) on XZ and Sketch2 (F2) on XY, a line each, and
/// IntersectionCurve1 (F3) of them, whose curve the mock gives as `pieces`.
fn curve_feature(pieces: Vec<Curve3>) -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    *d.kernel().crossing.borrow_mut() = Some(pieces);
    for plane in ["xz", "xy"] {
        command(
            &mut d,
            json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": plane, "entities": [
                {"id": "p1", "type": "point", "at": [0, 10]},
                {"id": "p2", "type": "point", "at": [20, 10]},
                {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}}),
        );
    }
    let curve = command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "intersection_curve",
               "first": {"sketch": "F1", "curves": ["c3"]},
               "second": {"sketch": "F2", "curves": ["c3"]}}}),
    );
    assert_eq!(curve["uid"], "F3", "{curve}");
    let status = d.status(FeatureUid(3)).cloned();
    assert!(status.as_ref().is_some_and(|s| s.is_ok()), "{status:?}");
    d
}

#[test]
fn an_intersection_curve_far_from_the_origin_keeps_its_pieces_and_crossings() {
    for p in PLACEMENTS {
        // Three 10 mm pieces on XY at X = p.body: up the left side, across,
        // and down the right side.
        let at = |x: f64, y: f64| [p.body + x, y, 0.0];
        let pieces = vec![
            Curve3::Line {
                start: at(0.0, -5.0),
                end: at(0.0, 5.0),
            },
            Curve3::Line {
                start: at(0.0, 5.0),
                end: at(10.0, 5.0),
            },
            Curve3::Line {
                start: at(10.0, 5.0),
                end: at(10.0, -5.0),
            },
        ];
        let expected = [
            ([p.x(0.0), -5.0], [p.x(0.0), 5.0]),
            ([p.x(0.0), 5.0], [p.x(10.0), 5.0]),
            ([p.x(10.0), 5.0], [p.x(10.0), -5.0]),
        ];
        for linked in [true, false] {
            let what = format!("{p:?}, linked {linked}");
            let mut d = curve_feature(pieces.clone());
            // Along the normal of a sketch on XY: the three lines.
            let f = new_sketch_uid(&mut d, json!("xy"), 0.0, p);
            let request = json!({"cmd": "sketch.project", "sketch": f,
                                 "source": {"feature": "F3"}, "linked": linked});
            project(&mut d, request.clone());
            let s = sketch(&d, &f);
            assert_lines(&s, &expected);
            assert_eq!(points(&s), 4, "{what}: {s}");
            assert_eq!(records(&s), usize::from(linked), "{what}: {s}");
            again_adds_nothing(&mut d, request, &what);
            let s = sketch(&d, &f);
            assert_lines(&s, &expected);
            assert_eq!(points(&s), 4, "{what}: {s}");

            // Where a sketch on XZ (Y = 0) crosses it: two points 10 mm
            // apart, and again nothing new.
            let g = new_sketch_uid(&mut d, json!("xz"), 0.0, p);
            let request = json!({"cmd": "sketch.project", "sketch": g,
                                 "source": {"feature": "F3"}, "linked": linked,
                                 "section": true});
            project(&mut d, request.clone());
            let s = sketch(&d, &g);
            assert_lines(&s, &[]);
            assert_eq!(points(&s), 2, "{what}: {s}");
            point_id(&s, [p.x(0.0), 0.0]);
            point_id(&s, [p.x(10.0), 0.0]);
            let again = project(&mut d, request);
            assert_eq!(again["entities"], json!([]), "{what}: {again}");
            assert_eq!(points(&sketch(&d, &g)), 2, "{what}");
        }
    }
}

#[test]
fn an_intersect_of_a_face_far_from_the_origin_is_its_rectangle_and_comes_once() {
    for p in PLACEMENTS {
        for linked in [true, false] {
            let what = format!("{p:?}, linked {linked}");
            let mut d = Document::new(MockKernel::default());
            // A 10 x 10 block 5 high across Y = 0: a sketch on XZ (x = X,
            // y = -Z) cuts it in a 10 x 5 rectangle (the mock's section is
            // where the plane cuts the body's bounds).
            let key = block(&mut d, p, 10.0, 10.0, -5.0, 5.0);
            let face = format!("F2:end({key})");
            let f = new_sketch_uid(&mut d, json!("xz"), 0.0, p);
            let request = json!({"cmd": "sketch.project", "sketch": f, "source": face,
                                 "body": "F2.b0", "linked": linked, "section": true});
            project(&mut d, request.clone());
            let (l, r) = (p.x(0.0), p.x(10.0));
            let expected = [
                ([l, 0.0], [r, 0.0]),
                ([r, 0.0], [r, -5.0]),
                ([r, -5.0], [l, -5.0]),
                ([l, -5.0], [l, 0.0]),
            ];
            let s = sketch(&d, &f);
            assert_lines(&s, &expected);
            assert_eq!(points(&s), 4, "{what}: {s}");
            assert_eq!(records(&s), usize::from(linked), "{what}: {s}");
            again_adds_nothing(&mut d, request, &what);
            let s = sketch(&d, &f);
            assert_lines(&s, &expected);
            assert_eq!(points(&s), 4, "{what}: {s}");
        }
    }
}

#[test]
fn a_face_outline_far_from_the_origin_is_its_four_lines_and_comes_once() {
    for p in PLACEMENTS {
        let what = format!("{p:?}");
        let mut d = Document::new(MockKernel::default());
        let key = block(&mut d, p, 60.0, 40.0, 0.0, 20.0);
        let b = p.body;
        let t = top(
            &key,
            [[b, 0.0], [b + 60.0, 0.0], [b + 60.0, 40.0], [b, 40.0]],
            20.0,
        );
        give_top(&d, &t);
        // A sketch made on the top face with its outline (x = X, y = Y).
        let made = new_sketch(
            &mut d,
            json!({"face": t.face, "body": "F2.b0"}),
            20.0,
            p,
            json!({"project_face": true}),
        );
        assert!(
            made["projected"].as_array().is_some_and(|e| e.len() >= 4),
            "{what}: {made}"
        );
        let f = text(&made["uid"]);
        let (l, r) = (p.x(0.0), p.x(60.0));
        let expected = [
            ([l, 0.0], [r, 0.0]),
            ([r, 0.0], [r, 40.0]),
            ([r, 40.0], [l, 40.0]),
            ([l, 40.0], [l, 0.0]),
        ];
        let s = sketch(&d, &f);
        assert_lines(&s, &expected);
        assert_eq!(points(&s), 4, "{what}: {s}");
        // The face projected again (linked, as its outline is): nothing new.
        let request = json!({"cmd": "sketch.project", "sketch": f, "source": t.face,
                             "body": "F2.b0", "linked": true});
        again_adds_nothing(&mut d, request, &what);
        let s = sketch(&d, &f);
        assert_lines(&s, &expected);
        assert_eq!(points(&s), 4, "{what}: {s}");
        assert_eq!(s["warnings"], json!([]), "{what}: {s}");
    }
}

/// An arc on the top face (z = 20), counter-clockwise from `start` to `end`
/// (radians).
fn arc(center: [f64; 2], radius: f64, start: f64, end: f64) -> Curve3 {
    Curve3::Conic {
        center: [center[0], center[1], 20.0],
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: radius,
        minor: radius,
        start,
        end,
        closed: false,
    }
}

fn top_line(a: [f64; 2], b: [f64; 2]) -> Curve3 {
    Curve3::Line {
        start: [a[0], a[1], 20.0],
        end: [b[0], b[1], 20.0],
    }
}

#[test]
fn project_again_far_from_the_origin_gives_the_slot_its_arcs_and_lines() {
    use std::f64::consts::{FRAC_PI_2, TAU};
    for p in PLACEMENTS {
        let what = format!("{p:?}");
        let mut d = Document::new(MockKernel::default());
        let key = block(&mut d, p, 60.0, 40.0, 0.0, 20.0);
        let face = format!("F2:end({key})");
        let f = new_sketch_uid(&mut d, json!({"face": face, "body": "F2.b0"}), 20.0, p);
        // A circle of radius 5 about (30, 20) on the block, projected linked.
        let b = p.body;
        let mut circle = arc([b + 30.0, 20.0], 5.0, 0.0, TAU);
        if let Curve3::Conic { closed, .. } = &mut circle {
            *closed = true;
        }
        *d.kernel().curves.borrow_mut() = vec![circle];
        project(
            &mut d,
            json!({"cmd": "sketch.project", "sketch": f, "source": face, "body": "F2.b0",
                   "linked": true}),
        );
        let s = sketch(&d, &f);
        let projected = round_id(&s, "circle", [p.x(30.0), 20.0], 5.0);
        // The source becomes a slot round the same place, its arcs' centres
        // 10 mm apart: the circle finds nothing like it there.
        *d.kernel().curves.borrow_mut() = vec![
            top_line([b + 25.0, 15.0], [b + 35.0, 15.0]),
            arc([b + 35.0, 20.0], 5.0, -FRAC_PI_2, FRAC_PI_2),
            top_line([b + 35.0, 25.0], [b + 25.0, 25.0]),
            arc([b + 25.0, 20.0], 5.0, FRAC_PI_2, 3.0 * FRAC_PI_2),
        ];
        let recomputed = command(&mut d, json!({"cmd": "recompute", "all": true}));
        assert_eq!(recomputed["error"], Value::Null, "{what}: {recomputed}");
        let s = sketch(&d, &f);
        assert_eq!(
            s["projections"][0]["unfollowed"],
            json!([projected]),
            "{what}: {s}"
        );
        let again = command(
            &mut d,
            json!({"cmd": "sketch.project_again", "sketch": f, "projection": projected}),
        );
        assert_eq!(again["error"], Value::Null, "{what}: {again}");
        // The slot: its two arcs 10 mm apart and its two lines, each where it
        // is; nothing held the circle, so it went.
        let s = sketch(&d, &f);
        round_id(&s, "arc", [p.x(25.0), 20.0], 5.0);
        round_id(&s, "arc", [p.x(35.0), 20.0], 5.0);
        line_id(&s, [p.x(25.0), 15.0], [p.x(35.0), 15.0]);
        line_id(&s, [p.x(35.0), 25.0], [p.x(25.0), 25.0]);
        let curves = s["entities"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["type"] != "point")
            .count();
        assert_eq!(curves, 4, "{what}: {s}");
        assert!(of_type(&s, "circle").is_empty(), "{what}: {s}");
        assert_eq!(s["projections"][0].get("unfollowed"), None, "{what}: {s}");
    }
}

#[test]
fn body_references_of_snaps_and_dimensions_far_from_the_origin_stay_apart() {
    for p in PLACEMENTS {
        let what = format!("{p:?}");
        let mut d = Document::new(MockKernel::default());
        // A 10 x 10 block 20 high; a sketch on its top face, where a drawing
        // tool snaps to its corners and the Dimension tool picks them.
        let key = block(&mut d, p, 10.0, 10.0, 0.0, 20.0);
        let b = p.body;
        let t = top(
            &key,
            [[b, 0.0], [b + 10.0, 0.0], [b + 10.0, 10.0], [b, 10.0]],
            20.0,
        );
        give_top(&d, &t);
        let f = new_sketch_uid(&mut d, json!({"face": t.face, "body": "F2.b0"}), 20.0, p);
        // As SketchOp::projectBody sends them: linked, by the source's name.
        let reference = |source: &str| {
            json!({"cmd": "sketch.project", "sketch": f, "source": source, "body": "F2.b0",
                   "linked": true})
        };
        // The corners where sides c1 and c2, and c2 and c3, meet: (10, 0) and
        // (10, 10), 10 mm apart. Each its own point.
        let (first, second) = (&t.corners[0], &t.corners[1]);
        let a = project(&mut d, reference(&first.0));
        let a = made(&a);
        let c = project(&mut d, reference(&second.0));
        let c = made(&c);
        assert_eq!(a.len(), 1, "{what}: {a:?}");
        assert_eq!(c.len(), 1, "{what}: {c:?}");
        assert_ne!(a, c, "{what}");
        let s = sketch(&d, &f);
        assert_eq!(point_id(&s, [p.x(10.0), 0.0]), a[0], "{what}: {s}");
        assert_eq!(point_id(&s, [p.x(10.0), 10.0]), c[0], "{what}: {s}");
        // The edge between them (side c2's top edge): a line on those
        // points, no new point.
        let edge = &t.edges[1];
        project(&mut d, reference(&edge.0));
        let s = sketch(&d, &f);
        assert_lines(&s, &[([p.x(10.0), 0.0], [p.x(10.0), 10.0])]);
        assert_eq!(points(&s), 2, "{what}: {s}");
        // The first corner again (a second snap on it): nothing new.
        let again = project(&mut d, reference(&first.0));
        assert_eq!(again["entities"], json!([]), "{what}: {again}");
        // A dimension between the two corners measures 10 mm.
        let dimension = command(
            &mut d,
            json!({"cmd": "sketch.add_dimension", "sketch": f,
                   "dimension": {"type": "distance", "a": a[0], "b": c[0]}, "driven": true}),
        );
        let id = text(&dimension["dimensions"][0]);
        let s = sketch(&d, &f);
        let measured = s["dimensions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|k| k["id"] == id.as_str())
            .unwrap_or_else(|| panic!("no {id} in {s}"))["measured"]
            .as_f64()
            .unwrap();
        assert!((measured - 10.0).abs() <= 1e-6, "{what}: {measured} in {s}");
        assert_eq!(points(&s), 2, "{what}: {s}");
        assert_eq!(of_type(&s, "line").len(), 1, "{what}: {s}");
    }
}

#[test]
fn an_earlier_sketch_far_from_the_origin_is_projected_whole_and_once() {
    for p in PLACEMENTS {
        for linked in [true, false] {
            let what = format!("{p:?}, linked {linked}");
            let mut d = Document::new(MockKernel::default());
            // Sketch1 (F1) on XY: a 10 mm square of free points and lines, its
            // corner at (p.body, 0).
            let (x0, x1) = (p.body, p.body + 10.0);
            command(
                &mut d,
                json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
                    {"id": "p1", "type": "point", "at": [x0, 0.0]},
                    {"id": "p2", "type": "point", "at": [x1, 0.0]},
                    {"id": "p3", "type": "point", "at": [x1, 10.0]},
                    {"id": "p4", "type": "point", "at": [x0, 10.0]},
                    {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
                    {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
                    {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
                    {"id": "c8", "type": "line", "start": "p4", "end": "p1"}]}}),
            );
            let f = new_sketch_uid(&mut d, json!("xy"), 0.0, p);
            let request = json!({"cmd": "sketch.project", "sketch": f,
                                 "source": {"sketch": "F1"}, "linked": linked});
            project(&mut d, request.clone());
            let (l, r) = (p.x(0.0), p.x(10.0));
            let expected = [
                ([l, 0.0], [r, 0.0]),
                ([r, 0.0], [r, 10.0]),
                ([r, 10.0], [l, 10.0]),
                ([l, 10.0], [l, 0.0]),
            ];
            let s = sketch(&d, &f);
            assert_lines(&s, &expected);
            assert_eq!(points(&s), 4, "{what}: {s}");
            // Linked, each curve its own projection.
            assert_eq!(records(&s), if linked { 4 } else { 0 }, "{what}: {s}");
            again_adds_nothing(&mut d, request, &what);
            let s = sketch(&d, &f);
            assert_lines(&s, &expected);
            assert_eq!(points(&s), 4, "{what}: {s}");
        }
    }
}
