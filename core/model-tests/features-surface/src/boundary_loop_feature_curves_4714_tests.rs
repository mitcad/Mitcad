// SPDX-License-Identifier: MIT
//! Boundary Surface's Fill a Loop through the curves of curve features
//! (mitcad#4714, GitHub mitcad/Mitcad#1623) with the mock kernel: a loop's
//! boundary curve and a loop's guide may be a curve feature's curve,
//! `{"feature": "F3"}` as a path names it, taken whole at G0. The reported
//! bridge: the edges of two bodies at G1 and two Blend Curves between their
//! corners at G0, given to the kernel as listed, followed when a blend
//! changes, kept on save and reopen. A Composite Curve of two pieces bounds
//! a loop and guides another, and what a feature's curve may not be in a
//! loop is refused in words naming the input. The geometry is checked with
//! OCCT by `cli.boundary_loop_feature_curves`
//! (tools/cli/tests/boundary_loop_feature_curves.json).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.add_feature(&def(value.clone()), None) {
        Ok(added) => panic!("{value} was added as {}", added.uid),
        Err(e) => e.to_string(),
    }
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": value}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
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

fn specs(doc: &Document<MockKernel>) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with("boundary_surface"))
        .cloned()
        .collect()
}

/// A kernel whose boxes' edges lie on their bounds, as `curves_of` gives
/// them too (a Blend Curve from an edge's end).
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.box_edge_curves.set(true);
    kernel
}

/// A box on XY at `corner`, 20 along X, 10 wide and 10 high.
fn box_def(corner: [f64; 2]) -> Value {
    json!({"type": "box", "plane": "xy", "corner": corner, "length": 20,
           "width": 10, "height": 10, "operation": "new_body"})
}

/// A Blend Curve from the end of Box1's top edge on `side` to the start of
/// Box2's, `continuity` at both.
fn blend(side: &str, continuity: &str) -> Value {
    json!({"type": "blend_curve",
           "first": {"curve": {"body": "F1.b0", "edge": format!("E{{F1:{side}|F1:top}}")},
                     "end": "end", "continuity": continuity},
           "second": {"curve": {"body": "F2.b0", "edge": format!("E{{F2:{side}|F2:top}}")},
                      "end": "start", "continuity": continuity}})
}

/// Box1 (F1, x 0 to 20) and Box2 (F2, x 60 to 80), the report's two
/// bodies; BlendCurve1 (F3) from Box1's top corner (20, 0, 10) to Box2's
/// (60, 0, 10), BlendCurve2 (F4) from (20, 10, 10) to (60, 10, 10), both
/// tangent: the bridge's two sides.
fn bridge() -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    assert_eq!(add(&mut doc, box_def([0.0, 0.0])), "F1");
    assert_eq!(add(&mut doc, box_def([60.0, 0.0])), "F2");
    assert_eq!(add(&mut doc, blend("side0", "tangent")), "F3");
    assert_eq!(add(&mut doc, blend("side2", "tangent")), "F4");
    ok(&doc, "F3");
    ok(&doc, "F4");
    doc
}

/// The bridge's loop as Fill a Loop writes it: the two blends whole, at
/// G0, in pick order, then each body's edge one chain (Box1's top edge at
/// x 20, Box2's at x 60) at G1, Edge Continuity.
fn bridge_loop() -> Value {
    json!({"type": "boundary_surface", "boundary": [
        {"feature": "F3"},
        {"feature": "F4"},
        {"body": "F1.b0", "edges": ["E{F1:side1|F1:top}"], "continuity": "g1"},
        {"body": "F2.b0", "edges": ["E{F2:side3|F2:top}"], "continuity": "g1"}]})
}

#[test]
fn the_reported_bridge_is_filled_through_two_blend_curves_beside_edges_at_g1() {
    let mut doc = bridge();
    let surface = add(&mut doc, bridge_loop());
    assert_eq!(surface, "F5");
    ok(&doc, "F5");
    let spec = specs(&doc).last().cloned().expect("a boundary surface");
    // The two chains of edges at G1, the blends' curves whole at G0, as
    // listed (two bodies' chains: the kernel joins them).
    assert!(
        spec.starts_with("boundary_surface(F5: loop [curves F3:curve1 g0; curves F4:curve1 g0; "),
        "{spec}"
    );
    assert_eq!(spec.matches(" g1").count(), 2, "{spec}");
    assert!(spec.ends_with(" g1])"), "{spec}");
    assert!(!spec.contains("guides"), "{spec}");
    // The surface follows both blends and both bodies; no other surface is
    // needed between them.
    let references = doc.feature(uid("F5")).unwrap().def.references();
    for feature in ["F1", "F2", "F3", "F4"] {
        assert!(
            references.features.contains(&uid(feature)),
            "{feature}: {:?}",
            references.features
        );
    }
    assert_eq!(doc.features().count(), 5);
    // Saved and opened again: the same entries, the same loop.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, kernel()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    ok(&loaded, "F5");
    let feature: Value = serde_json::from_str(
        &loaded
            .query(&json!({"query": "feature", "uid": "F5"}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        feature["def"]["boundary"],
        bridge_loop()["boundary"],
        "{feature}"
    );
    assert_eq!(
        specs(&loaded).last().map(String::as_str),
        Some(spec.as_str()),
        "the reopened design gives the kernel the same loop"
    );
}

#[test]
fn the_bridge_is_filled_again_when_a_blend_curve_changes() {
    let mut doc = bridge();
    add(&mut doc, bridge_loop());
    ok(&doc, "F5");
    // Both blends Curvature at both ends: each made again, and the fill
    // through them each time.
    for (feature, side) in [("F3", "side0"), ("F4", "side2")] {
        let before = specs(&doc).len();
        command(
            &mut doc,
            json!({"cmd": "edit_feature", "uid": feature, "def": blend(side, "curvature")}),
        );
        ok(&doc, feature);
        ok(&doc, "F5");
        assert!(
            specs(&doc).len() > before,
            "{feature}: the fill was not made again: {:?}",
            specs(&doc)
        );
    }
    // Box2 longer: its edge and both blends' ends move, and the fill.
    let before = specs(&doc).len();
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2",
               "def": {"type": "box", "plane": "xy", "corner": [70, 0], "length": 20,
                       "width": 10, "height": 10, "operation": "new_body"}}),
    );
    ok(&doc, "F5");
    assert!(specs(&doc).len() > before, "{:?}", specs(&doc));
}

