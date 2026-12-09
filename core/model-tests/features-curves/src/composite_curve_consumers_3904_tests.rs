// SPDX-License-Identifier: MIT
//! Composite Curve (mitcad#3866, GitHub mitcad/Mitcad#1327) with the mock
//! kernel, the consumers and joins `composite_curve_3866_tests.rs` leaves
//! out (mitcad#3904): a composite of edges of two bodies (the report's
//! third example) as a Loft's rail and center line and as Pattern on
//! Path's path, composites as a Sweep's guide rail and second rail, a
//! sketch's Intersect crossing the composite past its first piece, both
//! sides of the join tolerance, a crossing inside two pieces that is no
//! join, and ends too close together to tell which join, refused at the
//! model level with its message and place.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::notice::{FeatureError, NoticePlace, user_text_leaks};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .query(&value.to_string())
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
        .map(|p| match &p.curve {
            Curve3::Line { start, end } => (*start, *end),
            other => panic!("unexpected piece {other:?}"),
        })
        .collect()
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= 1e-6)
}

/// The same point to far below the join tolerances these tests probe:
/// nothing moved it.
fn same(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= 1e-12)
}

/// Each piece's ends where `expected` has them, in order.
fn as_given(chain: &[([f64; 3], [f64; 3])], expected: &[([f64; 3], [f64; 3])]) -> bool {
    chain.len() == expected.len()
        && chain
            .iter()
            .zip(expected)
            .all(|(a, b)| same(a.0, b.0) && same(a.1, b.1))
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

/// A new sketch on `plane`, its uid.
fn sketch_on(doc: &mut Document<MockKernel>, plane: &str) -> String {
    command(doc, json!({"cmd": "sketch.create", "plane": plane}))["uid"]
        .as_str()
        .expect("a sketch uid")
        .to_owned()
}

/// A circle of `diameter` at `center` in `sketch`, its region.
fn circle(doc: &mut Document<MockKernel>, sketch: &str, center: [f64; 2], diameter: f64) -> String {
    let made = command(
        doc,
        json!({"cmd": "sketch.add_circle", "sketch": sketch, "center": center,
               "diameter": diameter}),
    );
    made["region"].as_str().expect("a region").to_owned()
}

/// A construction plane `distance` along X from YZ, its uid.
fn yz_at(doc: &mut Document<MockKernel>, distance: f64) -> String {
    add(
        doc,
        json!({"type": "construction_plane", "definition": {"type": "offset",
               "plane": "yz", "distance": distance}}),
    )
}

/// Box1 (F1) from x 0 to 20 and Box2 (F2) from x 20 to 50, both from y 5
/// to 15 and z 0 to 10, and a Composite Curve (F3) of the two bodies'
/// bottom edges at y = 5, z = 0: one line from x 0 to 50 in two pieces,
/// the second body's from x 20 on (the report's third example).
fn two_bodies() -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    assert_eq!(add(&mut doc, box_def([0.0, 5.0], 20.0)), "F1");
    assert_eq!(add(&mut doc, box_def([20.0, 5.0], 30.0)), "F2");
    let bottom = add(
        &mut doc,
        composite(json!([{"body": "F1.b0", "edge": "E{F1:bottom|F1:side0}"},
                         {"body": "F2.b0", "edge": "E{F2:bottom|F2:side0}"}])),
    );
    assert_eq!(bottom, "F3");
    ok(&doc, "F3");
    let chain = ends(&doc, "F3");
    assert_eq!(chain.len(), 2, "{chain:?}");
    assert!(near(chain[0].0, [0.0, 5.0, 0.0]), "{chain:?}");
    assert!(near(chain[1].0, [20.0, 5.0, 0.0]), "{chain:?}");
    assert!(near(chain[1].1, [50.0, 5.0, 0.0]), "{chain:?}");
    doc
}

