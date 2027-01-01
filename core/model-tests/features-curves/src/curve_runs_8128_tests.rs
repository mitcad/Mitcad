// SPDX-License-Identifier: MIT
//! Either end of each open run of a curve feature's curve in several runs
//! apart (mitcad#8128, GitHub mitcad/Mitcad#2153) with the mock kernel: the
//! `sketch_curve_ends` query gives the run at a click, a Blend Curve joins
//! any two of the free ends with the runs' directions and curvatures, saved
//! and reopened, following the runs when their order changes, and says when
//! its run is gone; a Curve on Face's held end meets the run picked, also
//! one of another component; Reorient Design turns the reference. With the
//! real kernel: `tools/cli/tests/blend_curve_runs_8128.json`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::reorient::{Turn, TurnAxis};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::TopoName;
use mitcad_model::transform::Transform;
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

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

fn line(start: Point, end: Point) -> Curve3 {
    Curve3::Line { start, end }
}

/// An arc of `radius` about `center` in XY, from its +X side round to `end`.
fn arc(center: Point, radius: f64, end: f64) -> Curve3 {
    Curve3::Conic {
        center,
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: radius,
        minor: radius,
        start: 0.0,
        end,
        closed: end == std::f64::consts::TAU,
    }
}

/// The arc from (20, 40) to (0, 60) about (0, 40), the line at y = 90 and
/// the circle about (100, 30).
fn others() -> [Curve3; 3] {
    [
        arc([0.0, 40.0, 0.0], 20.0, std::f64::consts::FRAC_PI_2),
        line([0.0, 90.0, 0.0], [50.0, 90.0, 0.0]),
        arc([100.0, 30.0, 0.0], 5.0, std::f64::consts::TAU),
    ]
}

/// A kernel whose crossings are these pieces.
fn kernel(pieces: Vec<Curve3>) -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    *kernel.crossing.borrow_mut() = Some(pieces);
    kernel
}

/// A box on XY, x from `x` to 20 on.
fn box_at(x: f64) -> Value {
    json!({"type": "box", "plane": "xy", "corner": [x, 5], "length": 20,
           "width": 10, "height": 10, "operation": "new_body"})
}

/// Two boxes (F1, F2) and their IntersectionCurve1 (F3), which the kernel
/// gives as its pieces.
fn crossing(doc: &mut Document<MockKernel>) -> String {
    let first = add(doc, box_at(0.0));
    let second = add(doc, box_at(30.0));
    let curve = add(
        doc,
        json!({"type": "intersection_curve",
               "first": {"geometry": [{"body": format!("{first}.b0")}]},
               "second": {"geometry": [{"body": format!("{second}.b0")}]}}),
    );
    assert_eq!(status(doc, &curve), FeatureStatus::Ok);
    curve
}

/// F3 in four runs: along X at y = 5, x 0 to 50, in two pieces that join at
/// x = 20; [`others`]: an arc, a line and a closed circle.
fn design() -> Document<MockKernel> {
    let [bend, far, ring] = others();
    let pieces = vec![
        ring,
        far,
        line([50.0, 5.0, 0.0], [20.0, 5.0, 0.0]),
        bend,
        line([0.0, 5.0, 0.0], [20.0, 5.0, 0.0]),
    ];
    let mut doc = Document::new(kernel(pieces));
    assert_eq!(crossing(&mut doc), "F3");
    doc
}

/// The kernel gives F3 as these pieces from now on; Box1 moved, so that it
/// is made again.
fn becomes(doc: &mut Document<MockKernel>, x: f64, pieces: Vec<Curve3>) {
    *doc.kernel().crossing.borrow_mut() = Some(pieces);
    command(
        doc,
        json!({"cmd": "edit_feature", "uid": "F1", "def": box_at(x)}),
    );
    assert_eq!(status(doc, "F3"), FeatureStatus::Ok);
}