/// A 3D sketch on XY with lines between `points` (ids p1, p2, ...), each
/// `[from, to]` of `lines` one curve in order, numbered on after the
/// points (a sketch's points and curves share one id space): with five
/// points c6, c7, ...
fn lines_sketch(points: &[[f64; 3]], lines: &[[usize; 2]]) -> Value {
    let first = points.len() + 1;
    let points: Vec<Value> = points
        .iter()
        .enumerate()
        .map(|(i, at)| json!({"id": format!("p{}", i + 1), "at": at}))
        .collect();
    let curves: Vec<Value> = lines
        .iter()
        .enumerate()
        .map(|(i, [a, b])| {
            json!({"id": format!("c{}", first + i), "type": "line",
                   "start": format!("p{a}"), "end": format!("p{b}")})
        })
        .collect();
    json!({"type": "spatial_sketch", "support": "xy", "points": points, "curves": curves})
}

/// 3DSketch1 (F1): a 20 x 20 square on XY whose front side rises to a
/// peak, c6 from the origin up to (10, 0, 6) and c7 down to (20, 0, 0),
/// then c8, c9 and c10 round the other three sides; CompositeCurve1 (F2)
/// of c6 and c7, one continuous curve of two pieces off any plane of the
/// loop. 3DSketch2 (F3): a ridge across the square's middle, c4 from
/// (4, 10, 2) up to (10, 10, 5) and c5 down to (16, 10, 2); CompositeCurve2
/// (F4) of both.
fn peaked() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let rim = lines_sketch(
        &[
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 6.0],
            [20.0, 0.0, 0.0],
            [20.0, 20.0, 0.0],
            [0.0, 20.0, 0.0],
        ],
        &[[1, 2], [2, 3], [3, 4], [4, 5], [5, 1]],
    );
    assert_eq!(add(&mut doc, rim), "F1");
    assert_eq!(
        add(
            &mut doc,
            json!({"type": "composite_curve", "curves": [
                {"sketch": "F1", "curve": "c6"}, {"sketch": "F1", "curve": "c7"}]})
        ),
        "F2"
    );
    let ridge = lines_sketch(
        &[[4.0, 10.0, 2.0], [10.0, 10.0, 5.0], [16.0, 10.0, 2.0]],
        &[[1, 2], [2, 3]],
    );
    assert_eq!(add(&mut doc, ridge), "F3");
    assert_eq!(
        add(
            &mut doc,
            json!({"type": "composite_curve", "curves": [
                {"sketch": "F3", "curve": "c4"}, {"sketch": "F3", "curve": "c5"}]})
        ),
        "F4"
    );
    ok(&doc, "F2");
    ok(&doc, "F4");
    doc
}

/// The square's loop: the composite's peak and the 3D sketch's other three
/// sides; `guides` beside it.
fn peaked_loop(guides: Value) -> Value {
    json!({"type": "boundary_surface",
           "boundary": [{"feature": "F2"}, {"sketch": "F1", "curves": ["c8", "c9", "c10"]}],
           "guides": guides})
}

