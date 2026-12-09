// SPDX-License-Identifier: MIT
//! Composite Curve (mitcad#3866, GitHub mitcad/Mitcad#1327) with the mock
//! kernel: the report's examples (a sketch line, a Blend Curve and a body
//! edge swept along end to end; a Pipe route from two perpendicular
//! sketches; edges of two bodies as a point's and a plane's path; a Helix
//! Curve with a straight sketch leg), a free edge of a surface body and its
//! whole opening with Chain Selection, a nested Composite Curve, pick
//! orders with an interior piece first, Reverse of an open and a closed
//! chain, Chain Selection within a 3D sketch reaching a curve twice, the
//! refusals with their places, a source edited and deleted, the design
//! file, the preview's readout, and a 3D Equation Curve's crossing checked
//! through the composite as through the curve itself.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::datum::{Datum, SurfaceGeometry};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::notice::{FeatureError, NoticePlace, user_text_leaks};
use mitcad_model::testing::{MockKernel, RoundFace};
use mitcad_model::topo::TopoName;
use mitcad_model_api::DocumentApi;

/// Box1's edge along X at y = 0, z = 0, from (0, 0, 0) to its length.
const EDGE_A: &str = "E{F1:bottom|F1:side0}";

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(uid(feature)).cloned().expect("recomputed")
}

fn ok(doc: &Document<MockKernel>, feature: &str) {
    let now = status(doc, feature);
    assert_eq!(now, FeatureStatus::Ok, "{feature}: {now:?}");
}

fn failure(doc: &Document<MockKernel>, feature: &str) -> FeatureError {
    match status(doc, feature) {
        FeatureStatus::Failed(error) => error,
        other => panic!("expected a failure of {feature}, got {other:?}"),
    }
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

/// A 3D sketch on XY with one line, c3, from `a` to `b`.
fn line_sketch(a: [f64; 3], b: [f64; 3]) -> Value {
    json!({"type": "spatial_sketch", "support": "xy",
           "points": [{"id": "p1", "at": a}, {"id": "p2", "at": b}],
           "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}]})
}

/// A composite curve of these picks.
fn composite(picks: Value) -> Value {
    json!({"type": "composite_curve", "curves": picks})
}

/// A box on XY at `corner`, `length` along X, 10 wide and 10 high.
fn box_def(corner: [f64; 2], length: f64) -> Value {
    json!({"type": "box", "plane": "xy", "corner": corner, "length": length,
           "width": 10, "height": 10, "operation": "new_body"})
}

/// A kernel whose boxes' edges lie on their bounds, as `curves_of` gives
/// them too.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.box_edge_curves.set(true);
    kernel
}

/// The curve's pieces' ends in order along it.
fn ends(doc: &Document<MockKernel>, feature: &str) -> Vec<([f64; 3], [f64; 3])> {
    doc.feature_curve(uid(feature))
        .expect("a curve")
        .iter()
        .map(|p| ends_of(&p.curve))
        .collect()
}

fn ends_of(curve: &Curve3) -> ([f64; 3], [f64; 3]) {
    match curve {
        Curve3::Line { start, end } => (*start, *end),
        Curve3::BSpline { poles, .. } => (poles[0], poles[poles.len() - 1]),
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
        } => {
            let y = [
                axis[1] * x_axis[2] - axis[2] * x_axis[1],
                axis[2] * x_axis[0] - axis[0] * x_axis[2],
                axis[0] * x_axis[1] - axis[1] * x_axis[0],
            ];
            let at = |t: f64| -> [f64; 3] {
                std::array::from_fn(|k| {
                    center[k]
                        + radius * (t.cos() * x_axis[k] + t.sin() * y[k])
                        + pitch * t / std::f64::consts::TAU * axis[k]
                })
            };
            (at(*start), at(*end))
        }
        other => panic!("unexpected piece {other:?}"),
    }
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= 1e-6)
}