/// What a click at `at` on `curve` takes.
fn clicked(doc: &Document<MockKernel>, curve: &str, at: Point) -> Value {
    query(
        doc,
        json!({"query": "sketch_curve_ends", "curve": {"feature": curve}, "at": at}),
    )
}

/// An end as a definition has it, on the run of F3 clicked at `at`.
fn end_at(doc: &Document<MockKernel>, at: Point, end: &str) -> Value {
    json!({"curve": {"feature": "F3"}, "end": end, "run": clicked(doc, "F3", at)["run"],
           "continuity": "curvature"})
}

fn close(a: Point, b: Point) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= 1e-6)
}

/// The blend's first or last point, its unit direction of travel there and
/// its curvature vector: one Bézier span of degree 5.
fn blend_end(doc: &Document<MockKernel>, blend: &str, last: bool) -> (Point, Point, Point) {
    assert_eq!(status(doc, blend), FeatureStatus::Ok);
    let curve = doc.feature_curve(uid(blend)).expect("a curve");
    let Curve3::BSpline { poles, .. } = &curve[0].curve else {
        panic!("a B-spline, not {curve:?}");
    };
    let mut poles = poles.clone();
    assert_eq!(poles.len(), 6);
    if last {
        poles.reverse();
    }
    let first: Point = std::array::from_fn(|k| 5.0 * (poles[1][k] - poles[0][k]));
    let second: Point =
        std::array::from_fn(|k| 20.0 * (poles[2][k] - 2.0 * poles[1][k] + poles[0][k]));
    let dot = |a: Point, b: Point| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let square = dot(first, first);
    let along = dot(second, first) / square;
    let way = if last { -1.0 } else { 1.0 } / square.sqrt();
    (
        poles[0],
        first.map(|v| v * way),
        std::array::from_fn(|k| (second[k] - along * first[k]) / square),
    )
}

fn assert_end(got: (Point, Point, Point), want: (Point, Point, Point), what: &str) {
    assert!(
        close(got.0, want.0) && close(got.1, want.1) && close(got.2, want.2),
        "{what}: {got:?}, not {want:?}"
    );
}

/// A line or an arc turned with the design.
fn turned(turn: Turn, mut piece: Curve3) -> Curve3 {
    match &mut piece {
        Curve3::Line { start, end } => {
            *start = turn.vector(*start);
            *end = turn.vector(*end);
        }
        Curve3::Conic {
            center,
            normal,
            x_axis,
            ..
        } => {
            *center = turn.vector(*center);
            *normal = turn.vector(*normal);
            *x_axis = turn.vector(*x_axis);
        }
        other => panic!("not turned here: {other:?}"),
    }
    piece
}

