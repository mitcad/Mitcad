// SPDX-License-Identifier: MIT
//! An Intersection Curve in several runs apart (mitcad#6788, GitHub
//! mitcad/Mitcad#1950) with the mock kernel: every run kept, in order from
//! the start, named on across them and drawn apart; a Keep Point keeps the
//! run nearest to it; every feature that needs one continuous curve refuses
//! several runs in words, and takes the run kept; a sketch's Project and
//! Intersect and a surface extrusion take every run; a Blend Curve its
//! ends; the point is saved and turned by Reorient Design. The geometry is
//! checked with the real kernel by `tools/cli/tests/curve_runs_6788.json`
//! and its siblings (`tools/cli/ctests/curve-runs-6788.cmake`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::notice::FeatureError;
use mitcad_model::reorient::{Turn, TurnAxis};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

type Point = [f64; 3];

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

fn edit(doc: &mut Document<MockKernel>, feature: &str, def: Value) {
    command(
        doc,
        json!({"cmd": "edit_feature", "uid": feature, "def": def}),
    );
}

fn line(start: Point, end: Point) -> Curve3 {
    Curve3::Line { start, end }
}

/// A box on XY, x from `x` to 20 on, y 5 to 15, z 0 to 10.
fn box_at(x: f64) -> Value {
    json!({"type": "box", "plane": "xy", "corner": [x, 5], "length": 20,
           "width": 10, "height": 10, "operation": "new_body"})
}

/// The curve of the two boxes, with a keep point or none.
fn crossing(keep: Option<Point>) -> Value {
    let mut def = json!({"type": "intersection_curve",
        "first": {"geometry": [{"body": "F1.b0"}]},
        "second": {"geometry": [{"body": "F2.b0"}]}});
    if let Some(point) = keep {
        def["keep"] = json!(point);
    }
    def
}

/// A point beside the near run (y = 5), and one beside the far run (y = 30).
const NEAR: Point = [10.0, 8.0, 0.0];
const FAR: Point = [45.0, 28.0, 1.0];

fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    // The far run first, running towards the origin's end; the near one in
    // two pieces, listed from its far end.
    *kernel.crossing.borrow_mut() = Some(vec![
        line([50.0, 30.0, 0.0], [0.0, 30.0, 0.0]),
        line([50.0, 5.0, 0.0], [20.0, 5.0, 0.0]),
        line([0.0, 5.0, 0.0], [20.0, 5.0, 0.0]),
    ]);
    kernel
}

/// Box1 (F1), x 0 to 20, Box2 (F2), x 30 to 50, and IntersectionCurve1 (F3)
/// of them, which the kernel gives in two runs along X: at y = 5 (two
/// pieces) and at y = 30 (one), both x 0 to 50.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    assert_eq!(add(&mut doc, box_at(0.0)), "F1");
    assert_eq!(add(&mut doc, box_at(30.0)), "F2");
    assert_eq!(add(&mut doc, crossing(None)), "F3");
    ok(&doc, "F3");
    doc
}

/// The names and ends of a feature's curve's pieces, in its order.
fn pieces(doc: &Document<MockKernel>, feature: &str) -> Vec<(String, Point, Point)> {
    doc.feature_curve(uid(feature))
        .expect("a curve")
        .iter()
        .map(|p| match &p.curve {
            Curve3::Line { start, end } => (p.name.clone(), *start, *end),
            other => panic!("a line, not {other:?}"),
        })
        .collect()
}

fn piece(name: &str, start: Point, end: Point) -> (String, Point, Point) {
    (name.to_owned(), start, end)
}

/// The runs a feature's curve is drawn as.
fn drawn_runs(doc: &Document<MockKernel>, feature: &str) -> usize {
    let curves = query(doc, json!({"query": "feature_curves"}));
    let curve = curves
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["uid"] == feature)
        .unwrap_or_else(|| panic!("no {feature} in {curves}"));
    curve["polylines"].as_array().map_or(1, Vec::len)
}

/// Refused as a curve in `runs` runs: in words, without the feature's name
/// or id, which the agents' text has.
fn refused_in_runs(error: &FeatureError, name: &str, runs: usize, what: &str) {
    assert!(
        error
            .message
            .contains(&format!("the curve is in {runs} separate runs")),
        "{what}: {error:?}"
    );
    assert!(!error.message.contains(name), "{what}: {error:?}");
    assert!(
        error
            .agent_text()
            .contains(&format!("the curve of {name} is in {runs} separate runs")),
        "{what}: {error:?}"
    );
}