/// The pieces' ends as a set: each piece by its two ends, the lower
/// first, sorted, so that two chains of the same geometry compare equal
/// whichever way they run.
fn geometry(chain: &[([f64; 3], [f64; 3])]) -> Vec<[i64; 6]> {
    let round = |p: [f64; 3]| p.map(|v| (v * 1e4).round() as i64);
    let mut set: Vec<[i64; 6]> = chain
        .iter()
        .map(|(a, b)| {
            let (a, b) = (round(*a), round(*b));
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]
        })
        .collect();
    set.sort_unstable();
    set
}

/// The newest kernel spec that starts with `start`.
fn spec(doc: &Document<MockKernel>, start: &str) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with(start))
        .cloned()
        .unwrap_or_else(|| panic!("no spec {start}: {:?}", doc.kernel().specs.borrow()))
}

/// Box1 (F1): x 0 to 20, y and z 0 to 10. 3DSketch1 (F2): a line from
/// (-10, 0, 0) to (-10, 10, 0). BlendCurve1 (F3) from the line's end to
/// the start of Box1's edge along X at y = 0, z = 0, the origin. The
/// report's first example.
fn line_blend_edge() -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    assert_eq!(add(&mut doc, box_def([0.0, 0.0], 20.0)), "F1");
    assert_eq!(
        add(&mut doc, line_sketch([-10.0, 0.0, 0.0], [-10.0, 10.0, 0.0])),
        "F2"
    );
    assert_eq!(
        add(
            &mut doc,
            json!({"type": "blend_curve",
                   "first": {"curve": {"sketch": "F2", "curve": "c3"}, "end": "end"},
                   "second": {"curve": {"body": "F1.b0", "edge": EDGE_A}, "end": "start"}})
        ),
        "F3"
    );
    ok(&doc, "F3");
    doc
}

/// The line, the blend and the edge as picks, in that order.
fn three_picks() -> [Value; 3] {
    [
        json!({"sketch": "F2", "curve": "c3"}),
        json!({"feature": "F3"}),
        json!({"body": "F1.b0", "edge": EDGE_A}),
    ]
}

#[test]
fn a_sweep_covers_a_sketch_line_a_blend_curve_and_an_edge_end_to_end() {
    let mut doc = line_blend_edge();
    let [line, blend, edge] = three_picks();
    assert_eq!(add(&mut doc, composite(json!([line, blend, edge]))), "F4");
    ok(&doc, "F4");
    let curve = doc.feature_curve(uid("F4")).expect("a curve");
    let names: Vec<&str> = curve.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["F4:curve1", "F4:curve2", "F4:curve3"]);
    // From the line's free end, along the line, the blend and the edge,
    // each piece as its source has it.
    let chain = ends(&doc, "F4");
    assert!(near(chain[0].0, [-10.0, 0.0, 0.0]), "{chain:?}");
    assert!(near(chain[0].1, [-10.0, 10.0, 0.0]), "{chain:?}");
    assert!(near(chain[1].1, [0.0; 3]), "{chain:?}");
    assert!(near(chain[2].1, [20.0, 0.0, 0.0]), "{chain:?}");
    assert_eq!(
        doc.feature_curve(uid("F4")).unwrap()[1].curve,
        doc.feature_curve(uid("F3")).unwrap()[0].curve,
        "the blend's piece is kept as it is"
    );
    // The feature curves list it; it is a curve feature.
    let listed = query(&doc, json!({"query": "feature_curves"}));
    assert!(listed.to_string().contains("CompositeCurve1"), "{listed}");

    // Sketch1 (F5) on XZ: a 4 mm circle where the chain starts, swept
    // along all three pieces (Sweep1, F6).
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xz"}));
    let circle = command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F5", "center": [-10, 0], "diameter": 4}),
    );
    let region = circle["region"].as_str().unwrap().to_owned();
    let sweep = add(
        &mut doc,
        json!({"type": "sweep", "profiles": [{"sketch": "F5", "region": region}],
               "path": {"feature": "F4"}, "operation": "new_body"}),
    );
    assert_eq!(sweep, "F6");
    ok(&doc, "F6");
    let swept = spec(&doc, "sweep F6 ");
    assert!(
        swept.starts_with("sweep F6 path F4:curve1,F4:curve2,F4:curve3 "),
        "{swept}"
    );
    // A Pipe along it takes the whole chain too.
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": "F4"}, "size": 2, "operation": "new_body"}),
    );
    ok(&doc, &pipe);
    let piped = spec(&doc, &format!("pipe {pipe} "));
    assert!(
        piped.starts_with(&format!("pipe {pipe} path F4:curve1,F4:curve2,F4:curve3 ")),
        "{piped}"
    );
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