#[test]
fn a_loft_takes_a_composite_of_two_bodies_edges_whole_as_rail_and_center_line() {
    let mut doc = two_bodies();
    // Two 4 mm circles: on YZ at x = 0 and on a plane at x = 50, where the
    // composite starts and ends.
    let start = sketch_on(&mut doc, "yz");
    let first = circle(&mut doc, &start, [0.0, 5.0], 4.0);
    let plane = yz_at(&mut doc, 50.0);
    let end = sketch_on(&mut doc, &plane);
    let second = circle(&mut doc, &end, [0.0, 5.0], 4.0);
    let sections = json!([{"type": "profile", "sketch": start, "region": first},
                          {"type": "profile", "sketch": end, "region": second}]);
    // Along it as a center line: both pieces reach the kernel, in order.
    let along = add(
        &mut doc,
        json!({"type": "loft", "sections": sections, "centerline": {"feature": "F3"},
               "operation": "new_body"}),
    );
    ok(&doc, &along);
    let lofted = spec(&doc, &format!("loft {along} "));
    assert!(
        lofted.contains(" centerline F3:curve1,F3:curve2"),
        "{lofted}"
    );
    // Through it as a rail: the same two pieces, one rail.
    let railed = add(
        &mut doc,
        json!({"type": "loft", "sections": sections, "rails": [{"feature": "F3"}],
               "operation": "new_body"}),
    );
    ok(&doc, &railed);
    let lofted = spec(&doc, &format!("loft {railed} "));
    assert!(lofted.contains(" centerline none"), "{lofted}");
    assert!(lofted.contains(" rails F3:curve1,F3:curve2"), "{lofted}");
}

#[test]
fn a_pattern_on_path_runs_along_both_bodies_edges() {
    let mut doc = two_bodies();
    // Box3 (F4): x 0 to 5, y 20 to 30, beside the path.
    let block = add(&mut doc, box_def([0.0, 20.0], 5.0));
    assert_eq!(block, "F4");
    // Three along the whole 50 mm composite from its start: copies 25 and
    // 50 on, both past the first piece's 20 mm.
    let pattern = add(
        &mut doc,
        json!({"type": "path_pattern", "objects": {"type": "bodies", "bodies": ["F4.b0"]},
               "path": {"feature": "F3"}, "quantity": 3, "distance": 50,
               "distance_type": "extent", "start": 0, "along_path": false}),
    );
    ok(&doc, &pattern);
    for (copy, x) in [("b0", 25.0), ("b1", 50.0)] {
        let body = format!("{pattern}.{copy}");
        let bounds = doc
            .body_shape(body.parse().unwrap())
            .unwrap_or_else(|| panic!("no body {body}"))
            .bounds
            .expect("bounds");
        assert!(near(bounds.min, [x, 20.0, 0.0]), "{body}: {bounds:?}");
        assert!(
            near(bounds.max, [x + 5.0, 30.0, 10.0]),
            "{body}: {bounds:?}"
        );
    }
}

#[test]
fn a_sweep_takes_composites_whole_as_its_guide_rail_and_second_rail() {
    let mut doc = two_bodies();
    // F4: the composite of the two bodies' top edges at y = 5, z = 10.
    let top = add(
        &mut doc,
        composite(json!([{"body": "F1.b0", "edge": "E{F1:top|F1:side0}"},
                         {"body": "F2.b0", "edge": "E{F2:top|F2:side0}"}])),
    );
    ok(&doc, &top);
    let chain = ends(&doc, &top);
    assert!(near(chain[0].0, [0.0, 5.0, 10.0]) && near(chain[1].1, [50.0, 5.0, 10.0]));
    // The path between the rails, (0, 5, 5) to (50, 5, 5), and a circle on
    // YZ about its start.
    let path = add(&mut doc, line_sketch([0.0, 5.0, 5.0], [50.0, 5.0, 5.0]));
    let profile = sketch_on(&mut doc, "yz");
    let region = circle(&mut doc, &profile, [-5.0, 5.0], 4.0);
    let sweep = add(
        &mut doc,
        json!({"type": "sweep", "profiles": [{"sketch": profile, "region": region}],
               "path": {"spatial_sketch": path, "curves": ["c3"]},
               "guide_rail": {"feature": "F3"}, "guide_rail2": {"feature": top},
               "profile_scaling": "stretch", "operation": "new_body"}),
    );
    ok(&doc, &sweep);
    let swept = spec(&doc, &format!("sweep {sweep} "));
    assert!(
        swept.contains(" rail F3:curve1,F3:curve2 Stretch"),
        "{swept}"
    );
    assert!(
        swept.contains(&format!(" rail2 {top}:curve1,{top}:curve2")),
        "{swept}"
    );
}

