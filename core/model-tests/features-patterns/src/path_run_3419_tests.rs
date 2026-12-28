// SPDX-License-Identifier: MIT
//! Where a Pattern on Path's copies run along a closed chain of a body's
//! edges (mitcad#3419): the preview's `path_run` gives the path's point at
//! Start Point, the way the copies go (against the path with Flip), each
//! element's point on the path and where the path first bends, so that
//! the panel shows where the run starts and whether it reaches the bend.
//! With the mock kernel: a block whose four top edges are a rounded outline
//! (two straight runs of 40 mm joined by half circles of radius 10), an
//! extrusion joined to it as the original, Adjust and Path Direction as a
//! reported design had them (30 copies 4 mm apart). The same outline
//! standing upright: the copies coming back along its other straight run
//! turn about the outline's normal, not about the design's Z.

use std::f64::consts::PI;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::{def, extrude, num, side};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

/// The outline's straight runs and its half circles' radius (mm).
const LINE: f64 = 40.0;
const RADIUS: f64 = 10.0;

/// The plane the outline lies in: its point (0, 0) and its x and y axes.
#[derive(Clone, Copy)]
struct Plane {
    origin: [f64; 3],
    u: [f64; 3],
    v: [f64; 3],
}

/// On the block's top (z = 20), as the design has it.
const ON_TOP: Plane = Plane {
    origin: [0.0, 0.0, 20.0],
    u: [1.0, 0.0, 0.0],
    v: [0.0, 1.0, 0.0],
};

/// Standing upright in the XZ plane: its normal is the design's -Y.
const UPRIGHT: Plane = Plane {
    origin: [0.0, 0.0, 0.0],
    u: [1.0, 0.0, 0.0],
    v: [0.0, 0.0, 1.0],
};

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

impl Plane {
    fn vector(self, x: f64, y: f64) -> [f64; 3] {
        std::array::from_fn(|i| x * self.u[i] + y * self.v[i])
    }

    fn at(self, x: f64, y: f64) -> [f64; 3] {
        let d = self.vector(x, y);
        std::array::from_fn(|i| self.origin[i] + d[i])
    }

    fn normal(self) -> [f64; 3] {
        cross(self.u, self.v)
    }
}