#[test]
fn any_pick_order_gives_the_same_chain_started_by_the_first_pick() {
    let mut doc = line_blend_edge();
    let [line, blend, edge] = three_picks();
    let reference = add(
        &mut doc,
        composite(json!([line.clone(), blend.clone(), edge.clone()])),
    );
    let reference = ends(&doc, &reference);
    // The blend first, an interior piece: along its own direction, from
    // the line's free end.
    let interior = add(
        &mut doc,
        composite(json!([blend.clone(), edge.clone(), line.clone()])),
    );
    ok(&doc, &interior);
    let chain = ends(&doc, &interior);
    assert_eq!(geometry(&chain), geometry(&reference));
    assert!(near(chain[0].0, [-10.0, 0.0, 0.0]), "{chain:?}");
    // The edge first, which ends the chain: from its free end, back.
    let last = add(
        &mut doc,
        composite(json!([edge.clone(), line.clone(), blend.clone()])),
    );
    ok(&doc, &last);
    let chain = ends(&doc, &last);
    assert_eq!(geometry(&chain), geometry(&reference));
    assert!(near(chain[0].0, [20.0, 0.0, 0.0]), "{chain:?}");
    assert!(near(chain[2].1, [-10.0, 0.0, 0.0]), "{chain:?}");
    // Reverse of an open chain swaps its ends.
    let reversed = add(
        &mut doc,
        json!({"type": "composite_curve", "curves": [line, blend, edge], "reversed": true}),
    );
    ok(&doc, &reversed);
    let chain = ends(&doc, &reversed);
    assert_eq!(geometry(&chain), geometry(&reference));
    assert!(near(chain[0].0, [20.0, 0.0, 0.0]), "{chain:?}");
    assert!(near(chain[2].1, [-10.0, 0.0, 0.0]), "{chain:?}");
}

#[test]
fn the_chain_follows_an_edited_source_fails_without_it_and_is_kept() {
    let mut doc = line_blend_edge();
    let [line, blend, edge] = three_picks();
    add(&mut doc, composite(json!([line, blend, edge])));
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": "F4"}, "size": 2, "operation": "new_body"}),
    );
    ok(&doc, &pipe);
    // The line moved down: the blend and the chain follow, the pipe is
    // made again.
    let pipes = doc.kernel().count("pipe");
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2",
               "def": line_sketch([-10.0, -5.0, 0.0], [-10.0, 5.0, 0.0])}),
    );
    ok(&doc, "F4");
    ok(&doc, &pipe);
    let chain = ends(&doc, "F4");
    assert!(near(chain[0].0, [-10.0, -5.0, 0.0]), "{chain:?}");
    assert!(near(chain[1].0, [-10.0, 5.0, 0.0]), "{chain:?}");
    assert!(
        doc.kernel().count("pipe") > pipes,
        "the pipe was made again"
    );

    // The design file keeps the picks in their order; opened again and
    // recomputed, the same chain.
    let saved = doc.to_json();
    let mut opened = Document::from_json(&saved, kernel()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.recompute();
    ok(&opened, "F4");
    assert_eq!(ends(&opened, "F4"), chain);
    let feature = query(&opened, json!({"query": "feature", "uid": "F4"}));
    assert_eq!(
        feature["def"]["curves"],
        json!([{"sketch": "F2", "curve": "c3"}, {"feature": "F3"},
               {"body": "F1.b0", "edge": EDGE_A}]),
        "{feature}"
    );

    // The line deleted from its sketch: the chain fails in words, and the
    // pipe with it.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2",
               "def": {"type": "spatial_sketch", "support": "xy",
                       "points": [{"id": "p1", "at": [-10, -5, 0]}]}}),
    );
    let error = failure(&doc, "F4");
    assert_eq!(
        error.message,
        "a picked sketch curve is gone: it was deleted from its sketch, or the sketch was \
         suppressed or failed; pick the curves again"
    );
    for id in ["F2", "c3", "3DSketch"] {
        assert!(!error.message.contains(id), "{}", error.message);
    }
    assert!(error.agent_text().contains("c3"), "{}", error.agent_text());
    assert!(!matches!(status(&doc, &pipe), FeatureStatus::Ok));
}