/// Where the point `id` of the sketch `sketch` is, in the sketch's plane.
fn point_at(doc: &Document<MockKernel>, sketch: &str, id: &str) -> [f64; 2] {
    let s = query(doc, json!({"query": "sketch", "uid": sketch}));
    let e = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
        .clone();
    [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()]
}

#[test]
fn intersect_in_a_sketch_crosses_the_composite_past_its_first_piece() {
    let mut doc = two_bodies();
    // A sketch on a plane at x = 35: only the second body's edge crosses
    // it, at (35, 5, 0), 5 mm from the plane's origin at (35, 0, 0).
    let plane = yz_at(&mut doc, 35.0);
    let sketch = sketch_on(&mut doc, &plane);
    // Intersect sends Project's command with `section` (app/COMMANDS-2.md,
    // `sketch.intersect`).
    let crossed = command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": {"feature": "F3"},
               "linked": true, "section": true}),
    );
    let made: Vec<String> = crossed["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|e| e.starts_with('p'))
        .map(str::to_owned)
        .collect();
    assert_eq!(made.len(), 1, "{crossed}");
    let p = point_at(&doc, &sketch, &made[0]);
    assert!((p[0].hypot(p[1]) - 5.0).abs() < 1e-6, "{p:?}");
    assert!(p[0].abs() < 1e-6 || p[1].abs() < 1e-6, "{p:?}");
}

#[test]
fn a_gap_just_inside_the_join_tolerance_is_joined_as_it_is_and_one_outside_refused() {
    // The join tolerance of four ends within a 20 mm box is 2e-5 mm
    // (1e-6 of its diagonal, `curves::join_tolerance`): the second line
    // starts 1.8e-5 mm (inside) or 2.2e-5 mm (outside) beside the first
    // one's end at (10, 0, 0).
    for (gap, joins) in [(1.8e-5, true), (2.2e-5, false)] {
        let mut doc = Document::new(MockKernel::default());
        let first = add(&mut doc, line_sketch([0.0; 3], [10.0, 0.0, 0.0]));
        let second = add(&mut doc, line_sketch([10.0, gap, 0.0], [20.0, 0.0, 0.0]));
        let joined = add(
            &mut doc,
            composite(json!([{"sketch": first, "curve": "c3"},
                             {"sketch": second, "curve": "c3"}])),
        );
        if joins {
            ok(&doc, &joined);
            // Nothing bridged or moved: each piece where its sketch has it.
            let chain = ends(&doc, &joined);
            assert!(
                as_given(
                    &chain,
                    &[
                        ([0.0; 3], [10.0, 0.0, 0.0]),
                        ([10.0, gap, 0.0], [20.0, 0.0, 0.0])
                    ]
                ),
                "gap {gap}: {chain:?}"
            );
            // A pipe takes both pieces.
            let pipe = add(
                &mut doc,
                json!({"type": "pipe", "path": {"feature": joined}, "size": 1,
                       "operation": "new_body"}),
            );
            ok(&doc, &pipe);
            let piped = spec(&doc, &format!("pipe {pipe} "));
            assert!(
                piped.starts_with(&format!(
                    "pipe {pipe} path {joined}:curve1,{joined}:curve2 "
                )),
                "{piped}"
            );
        } else {
            let error = failure(&doc, &joined);
            assert_eq!(
                error.message,
                "the curves do not make one chain: there is a gap between them at the marked \
                 ends",
                "gap {gap}"
            );
            let marked = points(&error);
            assert_eq!(marked.len(), 2, "{error:?}");
            assert!(same(marked[0], [10.0, 0.0, 0.0]), "{marked:?}");
            assert!(same(marked[1], [10.0, gap, 0.0]), "{marked:?}");
            assert!(
                error.agent_text().contains("join tolerance"),
                "{}",
                error.agent_text()
            );
        }
    }
}