#[test]
fn a_blend_joins_any_free_end_of_the_open_runs_and_follows_its_run() {
    let mut doc = design();
    // Each run clicked: its two free ends, in several pieces not the joint
    // at (20, 5); the closed run has none.
    let runs: [(Point, [Point; 2]); 3] = [
        ([21.0, 5.0, 0.0], [[0.0, 5.0, 0.0], [50.0, 5.0, 0.0]]),
        ([14.1, 54.1, 0.0], [[20.0, 40.0, 0.0], [0.0, 60.0, 0.0]]),
        ([10.0, 90.0, 0.0], [[0.0, 90.0, 0.0], [50.0, 90.0, 0.0]]),
    ];
    for (i, (at, ends)) in runs.iter().enumerate() {
        let answer = clicked(&doc, "F3", *at);
        assert_eq!(answer["run"]["picked"], json!(i), "{answer}");
        for (side, end) in ["start", "end"].iter().enumerate() {
            let place: Point = serde_json::from_value(answer[*end].clone()).unwrap();
            assert!(close(place, ends[side]), "{answer}");
            // Joined to an end of another run.
            let other = end_at(&doc, runs[(i + 1) % 3].0, "end");
            let first = end_at(&doc, *at, end);
            let blend = add(
                &mut doc,
                json!({"type": "blend_curve", "first": first, "second": other}),
            );
            assert!(close(blend_end(&doc, &blend, false).0, ends[side]));
            assert!(close(
                blend_end(&doc, &blend, true).0,
                runs[(i + 1) % 3].1[1]
            ));
            command(&mut doc, json!({"cmd": "undo"}));
        }
    }
    assert_eq!(
        clicked(&doc, "F3", [100.0, 35.0, 0.0]),
        json!({"no_ends": true})
    );

    // The first run's end to the middle run's start, which the whole curve's
    // start and end do not reach: on along X, and into the arc along +Y with
    // its curvature, towards (0, 40).
    let first = end_at(&doc, runs[0].0, "end");
    let second = end_at(&doc, runs[1].0, "start");
    let blend = add(
        &mut doc,
        json!({"type": "blend_curve", "first": first, "second": second}),
    );
    let leaves = |x: f64| ([x, 5.0, 0.0], [1.0, 0.0, 0.0], [0.0; 3]);
    let arrives = ([20.0, 40.0, 0.0], [0.0, 1.0, 0.0], [-0.05, 0.0, 0.0]);
    let joins = |doc: &Document<MockKernel>, x: f64, what: &str| {
        assert_end(blend_end(doc, &blend, false), leaves(x), what);
        assert_end(blend_end(doc, &blend, true), arrives, what);
    };
    joins(&doc, 50.0, "added");

    // Saved and read back as written.
    let saved = doc.to_json();
    let pieces = doc.kernel().crossing.borrow().clone().expect("the pieces");
    let mut loaded = Document::from_json(&saved, kernel(pieces)).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    joins(&loaded, 50.0, "reopened");

    // The first run farther from the origin and longer, now the second of
    // the curve: still that run's end.
    let [bend, far, ring] = others();
    let moved = line([47.0, 5.0, 0.0], [70.0, 5.0, 0.0]);
    becomes(
        &mut doc,
        1.0,
        vec![moved, bend.clone(), far.clone(), ring.clone()],
    );
    assert_eq!(
        clicked(&doc, "F3", [60.0, 5.0, 0.0])["run"]["picked"],
        json!(1)
    );
    joins(&doc, 70.0, "in another order");
    let kept = query(
        &doc,
        json!({"query": "sketch_curve_ends", "curve": {"feature": "F3"}, "run": first["run"]}),
    );
    assert_eq!(kept["end"], json!([70.0, 5.0, 0.0]), "{kept}");

    // The run gone: said, and no other run taken for it.
    becomes(&mut doc, 2.0, vec![bend, far, ring]);
    match status(&doc, &blend) {
        FeatureStatus::Failed(error) => assert!(
            error
                .message
                .contains("first end is on can no longer be found"),
            "{error:?}"
        ),
        now => panic!("the blend took another run: {now:?}"),
    }
}