#[test]
fn a_pipe_route_from_two_perpendicular_sketches() {
    let mut doc = Document::new(MockKernel::default());
    // Sketch1 (F1) on XY: a line along X; Sketch2 (F2) on XZ: a line up
    // from its end.
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let a = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [30, 0]}),
    );
    let a = a["made"][0].as_str().unwrap().to_owned();
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xz"}));
    let b = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F2", "start": [30, 0], "end": [30, 20]}),
    );
    let b = b["made"][0].as_str().unwrap().to_owned();
    let route = add(
        &mut doc,
        composite(json!([{"sketch": "F1", "curve": a}, {"sketch": "F2", "curve": b}])),
    );
    assert_eq!(route, "F3");
    ok(&doc, "F3");
    let chain = ends(&doc, "F3");
    assert_eq!(chain.len(), 2);
    assert!(near(chain[0].0, [0.0; 3]), "{chain:?}");
    assert!(near(chain[1].0, [30.0, 0.0, 0.0]), "{chain:?}");
    assert!((chain[1].1[2].abs() - 20.0).abs() < 1e-9, "{chain:?}");
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": "F3"}, "size": 4, "operation": "new_body"}),
    );
    ok(&doc, &pipe);
    let piped = spec(&doc, &format!("pipe {pipe} "));
    assert!(
        piped.starts_with(&format!("pipe {pipe} path F3:curve1,F3:curve2 ")),
        "{piped}"
    );
}