#[test]
fn a_crossing_inside_two_pieces_is_no_join() {
    let mut doc = Document::new(MockKernel::default());
    // An X: two lines that cross at (5, 5, 0), inside both.
    let a = add(&mut doc, line_sketch([0.0; 3], [10.0, 10.0, 0.0]));
    let b = add(&mut doc, line_sketch([0.0, 10.0, 0.0], [10.0, 0.0, 0.0]));
    let cross = add(
        &mut doc,
        composite(json!([{"sketch": a, "curve": "c3"}, {"sketch": b, "curve": "c3"}])),
    );
    // Their ends are apart: no chain, the crossing not taken as a join.
    let error = failure(&doc, &cross);
    assert_eq!(
        error.message,
        "the curves do not make one chain: there is a gap between them at the marked ends"
    );
    let marked = points(&error);
    assert_eq!(marked.len(), 2, "{error:?}");
    assert!(
        marked.iter().all(|p| !near(*p, [5.0, 5.0, 0.0])),
        "{marked:?}"
    );
    // A leg whose last line crosses back over the first at (20/3, 0, 0):
    // the three join end to end, the crossing is neither a join nor a
    // branch, and the chain runs through its pieces as picked.
    let first = add(&mut doc, line_sketch([0.0; 3], [10.0, 0.0, 0.0]));
    let up = add(&mut doc, line_sketch([10.0, 0.0, 0.0], [10.0, 10.0, 0.0]));
    let back = add(&mut doc, line_sketch([10.0, 10.0, 0.0], [5.0, -5.0, 0.0]));
    let leg = add(
        &mut doc,
        composite(
            json!([{"sketch": first, "curve": "c3"}, {"sketch": up, "curve": "c3"},
                         {"sketch": back, "curve": "c3"}]),
        ),
    );
    ok(&doc, &leg);
    let chain = ends(&doc, &leg);
    assert!(
        as_given(
            &chain,
            &[
                ([0.0; 3], [10.0, 0.0, 0.0]),
                ([10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
                ([10.0, 10.0, 0.0], [5.0, -5.0, 0.0])
            ]
        ),
        "{chain:?}"
    );
}

#[test]
fn ends_too_close_to_tell_which_join_are_refused_with_their_message() {
    // The join tolerance of these ends is 1.5e-5 mm (1e-6 of the 15 mm
    // diagonal of their box). The second line starts 0.8e-5 mm beside the
    // first one's end, the third 1.6e-5 mm: the second's start is within
    // the tolerance of both, which are apart.
    let mut doc = Document::new(MockKernel::default());
    let a = add(&mut doc, line_sketch([0.0; 3], [10.0, 0.0, 0.0]));
    let b = add(
        &mut doc,
        line_sketch([10.0, 0.8e-5, 0.0], [10.0, 10.0, 0.0]),
    );
    let c = add(&mut doc, line_sketch([10.0, 1.6e-5, 0.0], [0.0, 10.0, 5.0]));
    let unclear = add(
        &mut doc,
        composite(
            json!([{"sketch": a, "curve": "c3"}, {"sketch": b, "curve": "c3"},
                         {"sketch": c, "curve": "c3"}]),
        ),
    );
    let error = failure(&doc, &unclear);
    assert_eq!(
        error.message,
        "ends of the curves lie too close together at the marked point to tell which of them \
         join"
    );
    let marked = points(&error);
    assert!(
        marked.len() == 1 && same(marked[0], [10.0, 0.8e-5, 0.0]),
        "{error:?}"
    );
    assert!(
        user_text_leaks(&error.message).is_none(),
        "{}",
        error.message
    );
    assert!(!error.message.contains('F'), "{}", error.message);
    // The agents' detail names the piece and the tolerance.
    let detail = error.agent_text();
    assert!(
        detail.contains("join tolerance") && detail.contains(&b),
        "{detail}"
    );
    // The third line moved 1 mm away: the first two join, the third is
    // apart by a gap.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": c,
               "def": line_sketch([11.0, 0.0, 0.0], [0.0, 10.0, 5.0])}),
    );
    let error = failure(&doc, &unclear);
    assert!(
        error.message.contains("there is a gap"),
        "{}",
        error.message
    );
}