#[test]
fn a_composite_curve_bounds_a_loop_and_another_guides_it() {
    let mut doc = peaked();
    let surface = add(&mut doc, peaked_loop(json!([{"feature": "F4"}])));
    assert_eq!(surface, "F5");
    ok(&doc, "F5");
    let spec = specs(&doc).last().cloned().expect("a boundary surface");
    // The composite's two pieces in their order along it, one chain of the
    // loop, joined to the sketch's three sides; the other composite one
    // guide of two pieces, no boundary of the face.
    assert!(
        spec.starts_with("boundary_surface(F5: loop [curves F2:curve1>F2:curve2 g0; curves "),
        "{spec}"
    );
    assert!(
        spec.ends_with("] guides [curves F4:curve1>F4:curve2 g0])"),
        "{spec}"
    );
    assert_eq!(spec.matches("F4:curve").count(), 2, "{spec}");
    let references = doc.feature(uid("F5")).unwrap().def.references();
    assert!(
        references.features.contains(&uid("F2")) && references.features.contains(&uid("F4")),
        "{:?}",
        references.features
    );
    // A sketch-only guide beside the curve feature's: as before, each of
    // its curves a guide of its own.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F5", "def": peaked_loop(json!([
            {"feature": "F4"}, {"sketch": "F3", "curves": ["c4"]}]))}),
    );
    ok(&doc, "F5");
    let spec = specs(&doc).last().cloned().expect("a boundary surface");
    assert!(
        spec.contains("guides [curves F4:curve1>F4:curve2 g0; curves "),
        "{spec}"
    );
    // The ridge moved: the guide follows it, and the face.
    let before = specs(&doc).len();
    let lower = lines_sketch(
        &[[4.0, 10.0, 1.0], [10.0, 10.0, 3.0], [16.0, 10.0, 1.0]],
        &[[1, 2], [2, 3]],
    );
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F3", "def": lower}),
    );
    ok(&doc, "F4");
    ok(&doc, "F5");
    assert!(specs(&doc).len() > before, "{:?}", specs(&doc));
}

#[test]
fn a_feature_curve_that_cannot_be_a_loops_curve_is_refused_naming_its_input() {
    let mut doc = peaked();
    for (value, expected) in [
        // A 3D sketch makes no curve of its own: its curves are named.
        (
            json!({"type": "boundary_surface",
                   "boundary": [{"feature": "F1"}]}),
            "a boundary curve of the loop is a feature that makes no curve",
        ),
        (
            peaked_loop(json!([{"feature": "F3"}])),
            "a guide curve of the loop is a feature that makes no curve",
        ),
        // One feature in one role.
        (
            peaked_loop(json!([{"feature": "F2"}])),
            "a curve feature is both a boundary curve and a guide curve of the loop",
        ),
        (
            json!({"type": "boundary_surface",
                   "boundary": [{"feature": "F2"}, {"feature": "F2"},
                                {"sketch": "F1", "curves": ["c8", "c9", "c10"]}]}),
            "a curve feature is a boundary curve of the loop more than once",
        ),
        (
            peaked_loop(json!([{"feature": "F4"}, {"feature": "F4"}])),
            "a curve feature is a guide curve of the loop more than once",
        ),
        // The surface runs through a feature's curve: it has no face beside
        // it nor a plane to meet.
        (
            json!({"type": "boundary_surface",
                   "boundary": [{"feature": "F2", "continuity": "g1"},
                                {"sketch": "F1", "curves": ["c8", "c9", "c10"]}]}),
            "a curve feature's curve in a boundary loop has no continuity",
        ),
        (
            peaked_loop(json!([{"feature": "F4", "continuity": "g1"}])),
            "a guide curve has no continuity",
        ),
        // Taken whole: no portions, no chain.
        (
            json!({"type": "boundary_surface",
                   "boundary": [{"feature": "F2", "chain": true},
                                {"sketch": "F1", "curves": ["c8", "c9", "c10"]}]}),
            "sketch curves of a boundary need their sketch",
        ),
    ] {
        let message = refused(&mut doc, value.clone());
        assert!(message.contains(expected), "{value}: {message}");
    }
    // Nothing was added.
    assert!(doc.feature(uid("F5")).is_none());
}

/// A curve feature whose curve is in two stretches apart (a Move that
/// copies both blends 5 mm up, one curve of the two blends' pieces) fails
/// the fill in words naming the input, as a boundary curve and as a guide.
#[test]
fn a_curve_in_stretches_apart_fails_the_fill_naming_its_input() {
    let mut doc = bridge();
    assert_eq!(
        add(
            &mut doc,
            json!({"type": "move", "bodies": [], "curves": ["F3", "F4"], "copy": true,
                   "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 5}})
        ),
        "F5"
    );
    ok(&doc, "F5");
    let mut guided = bridge_loop();
    guided["guides"] = json!([{"feature": "F5"}]);
    add(&mut doc, guided);
    let FeatureStatus::Failed(error) = status(&doc, "F6") else {
        panic!("F6 did not fail: {:?}", status(&doc, "F6"));
    };
    assert!(
        error
            .message
            .contains("a guide curve of the loop is not one continuous curve"),
        "{error:?}"
    );
    assert!(
        error.agent_text().contains("the curve of Move1"),
        "{error:?}"
    );
    // As a boundary curve in place of the second blend.
    let mut bounded = bridge_loop();
    bounded["boundary"][1] = json!({"feature": "F5"});
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F6", "def": bounded}),
    );
    let FeatureStatus::Failed(error) = status(&doc, "F6") else {
        panic!("F6 did not fail: {:?}", status(&doc, "F6"));
    };
    assert!(
        error
            .message
            .contains("a boundary curve of the loop is not one continuous curve"),
        "{error:?}"
    );
}