#[test]
fn edges_of_two_bodies_are_one_path_for_a_point_and_a_plane() {
    let mut doc = Document::new(kernel());
    // Box1 (F1): x 0 to 20; Box2 (F2): x 20 to 50, its edge along X at
    // y = 0, z = 0 going on from Box1's.
    add(&mut doc, box_def([0.0, 0.0], 20.0));
    add(&mut doc, box_def([20.0, 0.0], 30.0));
    let path = add(
        &mut doc,
        composite(json!([{"body": "F1.b0", "edge": EDGE_A},
                         {"body": "F2.b0", "edge": "E{F2:bottom|F2:side0}"}])),
    );
    ok(&doc, &path);
    let chain = ends(&doc, &path);
    assert!(near(chain[0].0, [0.0; 3]) && near(chain[1].1, [50.0, 0.0, 0.0]));
    // Halfway along the whole chain, past its first piece: x = 25.
    let point = add(
        &mut doc,
        json!({"type": "construction_point", "definition": {"type": "along_path",
               "path": {"feature": path}, "distance": 0.5}}),
    );
    let Some(Datum::Point(point)) = doc.datum(uid(&point)) else {
        panic!("a point");
    };
    assert!(near(point.point, [25.0, 0.0, 0.0]), "{:?}", point.point);
    let plane = add(
        &mut doc,
        json!({"type": "construction_plane", "definition": {"type": "along_path",
               "path": {"feature": path}, "distance": 0.75}}),
    );
    let Some(Datum::Plane(plane)) = doc.datum(uid(&plane)) else {
        panic!("a plane");
    };
    assert!(near(plane.origin, [37.5, 0.0, 0.0]), "{:?}", plane.origin);
    // Project in a later sketch (F6) takes every piece, the second body's
    // too: two curves.
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let projected = command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": "F6", "source": {"feature": path},
               "linked": true}),
    );
    let curves = projected["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e.as_str().is_some_and(|e| e.starts_with('c')))
        .count();
    assert_eq!(curves, 2, "{projected}");
    // Move/Copy takes it as any curve feature: both pieces, moved.
    let copy = add(
        &mut doc,
        json!({"type": "move", "bodies": [], "curves": [path], "copy": true,
               "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 7}}),
    );
    ok(&doc, &copy);
    let moved = ends(&doc, &copy);
    assert_eq!(moved.len(), 2);
    assert!(near(moved[0].0, [0.0, 0.0, 7.0]) && near(moved[1].1, [50.0, 0.0, 7.0]));
}

/// The block's side face over c1, which the tests make round.
fn side() -> String {
    "F2:side(c1[c4,c2])"
        .parse::<TopoName>()
        .unwrap()
        .to_string()
}

#[test]
fn a_helix_curve_with_a_straight_sketch_leg_is_a_spring_path() {
    // A 60 x 40 block 20 high whose side over c1 is a cylinder of 20 mm
    // diameter about Z: a Helix Curve (F3) on it from (10, 0, 0) up to
    // (10, 0, 20), four turns.
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60,
               "height": 40}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    doc.kernel().round_faces.borrow_mut().insert(
        side(),
        RoundFace::cylinder([0.0, 0.0, 0.0], 10.0, 20.0, [1.0, 0.0, 0.0]),
    );
    doc.kernel().surfaces.borrow_mut().insert(
        side(),
        SurfaceGeometry::Cylinder {
            origin: [0.0, 0.0, 10.0],
            axis: [0.0, 0.0, 1.0],
            radius: 10.0,
        },
    );
    let helix = add(
        &mut doc,
        json!({"type": "helix_curve", "axis": {"body": "F2.b0", "face": side()},
               "pitch": 5, "revolutions": 4}),
    );
    ok(&doc, &helix);
    let top = ends(&doc, &helix)[0].1;
    // The straight leg from the helix's top end up 15 (3DSketch1, F4).
    let leg = add(&mut doc, line_sketch(top, [top[0], top[1], top[2] + 15.0]));
    let spring = add(
        &mut doc,
        composite(json!([{"feature": helix}, {"sketch": leg, "curve": "c3"}])),
    );
    ok(&doc, &spring);
    let chain = ends(&doc, &spring);
    assert_eq!(chain.len(), 2);
    // From the helix's free end, the helix kept exact.
    assert!(near(chain[0].0, [10.0, 0.0, 0.0]), "{chain:?}");
    assert!(
        near(chain[1].1, [top[0], top[1], top[2] + 15.0]),
        "{chain:?}"
    );
    assert!(matches!(
        doc.feature_curve(uid(&spring)).unwrap()[0].curve,
        Curve3::Helix { .. }
    ));
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": spring}, "size": 2, "operation": "new_body"}),
    );
    ok(&doc, &pipe);
    let piped = spec(&doc, &format!("pipe {pipe} "));
    assert!(
        piped.starts_with(&format!(
            "pipe {pipe} path {spring}:curve1,{spring}:curve2 "
        )),
        "{piped}"
    );
}