#[test]
fn every_run_is_kept_in_order_and_a_keep_point_keeps_one() {
    let mut doc = design();
    let near = [
        ([0.0, 5.0, 0.0], [20.0, 5.0, 0.0]),
        ([20.0, 5.0, 0.0], [50.0, 5.0, 0.0]),
    ];
    let far = ([0.0, 30.0, 0.0], [50.0, 30.0, 0.0]);
    // From the end nearer to the origin, the nearer run first; the names go
    // on across the runs.
    let whole = vec![
        piece("F3:curve1", near[0].0, near[0].1),
        piece("F3:curve2", near[1].0, near[1].1),
        piece("F3:curve3", far.0, far.1),
    ];
    assert_eq!(pieces(&doc, "F3"), whole);
    assert_eq!(drawn_runs(&doc, "F3"), 2);
    // A preview draws them so too.
    let previewed = doc
        .preview(&json!({"cmd": "add_feature", "def": crossing(None)}).to_string())
        .expect("a preview");
    let previewed: Value = serde_json::from_str(&previewed).unwrap();
    doc.clear_preview();
    assert_eq!(
        previewed["curve"]["polylines"].as_array().map(Vec::len),
        Some(2),
        "{previewed}"
    );

    // The run nearest the point, its names from curve1 on.
    edit(&mut doc, "F3", crossing(Some(FAR)));
    ok(&doc, "F3");
    assert_eq!(pieces(&doc, "F3"), [piece("F3:curve1", far.0, far.1)]);
    assert_eq!(drawn_runs(&doc, "F3"), 1);
    edit(&mut doc, "F3", crossing(Some(NEAR)));
    assert_eq!(pieces(&doc, "F3"), whole[..2]);

    // Saved and read back with its point; without one no field is written.
    let saved = doc.to_json();
    let kept = |saved: &str| -> Option<Point> {
        let file: Value = serde_json::from_str(saved).unwrap();
        file["features"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["type"] == "intersection_curve")
            .expect("the curve saved")
            .get("keep")
            .map(|point| serde_json::from_value(point.clone()).expect("a point"))
    };
    assert_eq!(kept(&saved), Some(NEAR));
    let mut loaded = Document::from_json(&saved, kernel()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert_eq!(pieces(&loaded, "F3"), whole[..2]);
    edit(&mut doc, "F3", crossing(None));
    assert_eq!(kept(&doc.to_json()), None);
    assert_eq!(pieces(&doc, "F3"), whole);
}

/// A plane across two boxes apart: two closed loops of four lines each,
/// the one nearer the origin first; the point keeps either.
#[test]
fn a_plane_across_two_bodies_gives_a_loop_on_each() {
    let mut doc = design();
    let section = |keep: Option<Point>| {
        let mut def = json!({"type": "intersection_curve",
            "first": {"geometry": [{"origin": [0, 0, 5], "normal": [0, 0, 1]}]},
            "second": {"geometry": [{"body": "F2.b0"}, {"body": "F1.b0"}]}});
        if let Some(point) = keep {
            def["keep"] = json!(point);
        }
        def
    };
    let curve = add(&mut doc, section(None));
    ok(&doc, &curve);
    let made = pieces(&doc, &curve);
    assert_eq!(made.len(), 8, "{made:?}");
    assert!(
        made[..4]
            .iter()
            .all(|(_, a, b)| a[0] <= 20.0 && b[0] <= 20.0),
        "{made:?}"
    );
    assert!(
        made[4..]
            .iter()
            .all(|(_, a, b)| a[0] >= 30.0 && b[0] >= 30.0),
        "{made:?}"
    );
    assert_eq!(made[7].0, format!("{curve}:curve8"));
    assert_eq!(drawn_runs(&doc, &curve), 2);
    // A closed loop has no end for a Blend Curve, wherever its pieces join.
    let across = add(&mut doc, straight([60.0, 0.0, 0.0], [70.0, 0.0, 0.0]));
    let blend = add(&mut doc, blend_from(&across, &curve, "end"));
    assert!(
        failure(&doc, &blend)
            .message
            .contains("a closed curve has no end"),
        "{:?}",
        failure(&doc, &blend)
    );
    edit(&mut doc, &curve, section(Some([48.0, 10.0, 9.0])));
    let made = pieces(&doc, &curve);
    assert_eq!(made.len(), 4, "{made:?}");
    assert!(made.iter().all(|(_, a, _)| a[0] >= 30.0), "{made:?}");
}

/// A 3D sketch on XY with one line, c3, from `a` to `b`.
fn straight(a: Point, b: Point) -> Value {
    json!({"type": "spatial_sketch", "support": "xy",
           "points": [{"id": "p1", "at": a}, {"id": "p2", "at": b}],
           "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}]})
}

/// A Blend Curve from the end of the line of `sketch` to an end of the
/// curve of `feature`.
fn blend_from(sketch: &str, feature: &str, end: &str) -> Value {
    json!({"type": "blend_curve",
        "first": {"curve": {"sketch": sketch, "curve": "c3"}, "end": "end",
                  "continuity": "tangent"},
        "second": {"curve": {"feature": feature}, "end": end, "continuity": "tangent"}})
}

/// A new sketch on `plane` with a 4 mm circle at `center`: the sketch and
/// the circle's region.
fn circle_on(doc: &mut Document<MockKernel>, plane: &str, center: [f64; 2]) -> (String, String) {
    let sketch = command(doc, json!({"cmd": "sketch.create", "plane": plane}))["uid"]
        .as_str()
        .expect("a sketch uid")
        .to_owned();
    let made = command(
        doc,
        json!({"cmd": "sketch.add_circle", "sketch": sketch, "center": center, "diameter": 4}),
    );
    let region = made["region"].as_str().expect("a region").to_owned();
    (sketch, region)
}

#[test]
fn features_that_need_one_curve_refuse_two_runs_in_words_and_take_the_run_kept() {
    let mut doc = design();
    // Circles at both ends of the near run, for a sweep and lofts.
    let (start, first) = circle_on(&mut doc, "yz", [0.0, 5.0]);
    let plane = add(
        &mut doc,
        json!({"type": "construction_plane", "definition": {"type": "offset",
               "plane": "yz", "distance": 50}}),
    );
    let (end, second) = circle_on(&mut doc, &plane, [0.0, 5.0]);
    // A path beside it, 5 above, with a circle about its start.
    let beside = add(&mut doc, straight([0.0, 5.0, 5.0], [50.0, 5.0, 5.0]));
    let (above, third) = circle_on(&mut doc, "yz", [-5.0, 5.0]);
    let profile = json!([{"sketch": start, "region": first}]);
    let sections = json!([{"type": "profile", "sketch": start, "region": first},
                          {"type": "profile", "sketch": end, "region": second}]);
    let along = json!({"type": "along_path", "path": {"feature": "F3"}, "distance": 0.5});
    // Each feature that takes the curve as one, and whether it stands on
    // the near run alone (a rib or a web does not grow from a straight
    // curve; a boundary surface's refusal is its own test's).
    let uses = [
        (
            "a Sweep's path",
            json!({"type": "sweep", "profiles": profile, "path": {"feature": "F3"},
                   "operation": "new_body"}),
            true,
        ),
        (
            "a Sweep's Guide Rail",
            json!({"type": "sweep", "profiles": [{"sketch": above, "region": third}],
                   "path": {"spatial_sketch": beside, "curves": ["c3"]},
                   "guide_rail": {"feature": "F3"}, "operation": "new_body"}),
            true,
        ),
        (
            "a Pipe's path",
            json!({"type": "pipe", "path": {"feature": "F3"}, "size": 2,
                   "operation": "new_body"}),
            true,
        ),
        (
            "a Loft's centerline",
            json!({"type": "loft", "sections": sections, "centerline": {"feature": "F3"},
                   "operation": "new_body"}),
            true,
        ),
        (
            "a Loft's rail",
            json!({"type": "loft", "sections": sections, "rails": [{"feature": "F3"}],
                   "operation": "new_body"}),
            true,
        ),
        (
            "a Surface Loft's section",
            json!({"type": "loft", "sections": [
                       {"type": "feature_curve", "feature": "F3"},
                       {"type": "curves", "sketch": start, "curves": ["c1"]}],
                   "surface": true, "operation": "new_body"}),
            false,
        ),
        (
            "Pattern on Path",
            json!({"type": "path_pattern", "objects": {"type": "bodies", "bodies": ["F1.b0"]},
                   "path": {"feature": "F3"}, "quantity": 3, "distance": 50,
                   "distance_type": "extent", "start": 0, "along_path": false}),
            true,
        ),
        (
            "a construction plane along a path",
            json!({"type": "construction_plane", "definition": along}),
            true,
        ),
        (
            "a construction point along a path",
            json!({"type": "construction_point", "definition": along}),
            true,
        ),
        (
            "a Rib",
            json!({"type": "rib", "curves": {"feature": "F3"}, "thickness": 2,
                   "extent": {"type": "depth", "depth": 5}}),
            false,
        ),
        (
            "a Web",
            json!({"type": "web", "curves": {"feature": "F3"}, "thickness": 2,
                   "extent": {"type": "depth", "depth": 5}}),
            false,
        ),
    ];
    let mut made = Vec::new();
    for (what, def, stands) in uses {
        let feature = add(&mut doc, def);
        refused_in_runs(&failure(&doc, &feature), "IntersectionCurve1", 2, what);
        made.push((what, feature, stands));
    }
    // With a Keep Point the curve is one run, and they stand on it.
    edit(&mut doc, "F3", crossing(Some(NEAR)));
    for (what, feature, stands) in made {
        match status(&doc, &feature) {
            FeatureStatus::Failed(error) => {
                assert!(!stands, "{what}: {error:?}");
                assert!(
                    !error.agent_text().contains("separate runs"),
                    "{what}: {error:?}"
                );
            }
            now => assert!(!stands || now == FeatureStatus::Ok, "{what}: {now:?}"),
        }
    }
}

#[test]
fn a_sketch_and_a_surface_take_every_run() {
    let mut doc = design();
    // Project into a sketch on XY: both runs, from x 0 to 50.
    let flat = command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let flat = flat["uid"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": flat, "source": {"feature": "F3"},
               "linked": true}),
    );
    let points = |doc: &Document<MockKernel>, sketch: &str| -> Vec<[f64; 2]> {
        query(doc, json!({"query": "sketch", "uid": sketch}))["entities"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| serde_json::from_value(e["at"].clone()).ok())
            .collect()
    };
    let near = |points: &[[f64; 2]], p: [f64; 2]| {
        points
            .iter()
            .any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 1e-6)
    };
    let projected = points(&doc, &flat);
    for p in [[0.0, 5.0], [50.0, 5.0], [0.0, 30.0], [50.0, 30.0]] {
        assert!(near(&projected, p), "{p:?} in {projected:?}");
    }
    // Intersect with a sketch at x = 35: a point of each run.
    let plane = add(
        &mut doc,
        json!({"type": "construction_plane", "definition": {"type": "offset",
               "plane": "yz", "distance": 35}}),
    );
    let across = command(&mut doc, json!({"cmd": "sketch.create", "plane": plane}));
    let across = across["uid"].as_str().unwrap().to_owned();
    let crossed = command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": across, "source": {"feature": "F3"},
               "linked": true, "section": true}),
    );
    let found = crossed["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e.as_str().is_some_and(|e| e.starts_with('p')))
        .count();
    assert_eq!(found, 2, "{crossed}");
    // Extruded as a surface: no refusal, every run swept.
    let sheet = add(
        &mut doc,
        json!({"type": "extrude", "surface": true, "curves": {"feature": "F3"},
               "direction": [0, 0, 1], "extent": {"type": "distance", "distance": 10},
               "operation": "new_body"}),
    );
    ok(&doc, &sheet);
}