fn length() -> f64 {
    2.0 * LINE + 2.0 * PI * RADIUS
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn preview(doc: &mut Document<MockKernel>, command: &Value) -> Value {
    serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap()
}

fn point(value: &Value) -> [f64; 3] {
    std::array::from_fn(|i| {
        value[i]
            .as_f64()
            .unwrap_or_else(|| panic!("a point: {value}"))
    })
}

fn assert_near(at: [f64; 3], expected: [f64; 3], tolerance: f64, what: &str) {
    assert!(
        (0..3).all(|i| (at[i] - expected[i]).abs() < tolerance),
        "{what}: {at:?}, expected {expected:?}"
    );
}

/// The block's four top edges, over c1 to c4 (the outline's bottom run,
/// its right half circle, its top run and its left half circle).
fn outline_edges(doc: &Document<MockKernel>) -> [EdgeName; 4] {
    let block: FeatureUid = "F2".parse().unwrap();
    let top = doc
        .body_shape("F2.b0".parse().unwrap())
        .expect("the block")
        .faces
        .iter()
        .find(|f| f.to_string().starts_with("F2:end("))
        .cloned()
        .expect("the block's top");
    std::array::from_fn(|i| EdgeName::new(side(block, 1, i), top.clone()))
}

/// The edges' curves on the mock kernel in `plane`, each running on from
/// the one before counter-clockwise: (0, 0) to (40, 0), round (40, 10) to
/// (40, 20), back to (0, 20), round (0, 10) to (0, 0); and with `chained`
/// the four as one tangent chain.
fn give_curves(kernel: &MockKernel, edges: &[EdgeName; 4], plane: Plane, chained: bool) {
    let arc = |center: [f64; 2], start: f64| Curve3::Conic {
        center: plane.at(center[0], center[1]),
        normal: plane.normal(),
        x_axis: plane.u,
        major: RADIUS,
        minor: RADIUS,
        start,
        end: start + PI,
        closed: false,
    };
    let mut named = kernel.named_curves.borrow_mut();
    named.insert(
        edges[0].to_string(),
        Curve3::Line {
            start: plane.at(0.0, 0.0),
            end: plane.at(LINE, 0.0),
        },
    );
    named.insert(edges[1].to_string(), arc([LINE, RADIUS], -PI / 2.0));
    named.insert(
        edges[2].to_string(),
        Curve3::Line {
            start: plane.at(LINE, 2.0 * RADIUS),
            end: plane.at(0.0, 2.0 * RADIUS),
        },
    );
    named.insert(edges[3].to_string(), arc([0.0, RADIUS], PI / 2.0));
    if chained {
        *kernel.tangent_edge_chains.borrow_mut() =
            vec![edges.iter().map(ToString::to_string).collect()];
    }
}

/// The outline's point (x, y) in its plane and the angle of its direction
/// from x at arc length `s` from (0, 0), round it again past its length.
fn along(s: f64) -> ([f64; 2], f64) {
    let half = PI * RADIUS;
    let s = s.rem_euclid(length());
    if s <= LINE {
        return ([s, 0.0], 0.0);
    }
    let s = s - LINE;
    if s <= half {
        let a = s / RADIUS;
        return ([LINE + RADIUS * a.sin(), RADIUS - RADIUS * a.cos()], a);
    }
    let s = s - half;
    if s <= LINE {
        return ([LINE - s, 2.0 * RADIUS], PI);
    }
    let a = (s - LINE) / RADIUS;
    ([-RADIUS * a.sin(), RADIUS + RADIUS * a.cos()], PI + a)
}

fn on_path(plane: Plane, s: f64) -> [f64; 3] {
    let ([x, y], _) = along(s);
    plane.at(x, y)
}

/// Where Path Direction takes `original` for the element at `to` of a run
/// from `from`: turned about the outline's normal through its point at
/// `from` as the direction turns, and moved with that point to the one at
/// `to`.
fn carried(plane: Plane, original: [f64; 3], from: f64, to: f64) -> [f64; 3] {
    let (_, a0) = along(from);
    let (_, a1) = along(to);
    let (p0, p1) = (on_path(plane, from), on_path(plane, to));
    let d: [f64; 3] = std::array::from_fn(|i| original[i] - p0[i]);
    let (x, y, n) = (dot(d, plane.u), dot(d, plane.v), dot(d, plane.normal()));
    let (sin, cos) = (a1 - a0).sin_cos();
    let turned = plane.vector(cos * x - sin * y, sin * x + cos * y);
    let normal = plane.normal();
    std::array::from_fn(|i| p1[i] + turned[i] + n * normal[i])
}

/// The block (Sketch1 F1, Extrude1 F2: 120 x 90 x 20 from (-30, -30), so
/// that every copy stands over it) and Extrude2 (F4 on Sketch2 F3): a
/// circle of radius 3 about (10, 0), on the outline 10 mm from its start,
/// extruded up to the block's top and joined to it; the outline's edges
/// in `plane`.
fn design(plane: Plane, chained: bool) -> (Document<MockKernel>, [EdgeName; 4]) {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [-30.0, -30.0], &num(120.0), &num(90.0))
        .unwrap()
        .region;
    let block = doc
        .add_feature(&extrude(sketch, &[&region], 20.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let top = FaceName::end(block, region);
    let circle_sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let circle = doc
        .add_circle(circle_sketch, [10.0, 0.0], &num(3.0))
        .unwrap()
        .region;
    let boss = add(
        &mut doc,
        json!({"type": "extrude", "profiles": [{"sketch": circle_sketch, "region": circle}],
               "extent": {"type": "to_object",
                          "object": {"type": "face", "body": "F2.b0", "face": top.to_string()}},
               "operation": "join", "participants": ["F2.b0"]}),
    );
    assert_eq!(status(&doc, boss), FeatureStatus::Ok);
    let edges = outline_edges(&doc);
    give_curves(doc.kernel(), &edges, plane, chained);
    (doc, edges)
}

/// Pattern on Path of Extrude2 along `path` (edge names) with the
/// report's options: Adjust, Spacing, One Direction, `quantity` copies
/// 4 mm apart, Path Direction; `start_point` and `flip` added when given.
fn pattern(
    path: &[String],
    tangent_chain: bool,
    quantity: u32,
    start_point: Option<[f64; 3]>,
    flip: bool,
) -> Value {
    let mut value = json!({"type": "path_pattern",
           "objects": {"type": "features", "features": ["F4"]},
           "path": {"body": "F2.b0", "edges": path},
           "quantity": quantity, "distance": 4, "distance_type": "spacing",
           "along_path": true, "compute": "adjust"});
    if !tangent_chain {
        value["tangent_chain"] = json!(false);
    }
    if let Some(p) = start_point {
        value["start_point"] = json!(p);
    }
    if flip {
        value["flip"] = json!(true);
    }
    value
}

fn names(edges: &[EdgeName]) -> Vec<String> {
    edges.iter().map(ToString::to_string).collect()
}

/// Element `i`'s transform (rows of the preview's `elements`) applied to
/// `p`.
fn moved(preview: &Value, i: usize, p: [f64; 3]) -> [f64; 3] {
    let rows = &preview["elements"][i];
    std::array::from_fn(|r| {
        let row: Vec<f64> = (0..4)
            .map(|c| rows[r][c].as_f64().expect("a matrix entry"))
            .collect();
        row[0] * p[0] + row[1] * p[1] + row[2] * p[2] + row[3]
    })
}

/// A preview's run along the outline in `plane` from arc length `s0` the
/// way of `sign`, `quantity` elements, the path's first bend `bend` mm on.
struct Run {
    plane: Plane,
    s0: f64,
    sign: f64,
    quantity: usize,
    bend: f64,
}

/// Checks a preview's run: its start, direction and points, each
/// element's transform taking the start to its point and a point off the
/// path (and with `dots` the original's dot) where Path Direction carries
/// it, turned through the bend, and with `dots` each copy's dot there.
fn check_run(shown: &Value, run: &Run, dots: bool, what: &str) {
    let Run {
        plane,
        s0,
        sign,
        quantity,
        bend,
    } = *run;
    assert_eq!(shown["status"], "ok", "{what}: {shown}");
    let found = &shown["path_run"];
    assert!(found.is_object(), "{what}: no path run: {shown}");
    let start = point(&found["start"]);
    assert_near(start, on_path(plane, s0), 1e-6, &format!("{what}: start"));
    let (_, heading) = along(s0);
    let direction = plane.vector(sign * heading.cos(), sign * heading.sin());
    assert_near(
        point(&found["direction"]),
        direction,
        1e-6,
        &format!("{what}: direction"),
    );
    assert!(
        (found["start_length"].as_f64().unwrap() - s0).abs() < 1e-6,
        "{what}: {found}"
    );
    assert!(
        (found["length"].as_f64().unwrap() - length()).abs() < 1e-6,
        "{what}: {found}"
    );
    assert_eq!(found["closed"], true, "{what}: {found}");
    // The first bend: where the path has turned a tenth of a degree, a few
    // micrometres into the half circle.
    let first = &found["bend"];
    assert!(
        (first["distance"].as_f64().expect("a bend") - bend).abs() < 0.05,
        "{what}: bend {first}, expected {bend} mm on"
    );
    assert_near(
        point(&first["point"]),
        on_path(plane, s0 + sign * bend),
        0.05,
        &format!("{what}: bend point"),
    );

    let points = found["points"].as_array().expect("the run's points");
    assert_eq!(points.len(), quantity, "{what}: {found}");
    // The run's end: the last element's point; one way only, no other end.
    let span = 4.0 * (quantity - 1) as f64;
    assert_near(
        point(&found["end"]),
        on_path(plane, s0 + sign * span),
        1e-6,
        &format!("{what}: end"),
    );
    assert!(found.get("back").is_none(), "{what}: {found}");
    let probe = [12.0, 7.0, 3.0];
    for (i, at) in points.iter().enumerate() {
        let s = s0 + sign * 4.0 * i as f64;
        assert_near(
            point(at),
            on_path(plane, s),
            1e-6,
            &format!("{what}: point {i}"),
        );
        // The transforms on their own: the start to the element's point, a
        // point beside the path turned with it.
        assert_near(
            moved(shown, i, start),
            on_path(plane, s),
            1e-6,
            &format!("{what}: start {i}"),
        );
        assert_near(
            moved(shown, i, probe),
            carried(plane, probe, s0, s),
            1e-6,
            &format!("{what}: transform {i}"),
        );
    }
    if !dots {
        return;
    }
    // Each copy's dot (its copy as Adjust built it) where its transform
    // takes the original's, turned with the path past the bend.
    let dots = shown["element_points"].as_array().expect("the dots");
    assert_eq!(dots.len(), quantity, "{what}: {shown}");
    let original = point(&dots[0]);
    for (i, dot) in dots.iter().enumerate() {
        let s = s0 + sign * 4.0 * i as f64;
        assert_near(
            point(dot),
            carried(plane, original, s0, s),
            1e-4,
            &format!("{what}: dot {i}"),
        );
    }
}

/// The report's settings with the four edges picked from the bottom run on
/// and Start Point 0: the run starts at the first picked edge's start (not
/// at the original, 10 mm on) and goes its way, 116 mm, so it reaches the
/// right half circle 40 mm on and its copies, each carried as the start
/// is, turn round it and come back along the top run.
#[test]
fn the_run_starts_at_the_first_picked_edge_and_turns_through_the_bend() {
    let (mut doc, edges) = design(ON_TOP, false);
    let value = pattern(&names(&edges), false, 30, None, false);
    let shown = preview(&mut doc, &json!({"cmd": "add_feature", "def": value}));
    let run = Run {
        plane: ON_TOP,
        s0: 0.0,
        sign: 1.0,
        quantity: 30,
        bend: LINE,
    };
    check_run(&shown, &run, true, "four edges");
    // Preview and OK agree.
    let uid = add(&mut doc, value.clone());
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let edited = preview(
        &mut doc,
        &json!({"cmd": "edit_feature", "uid": uid, "def": value}),
    );
    // Equal, not near: one definition run by one computation twice.
    assert_eq!(edited["path_run"], shown["path_run"], "{edited}");
    assert_eq!(
        edited["element_points"], shown["element_points"],
        "{edited}"
    );
}

/// Start Point aligned with the original on the bottom run (10 mm on),
/// and then with Flip: forwards the bend is 30 mm on, backwards 10 mm on
/// (the left half circle), and the copies go round the bend either way.
#[test]
fn start_point_and_flip_move_where_the_run_starts_and_its_way() {
    let (mut doc, edges) = design(ON_TOP, false);
    let at = Some(ON_TOP.at(10.0, 0.0));
    let shown = preview(
        &mut doc,
        &json!({"cmd": "add_feature", "def": pattern(&names(&edges), false, 30, at, false)}),
    );
    let forwards = Run {
        plane: ON_TOP,
        s0: 10.0,
        sign: 1.0,
        quantity: 30,
        bend: 30.0,
    };
    check_run(&shown, &forwards, true, "start on the original");
    let flipped = preview(
        &mut doc,
        &json!({"cmd": "add_feature", "def": pattern(&names(&edges), false, 30, at, true)}),
    );
    let backwards = Run {
        sign: -1.0,
        bend: 10.0,
        ..forwards
    };
    check_run(&flipped, &backwards, true, "flipped");
}

/// A run that ends before the bend: 8 copies 4 mm apart from the start of
/// the top run span 28 mm of its 40, so they stand in a straight row; the
/// run's last point lies short of the bend the preview reports.
#[test]
fn a_run_short_of_the_bend_stays_straight_and_says_where_the_bend_is() {
    let (mut doc, edges) = design(ON_TOP, false);
    let s0 = LINE + PI * RADIUS;
    let shown = preview(
        &mut doc,
        &json!({"cmd": "add_feature",
                "def": pattern(&names(&edges), false, 8, Some(on_path(ON_TOP, s0)), false)}),
    );
    let run = Run {
        plane: ON_TOP,
        s0,
        sign: 1.0,
        quantity: 8,
        bend: LINE,
    };
    check_run(&shown, &run, true, "short run");
    let found = &shown["path_run"];
    let last = point(&found["points"][7]);
    let bend = point(&found["bend"]["point"]);
    assert!(
        last[0] - bend[0] > 11.9,
        "the run ends before the bend: {found}"
    );
    // No copy is turned: each moved straight along the top run.
    for i in 0..8 {
        let p = moved(&shown, i, [0.0, 0.0, 0.0]);
        let q = moved(&shown, i, [1.0, 0.0, 0.0]);
        assert_near(
            [q[0] - p[0], q[1] - p[1], q[2] - p[2]],
            [1.0, 0.0, 0.0],
            1e-9,
            &format!("copy {i} not turned"),
        );
    }
}

/// Direction Type Symmetric: the run goes both ways from Start Point, its
/// end the way of the path and its other end back from there.
#[test]
fn a_symmetric_run_has_two_ends() {
    let (mut doc, edges) = design(ON_TOP, false);
    let mut value = pattern(&names(&edges), false, 5, Some(ON_TOP.at(10.0, 0.0)), false);
    value["symmetric"] = json!(true);
    let shown = preview(&mut doc, &json!({"cmd": "add_feature", "def": value}));
    assert_eq!(shown["status"], "ok", "{shown}");
    let found = &shown["path_run"];
    assert_near(point(&found["start"]), on_path(ON_TOP, 10.0), 1e-6, "start");
    assert_near(
        point(&found["direction"]),
        [1.0, 0.0, 0.0],
        1e-9,
        "direction",
    );
    assert_near(point(&found["end"]), on_path(ON_TOP, 18.0), 1e-6, "end");
    assert_near(
        point(&found["back"]),
        on_path(ON_TOP, 2.0),
        1e-6,
        "other end",
    );
}

/// The outline standing upright: the copies that come back along its top
/// run, their direction opposite to the start's, turn half round about
/// the outline's normal (the design's Y), staying in the outline's plane,
/// as those round the half circle before them do. (A pattern of the body,
/// whose copies are bodies of their own wherever they go.)
#[test]
fn copies_coming_back_along_an_upright_outline_turn_about_its_normal() {
    let (mut doc, edges) = design(UPRIGHT, false);
    let mut value = pattern(&names(&edges), false, 30, None, false);
    value["objects"] = json!({"type": "bodies", "bodies": ["F2.b0"]});
    value
        .as_object_mut()
        .expect("a definition")
        .remove("compute");
    let shown = preview(&mut doc, &json!({"cmd": "add_feature", "def": value}));
    let run = Run {
        plane: UPRIGHT,
        s0: 0.0,
        sign: 1.0,
        quantity: 30,
        bend: LINE,
    };
    check_run(&shown, &run, false, "upright");
    // Element 20 (80 mm on) is on the top run, going the other way: a
    // point 5 mm in front of the outline stays in front of it.
    let p = moved(&shown, 20, [0.0, -5.0, 0.0]);
    assert!(
        (p[1] + 5.0).abs() < 1e-6,
        "turned out of the outline's plane: {p:?}"
    );
}

/// Tangent Chain with the bottom run picked alone brings the other three
/// edges, and the run is the one of the four picked explicitly: the same
/// start, way, points and bend. Saved and opened again, the pattern keeps
/// the edge picked and its Start Point and Flip, and its edit shows the
/// same run.
#[test]
fn tangent_chain_gives_the_run_of_the_four_edges_and_it_reopens_the_same() {
    let (mut explicit, edges) = design(ON_TOP, false);
    let at = Some(ON_TOP.at(10.0, 0.0));
    let four = preview(
        &mut explicit,
        &json!({"cmd": "add_feature", "def": pattern(&names(&edges), false, 30, at, true)}),
    );
    let (mut doc, _) = design(ON_TOP, true);
    let value = pattern(&names(&edges[..1]), true, 30, at, true);
    let chained = preview(&mut doc, &json!({"cmd": "add_feature", "def": value}));
    let run = Run {
        plane: ON_TOP,
        s0: 10.0,
        sign: -1.0,
        quantity: 30,
        bend: 10.0,
    };
    check_run(&chained, &run, true, "tangent chain");
    // Equal, not near: the chain is the same four edges, so the run comes
    // from the same computation; the same below for the reopened pattern.
    assert_eq!(chained["path_run"], four["path_run"], "{chained}");
    assert_eq!(
        chained["element_points"], four["element_points"],
        "{chained}"
    );

    let uid = add(&mut doc, value.clone());
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let json = doc.to_json();
    let mut opened = Document::from_json(&json, MockKernel::default()).unwrap();
    give_curves(opened.kernel(), &edges, ON_TOP, true);
    opened.recompute();
    assert_eq!(status(&opened, uid), FeatureStatus::Ok);
    let answer: Value = serde_json::from_str(
        &opened
            .query(&json!({"query": "feature", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap();
    let kept = &answer["def"];
    assert_eq!(kept["path"]["edges"], json!(names(&edges[..1])), "{answer}");
    assert!(
        kept.get("tangent_chain").is_none_or(|v| v == true),
        "{answer}"
    );
    assert_eq!(kept["start_point"], json!(ON_TOP.at(10.0, 0.0)), "{answer}");
    assert_eq!(kept["flip"], true, "{answer}");
    let reopened = preview(
        &mut opened,
        &json!({"cmd": "edit_feature", "uid": uid, "def": value}),
    );
    assert_eq!(reopened["path_run"], chained["path_run"], "{reopened}");
    assert_eq!(
        reopened["element_points"], chained["element_points"],
        "{reopened}"
    );
}