/// A 3D sketch on XY with a closed square of four lines (c5 to c8) through
/// p1 (0, 0, 0), p2 (10, 0, 0), p3 (10, 10, 0) and p4 (0, 10, 0).
fn square_sketch() -> Value {
    json!({"type": "spatial_sketch", "support": "xy",
           "points": [{"id": "p1", "at": [0, 0, 0]}, {"id": "p2", "at": [10, 0, 0]},
                      {"id": "p3", "at": [10, 10, 0]}, {"id": "p4", "at": [0, 10, 0]}],
           "curves": [{"id": "c5", "type": "line", "start": "p1", "end": "p2"},
                      {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
                      {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
                      {"id": "c8", "type": "line", "start": "p4", "end": "p1"}]})
}

#[test]
fn chain_selection_closes_a_square_and_reverse_keeps_its_start() {
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, square_sketch());
    // One line picked, Chain Selection: the whole closed square, from the
    // picked line's start along it.
    let closed = add(
        &mut doc,
        json!({"type": "composite_curve", "curves": [{"sketch": "F1", "curve": "c6"}],
               "chain": true}),
    );
    ok(&doc, &closed);
    let chain = ends(&doc, &closed);
    assert_eq!(chain.len(), 4);
    assert!(near(chain[0].0, [10.0, 0.0, 0.0]), "{chain:?}");
    assert!(near(chain[0].1, [10.0, 10.0, 0.0]), "{chain:?}");
    assert!(near(chain[3].1, [10.0, 0.0, 0.0]), "{chain:?}");
    // Two picks whose chains reach the same two lines: each line once.
    let twice = add(
        &mut doc,
        json!({"type": "composite_curve",
               "curves": [{"sketch": "F1", "curve": "c6"}, {"sketch": "F1", "curve": "c8"}],
               "chain": true}),
    );
    ok(&doc, &twice);
    assert_eq!(geometry(&ends(&doc, &twice)), geometry(&chain));
    // Reverse: the same start, the other way round.
    let back = add(
        &mut doc,
        json!({"type": "composite_curve", "curves": [{"sketch": "F1", "curve": "c6"}],
               "chain": true, "reversed": true}),
    );
    ok(&doc, &back);
    let reversed = ends(&doc, &back);
    assert!(near(reversed[0].0, [10.0, 0.0, 0.0]), "{reversed:?}");
    assert!(near(reversed[0].1, [0.0; 3]), "{reversed:?}");
    assert_eq!(geometry(&reversed), geometry(&chain));
    // Without Chain Selection one picked line is a chain by itself.
    let one = add(
        &mut doc,
        composite(json!([{"sketch": "F1", "curve": "c6"}])),
    );
    ok(&doc, &one);
    assert_eq!(ends(&doc, &one).len(), 1);
}

#[test]
fn a_composite_curve_is_a_piece_of_another_and_a_repeat_through_it_is_refused() {
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, line_sketch([0.0; 3], [10.0, 0.0, 0.0]));
    add(&mut doc, line_sketch([10.0, 0.0, 0.0], [10.0, 10.0, 0.0]));
    add(&mut doc, line_sketch([10.0, 10.0, 0.0], [10.0, 10.0, 10.0]));
    let inner = add(
        &mut doc,
        composite(json!([{"sketch": "F1", "curve": "c3"}, {"sketch": "F2", "curve": "c3"}])),
    );
    ok(&doc, &inner);
    let outer = add(
        &mut doc,
        composite(json!([{"feature": inner}, {"sketch": "F3", "curve": "c3"}])),
    );
    ok(&doc, &outer);
    let chain = ends(&doc, &outer);
    assert_eq!(chain.len(), 3);
    assert!(near(chain[0].0, [0.0; 3]) && near(chain[2].1, [10.0, 10.0, 10.0]));
    // The second line again beside the composite that has it.
    let repeat = add(
        &mut doc,
        composite(json!([{"feature": inner}, {"sketch": "F2", "curve": "c3"}])),
    );
    let error = failure(&doc, &repeat);
    assert_eq!(
        error.message,
        "the same curve is taken more than once: remove the repeated pick"
    );
    assert_eq!(error.places.len(), 1, "{error:?}");
    // The same pick twice is refused when it is added.
    let refused = doc.command(
        &json!({"cmd": "add_feature", "def": composite(json!([
            {"sketch": "F1", "curve": "c3"}, {"sketch": "F1", "curve": "c3"}]))})
        .to_string(),
    );
    let refused = refused.unwrap_err().to_string();
    assert!(refused.contains("picked more than once"), "{refused}");
}