/// A Blend Curve joins the start of the first run or the end of the last.
#[test]
fn a_blend_joins_the_ends_of_the_first_and_the_last_run() {
    let mut doc = design();
    let from = add(&mut doc, straight([-20.0, 15.0, 0.0], [-10.0, 15.0, 0.0]));
    for (end, at) in [("start", [0.0, 5.0, 0.0]), ("end", [50.0, 30.0, 0.0])] {
        let blend = add(&mut doc, blend_from(&from, "F3", end));
        ok(&doc, &blend);
        let curve = doc.feature_curve(uid(&blend)).expect("a curve");
        let Curve3::BSpline { poles, .. } = &curve[0].curve else {
            panic!("a B-spline, not {:?}", curve[0].curve);
        };
        let last = poles.last().expect("poles");
        assert!(
            (0..3).all(|k| (last[k] - at[k]).abs() < 1e-9),
            "{end}: {last:?}"
        );
    }
}

/// Reorient Design turns the keep point with the design; Undo puts it back.
#[test]
fn reorient_design_turns_the_keep_point() {
    // (Extruded blocks: the mock kernel turns them with their sketches'
    // frames, its boxes only their corner.)
    let mut doc = Document::new(kernel());
    let bodies: Vec<String> = [0, 30]
        .iter()
        .map(|x| {
            let sketch = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"].clone();
            command(
                &mut doc,
                json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, 5],
                       "width": 20, "height": 10}),
            );
            let block = add(
                &mut doc,
                json!({"type": "extrude",
                       "profiles": [{"sketch": sketch,
                                     "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
                       "extent": {"type": "distance", "distance": 10},
                       "operation": "new_body"}),
            );
            ok(&doc, &block);
            format!("{block}.b0")
        })
        .collect();
    let curve = add(
        &mut doc,
        json!({"type": "intersection_curve",
               "first": {"geometry": [{"body": bodies[0]}]},
               "second": {"geometry": [{"body": bodies[1]}]}, "keep": FAR}),
    );
    ok(&doc, &curve);
    let kept = |doc: &Document<MockKernel>| match &doc.feature(uid(&curve)).expect("the curve").def
    {
        FeatureDef::IntersectionCurve(curve) => curve.keep,
        other => panic!("not an intersection curve: {other:?}"),
    };
    assert_eq!(kept(&doc), Some(FAR));
    command(
        &mut doc,
        json!({"cmd": "reorient_design", "axis": "x", "degrees": 90}),
    );
    assert_eq!(kept(&doc), Some(Turn::about(TurnAxis::X, 1).vector(FAR)));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(kept(&doc), Some(FAR));
}