/// Reorient Design turns the places of the runs with the design, and the
/// blend stays on the same ends of the same runs; Undo puts them back.
#[test]
fn reorient_design_turns_the_runs_of_a_blends_end() {
    // (Extruded blocks: the mock kernel turns them with their sketches'
    // frames, its boxes only their corner.)
    let [bend, far, ring] = others();
    let pieces = vec![line([0.0, 5.0, 0.0], [50.0, 5.0, 0.0]), bend, far, ring];
    let mut doc = Document::new(kernel(pieces.clone()));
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
            format!("{block}.b0")
        })
        .collect();
    let curve = add(
        &mut doc,
        json!({"type": "intersection_curve",
               "first": {"geometry": [{"body": bodies[0]}]},
               "second": {"geometry": [{"body": bodies[1]}]}}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    // From the line's far end to the arc's start.
    let first = clicked(&doc, &curve, [30.0, 5.0, 0.0])["run"].clone();
    let second = clicked(&doc, &curve, [14.1, 54.1, 0.0])["run"].clone();
    let blend = add(
        &mut doc,
        json!({"type": "blend_curve",
               "first": {"curve": {"feature": curve}, "end": "end", "run": first,
                         "continuity": "curvature"},
               "second": {"curve": {"feature": curve}, "end": "start", "run": second,
                          "continuity": "curvature"}}),
    );
    let runs = |doc: &Document<MockKernel>| match &doc.feature(uid(&blend)).expect("the blend").def
    {
        FeatureDef::BlendCurve(def) => [&def.first, &def.second]
            .map(|end| end.run.clone().expect("a run").ends)
            .concat(),
        other => panic!("not a blend curve: {other:?}"),
    };
    let before = runs(&doc);
    let joined = [false, true].map(|last| blend_end(&doc, &blend, last));
    assert!(close(joined[0].0, [50.0, 5.0, 0.0]), "{joined:?}");
    assert!(close(joined[1].0, [20.0, 40.0, 0.0]), "{joined:?}");

    // The kernel's pieces are set, so they are set turned for the turned
    // blocks.
    let turn = Turn::about(TurnAxis::X, 1);
    let pieces = pieces
        .into_iter()
        .map(|piece| turned(turn, piece))
        .collect();
    *doc.kernel().crossing.borrow_mut() = Some(pieces);
    command(
        &mut doc,
        json!({"cmd": "reorient_design", "axis": "x", "degrees": 90}),
    );
    let after: Vec<[Point; 2]> = before
        .iter()
        .map(|run| run.map(|p| turn.vector(p)))
        .collect();
    assert_eq!(runs(&doc), after);
    for (last, (point, way, bend)) in [false, true].into_iter().zip(joined) {
        assert_end(
            blend_end(&doc, &blend, last),
            (turn.vector(point), turn.vector(way), turn.vector(bend)),
            "turned",
        );
    }
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(runs(&doc), before);
}

#[test]
fn a_curve_on_a_face_is_held_at_the_run_picked_in_another_component() {
    // Rail, 10 mm along X, has a curve in three runs at y 6, 10 and 14, x 2
    // to 18; the root a 60 x 40 block 20 high.
    let run = |y: f64| line([2.0, y, 20.0], [18.0, y, 20.0]);
    let mut doc = Document::new(kernel(vec![run(6.0), run(10.0), run(14.0)]));
    let (_, occurrence) = doc
        .create_component(Some("Rail"), Transform::translation([10.0, 0.0, 0.0]), true)
        .unwrap();
    let curve = crossing(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let sketch = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .expect("a sketch")
        .to_owned();
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0], "width": 60,
               "height": 40}),
    );
    let region = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
    let block = add(
        &mut doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}),
    );
    let top = format!("{block}:end({region})")
        .parse::<TopoName>()
        .unwrap()
        .to_string();
    let picked = clicked(&doc, &curve, [17.0, 10.0, 20.0])["run"].clone();
    let mut def = json!({"type": "curve_on_face",
        "face": {"body": format!("{block}.b0"), "face": top},
        "points": [[13, 7, 20], [40, 30, 20]],
        "start": {"condition": "tangent", "curve": {"feature": curve}, "end": "end", "run": picked},
        "datum_links": {(curve.as_str()): {"source": occurrence.to_string()}}});
    let held = add(&mut doc, def.clone());
    assert_eq!(status(&doc, &held), FeatureStatus::Ok);
    // At the middle run's far end, on along it, though its fit point is
    // nearer to the first run's start.
    let spec = doc
        .kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with("curve_on_face_with_ends "))
        .cloned()
        .expect("a held curve");
    assert!(
        spec.contains("points: 28,10,20;") && spec.contains("start tangent 1,0,0;"),
        "{spec}"
    );
    // A run without the end of it that is met is refused.
    def["start"].as_object_mut().unwrap().remove("end");
    let refused = doc
        .command(&json!({"cmd": "add_feature", "def": def}).to_string())
        .expect_err("refused");
    assert!(
        refused.to_string().contains("takes `run` only"),
        "{refused}"
    );
}