#[test]
fn gaps_branches_and_overlaps_are_refused_with_their_places() {
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, line_sketch([0.0; 3], [10.0, 0.0, 0.0]));
    // F2: 0.5 mm from F1's end; F3: from F1's end up; F4: along F1.
    add(&mut doc, line_sketch([10.5, 0.0, 0.0], [20.0, 0.0, 0.0]));
    add(&mut doc, line_sketch([10.0, 0.0, 0.0], [10.0, 10.0, 0.0]));
    add(&mut doc, line_sketch([2.0, 0.0, 0.0], [8.0, 0.0, 0.0]));
    add(&mut doc, line_sketch([10.0, 0.0, 0.0], [10.0, 0.0, 10.0]));
    let pick = |sketch: &str| json!({"sketch": sketch, "curve": "c3"});
    let gap = add(&mut doc, composite(json!([pick("F1"), pick("F2")])));
    let error = failure(&doc, &gap);
    assert_eq!(
        error.message,
        "the curves do not make one chain: there is a gap between them at the marked ends"
    );
    let marked = points(&error);
    assert_eq!(marked.len(), 2, "{error:?}");
    assert!(near(marked[0], [10.0, 0.0, 0.0]), "{marked:?}");
    assert!(near(marked[1], [10.5, 0.0, 0.0]), "{marked:?}");
    let branch = add(
        &mut doc,
        composite(json!([pick("F1"), pick("F3"), pick("F5")])),
    );
    let error = failure(&doc, &branch);
    assert_eq!(
        error.message,
        "the curves do not make one chain: three or more of them meet at the marked point"
    );
    let marked = points(&error);
    assert!(
        marked.len() == 1 && near(marked[0], [10.0, 0.0, 0.0]),
        "{marked:?}"
    );
    let overlap = add(&mut doc, composite(json!([pick("F1"), pick("F4")])));
    let error = failure(&doc, &overlap);
    assert!(
        error
            .message
            .starts_with("two of the curves overlap at the marked place"),
        "{}",
        error.message
    );
    assert_eq!(error.places.len(), 1);
    // A sharp corner is a join: F1 and F3 meet at a right angle.
    let corner = add(&mut doc, composite(json!([pick("F3"), pick("F1")])));
    ok(&doc, &corner);
    // None of the messages names an id or a coordinate.
    for feature in [&gap, &branch, &overlap] {
        let message = failure(&doc, feature).message;
        assert!(user_text_leaks(&message).is_none(), "{message}");
        assert!(
            !message.contains('F') && !message.contains("10"),
            "{message}"
        );
    }
}

/// The points a failure marks.
fn points(error: &FeatureError) -> Vec<[f64; 3]> {
    error
        .places
        .iter()
        .filter_map(|place| match place {
            NoticePlace::Point { at } => Some(*at),
            _ => None,
        })
        .collect()
}

#[test]
fn a_free_edge_and_with_chain_selection_its_whole_opening() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 10}),
    );
    // A surface body (F2.b0), one face, whose opening the mock kernel
    // gives as the two lines of an L at z = 5.
    let sheet = add(
        &mut doc,
        json!({"type": "extrude", "surface": true, "operation": "new_body",
               "profiles": [{"sketch": "F1", "region": "r{c1}"}],
               "extent": {"type": "distance", "distance": 5}}),
    );
    ok(&doc, &sheet);
    let body = format!("{sheet}.b0");
    let face = doc.body_shape(body.parse().unwrap()).unwrap().faces[0].to_string();
    doc.kernel().free_edge_curves.borrow_mut().insert(
        0,
        vec![
            Curve3::Line {
                start: [10.0, 0.0, 5.0],
                end: [10.0, 10.0, 5.0],
            },
            Curve3::Line {
                start: [0.0, 0.0, 5.0],
                end: [10.0, 0.0, 5.0],
            },
        ],
    );
    // 3DSketch1: a line up from the L's corner at (10, 10, 5).
    let leg = add(&mut doc, line_sketch([10.0, 10.0, 5.0], [10.0, 10.0, 25.0]));
    let free =
        json!({"body": body, "free_edges": {"opening": {"faces": [face]}, "at": [[10, 5, 5]]}});
    let picks = json!([free, {"sketch": leg, "curve": "c3"}]);
    let alone = add(&mut doc, composite(picks.clone()));
    ok(&doc, &alone);
    let chain = ends(&doc, &alone);
    assert_eq!(chain.len(), 2);
    assert!(near(chain[0].0, [10.0, 0.0, 5.0]), "{chain:?}");
    // Chain Selection: the free edge's whole opening, the picked edge once.
    let whole = add(
        &mut doc,
        json!({"type": "composite_curve", "curves": picks, "chain": true}),
    );
    ok(&doc, &whole);
    let chain = ends(&doc, &whole);
    assert_eq!(chain.len(), 3, "{chain:?}");
    // The picked edge is interior now: along its own direction, from the
    // other line's free end.
    assert!(near(chain[0].0, [0.0, 0.0, 5.0]), "{chain:?}");
    assert!(near(chain[2].1, [10.0, 10.0, 25.0]), "{chain:?}");
}

#[test]
fn the_preview_reads_the_length_whether_it_closes_and_its_start() {
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, square_sketch());
    let mut preview = |def: Value| -> Value {
        let command = json!({"cmd": "add_feature", "def": def});
        serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap()
    };
    let report = preview(json!({"type": "composite_curve",
                                "curves": [{"sketch": "F1", "curve": "c6"}], "chain": true}));
    let run = &report["composite_curve"];
    assert!(
        (run["length"].as_f64().unwrap() - 40.0).abs() < 1e-6,
        "{report}"
    );
    assert_eq!(run["closed"], true, "{report}");
    assert_eq!(run["start"], json!([10.0, 0.0, 0.0]), "{report}");
    assert_eq!(run["direction"], json!([0.0, 1.0, 0.0]), "{report}");
    assert_eq!(run["pieces"], 4, "{report}");
    // The view draws the previewed curve as a finished one.
    assert!(report["curve"]["points"].is_array(), "{report}");
    let report = preview(composite(json!([{"sketch": "F1", "curve": "c6"}])));
    let run = &report["composite_curve"];
    assert!(
        (run["length"].as_f64().unwrap() - 10.0).abs() < 1e-6,
        "{report}"
    );
    assert_eq!(run["closed"], false, "{report}");
    assert_eq!(run["end"], json!([10.0, 10.0, 0.0]), "{report}");
    // A chain that fails has no readout: the panel shows the failure.
    add(&mut doc, line_sketch([30.0, 0.0, 0.0], [40.0, 0.0, 0.0]));
    let command = json!({"cmd": "add_feature", "def": composite(json!([
        {"sketch": "F1", "curve": "c6"}, {"sketch": "F2", "curve": "c3"}]))});
    let report: Value = serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap();
    assert!(report.get("composite_curve").is_none(), "{report}");
}

#[test]
fn a_self_crossing_equation_curve_is_refused_through_the_composite_too() {
    let mut doc = Document::new(MockKernel::default());
    // The figure-eight of mitcad#3513: it crosses itself at the origin.
    let eight = add(
        &mut doc,
        json!({"type": "equation_curve", "x": "10*sin(2*t)", "y": "10*sin(t)", "z": 0,
               "start": 0, "end": "2*PI"}),
    );
    let through = add(&mut doc, composite(json!([{"feature": eight}])));
    ok(&doc, &through);
    let direct = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": eight}, "size": 1, "operation": "new_body"}),
    );
    let via = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": through}, "size": 1, "operation": "new_body"}),
    );
    let direct = failure(&doc, &direct);
    let via = failure(&doc, &via);
    assert!(
        via.message.contains("crosses or touches itself"),
        "{}",
        via.message
    );
    assert_eq!(via.message, direct.message);
    assert_eq!(via.places.len(), 1, "{via:?}");
}
