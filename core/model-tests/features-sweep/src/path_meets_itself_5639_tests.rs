// SPDX-License-Identifier: MIT
//! A Sweep's, Pipe's or Loft's path that meets itself or passes closer to
//! itself than the profile is wide, across its pieces (mitcad#5639), with
//! the mock kernel: a 3D sketch of five lines corner to corner and a
//! fit-point spline through their six points, as a report had it. The
//! spline picked alone is a path the sweep and the pipe build along; with
//! Chain Selection the lines join it into a closed loop that touches
//! itself at the corners the spline runs through: the Sweep, the Pipe and
//! a Loft through it as a rail refuse it in words before the geometry
//! kernel is asked, say that Chain Selection took the joined curves, and
//! paint the place on hover. A planar sketch's chain that crosses itself,
//! a planar chain and a chain of edges whose legs lie closer than the
//! section is wide are refused too; with a narrower section they build.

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

fn failure(doc: &Document<MockKernel>, feature: &str) -> FeatureError {
    match status(doc, feature) {
        FeatureStatus::Failed(error) => error,
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

/// The kernel specs of a feature: none when it was refused before the
/// kernel was asked.
fn asked(doc: &Document<MockKernel>, kind: &str, feature: &str) -> usize {
    let lead = format!("{kind} {feature} ");
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(&lead))
        .count()
}

/// The six points of the 3D sketch: from the origin along X, Y, Z, back
/// along X and on along Y.
const CORNERS: [[f64; 3]; 6] = [
    [0.0, 0.0, 0.0],
    [84.4, 0.0, 0.0],
    [84.4, 130.02, 0.0],
    [84.4, 130.02, 115.9],
    [-20.69, 130.02, 115.9],
    [-25.18, 19.93, 115.9],
];

/// 3DSketch1 (F1): lines c3, c5, c7, c9 and c11 from corner to corner
/// and the fit-point spline c12 through all six corners.
fn sketch3d(doc: &mut Document<MockKernel>) -> String {
    let ids = ["p1", "p2", "p4", "p6", "p8", "p10"];
    let points: Vec<Value> = ids
        .iter()
        .zip(CORNERS)
        .map(|(id, at)| json!({"id": id, "at": at}))
        .collect();
    let mut curves: Vec<Value> = ["c3", "c5", "c7", "c9", "c11"]
        .iter()
        .enumerate()
        .map(|(k, id)| json!({"id": id, "type": "line", "start": ids[k], "end": ids[k + 1]}))
        .collect();
    curves.push(json!({"id": "c12", "type": "fitted_spline", "points": ids}));
    add(
        doc,
        json!({"type": "spatial_sketch", "support": "xy", "points": points, "curves": curves}),
    )
}

/// The spline c12 as a path, with or without Chain Selection.
fn spline_path(sketch: &str, chain: bool) -> Value {
    json!({"spatial_sketch": sketch, "curves": ["c12"], "chain": chain})
}

/// The distance from `p` to the segment from `a` to `b`.
fn off_segment(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let d: Vec<f64> = (0..3).map(|k| b[k] - a[k]).collect();
    let w: Vec<f64> = (0..3).map(|k| p[k] - a[k]).collect();
    let dd: f64 = d.iter().map(|v| v * v).sum();
    let t = if dd > 0.0 {
        (d.iter().zip(&w).map(|(x, y)| x * y).sum::<f64>() / dd).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (0..3)
        .map(|k| (a[k] + t * d[k] - p[k]).powi(2))
        .sum::<f64>()
        .sqrt()
}

/// The one place lies on one of the lines: where the spline touches
/// them.
fn on_the_lines(places: &[NoticePlace]) {
    match places {
        [NoticePlace::Point { at }] => {
            let least = CORNERS
                .windows(2)
                .map(|w| off_segment(*at, w[0], w[1]))
                .fold(f64::INFINITY, f64::min);
            assert!(
                least <= 0.05,
                "the place {at:?} is {least} mm off the lines"
            );
        }
        other => panic!("one point expected: {other:?}"),
    }
}

/// The refusal says in words that the path meets itself and that Chain
/// Selection took the joined curves; no names, ids or coordinates.
fn refused_in_words(error: &FeatureError, what: &str) {
    assert!(
        error
            .message
            .contains(&format!("{what} crosses or touches itself")),
        "{error:?}"
    );
    assert!(
        error
            .message
            .contains("Chain Selection also took the curves joined to the picked ones"),
        "{error:?}"
    );
    assert!(
        !error.message.contains("invalid shape"),
        "{:?}",
        error.message
    );
    assert!(
        user_text_leaks(&error.message).is_none(),
        "{:?} names what a person does not see",
        error.message
    );
    assert!(!error.message.contains('('), "{error:?}");
}

#[test]
fn the_route_of_the_spline_is_the_closed_loop_only_with_chain_selection() {
    let mut doc = Document::new(MockKernel::default());
    let sketch = sketch3d(&mut doc);
    let route = |doc: &Document<MockKernel>, chain: bool| {
        query(
            doc,
            json!({"query": "sketch3d", "uid": sketch,
                   "path": {"curves": ["c12"], "chain": chain}}),
        )["route"]
            .clone()
    };
    let alone = route(&doc, false);
    assert_eq!(alone["curves"], json!(["c12"]), "{alone}");
    assert_eq!(alone["closed"], false, "{alone}");
    let chained = route(&doc, true);
    assert_eq!(
        chained["curves"].as_array().map(Vec::len),
        Some(6),
        "{chained}"
    );
    assert_eq!(chained["closed"], true, "{chained}");
}

#[test]
fn a_sweep_along_the_chained_loop_is_refused_and_along_the_spline_builds() {
    let mut doc = Document::new(MockKernel::default());
    let sketch = sketch3d(&mut doc);
    // An 8 mm circle on the YZ plane, at the spline's start.
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "yz"}));
    let circle = command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F2", "center": [0, 0], "diameter": 8}),
    );
    let region = circle["region"].as_str().expect("a region").to_owned();
    let sweep = |chain: bool| {
        json!({"type": "sweep", "profiles": [{"sketch": "F2", "region": region}],
               "path": spline_path(&sketch, chain), "operation": "new_body"})
    };
    let chained = add(&mut doc, sweep(true));
    let error = failure(&doc, &chained);
    refused_in_words(&error, "the path");
    assert!(
        error
            .message
            .contains("turn it off to sweep along the picked curves alone"),
        "{error:?}"
    );
    on_the_lines(&error.places);
    assert_eq!(asked(&doc, "sweep", &chained), 0, "the kernel was asked");
    // The spline alone does not meet itself: the sweep builds.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": chained, "def": sweep(false)}),
    );
    assert_eq!(status(&doc, &chained), FeatureStatus::Ok);
    assert!(
        asked(&doc, "sweep", &chained) >= 1,
        "the kernel was not asked"
    );
}

#[test]
fn a_pipe_along_the_chained_loop_is_refused_and_along_the_spline_builds() {
    let mut doc = Document::new(MockKernel::default());
    let sketch = sketch3d(&mut doc);
    let pipe = |chain: bool| {
        json!({"type": "pipe", "path": spline_path(&sketch, chain), "size": 8,
               "operation": "new_body"})
    };
    let chained = add(&mut doc, pipe(true));
    let error = failure(&doc, &chained);
    refused_in_words(&error, "the path");
    assert!(
        error
            .message
            .contains("turn it off to run the pipe along the picked curves alone"),
        "{error:?}"
    );
    on_the_lines(&error.places);
    assert_eq!(asked(&doc, "pipe", &chained), 0, "the kernel was asked");
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": chained, "def": pipe(false)}),
    );
    assert_eq!(status(&doc, &chained), FeatureStatus::Ok);
    assert!(
        asked(&doc, "pipe", &chained) >= 1,
        "the kernel was not asked"
    );
}

#[test]
fn a_loft_through_the_chained_loop_as_a_rail_is_refused() {
    let mut doc = Document::new(MockKernel::default());
    let sketch = sketch3d(&mut doc);
    // Two 10 mm circles, on the XY and the YZ plane.
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F2", "center": [0, 0], "diameter": 10}),
    );
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "yz"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F3", "center": [0, 5], "diameter": 10}),
    );
    let loft = add(
        &mut doc,
        json!({"type": "loft", "sections": [
                {"type": "profile", "sketch": "F2", "region": "r{c1}"},
                {"type": "profile", "sketch": "F3", "region": "r{c1}"}],
               "rails": [spline_path(&sketch, true)], "operation": "new_body"}),
    );
    let error = failure(&doc, &loft);
    refused_in_words(&error, "a rail");
    on_the_lines(&error.places);
    assert_eq!(asked(&doc, "loft", &loft), 0, "the kernel was asked");
}

/// Sketch1 (F1) on XY with the lines `ends` (start, end) in turn; their
/// curve ids.
fn planar_lines(doc: &mut Document<MockKernel>, ends: &[([f64; 2], [f64; 2])]) -> Vec<String> {
    command(doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    ends.iter()
        .map(|(a, b)| {
            command(
                doc,
                json!({"cmd": "sketch.add_line", "sketch": "F1", "start": a, "end": b}),
            )["made"][0]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

#[test]
fn a_planar_chain_that_crosses_itself_is_refused_where_it_crosses() {
    let mut doc = Document::new(MockKernel::default());
    // Along X, up, and back down across the first line at (26.667, 0).
    let lines = planar_lines(
        &mut doc,
        &[
            ([0.0, 0.0], [40.0, 0.0]),
            ([40.0, 0.0], [40.0, 20.0]),
            ([40.0, 20.0], [20.0, -10.0]),
        ],
    );
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"sketch": "F1", "curves": [lines[0]], "chain": true},
               "size": 2, "operation": "new_body"}),
    );
    let error = failure(&doc, &pipe);
    refused_in_words(&error, "the path");
    match error.places.as_slice() {
        [NoticePlace::Point { at }] => {
            let crossing = [80.0 / 3.0, 0.0, 0.0];
            let off = (0..3)
                .map(|k| (at[k] - crossing[k]).powi(2))
                .sum::<f64>()
                .sqrt();
            assert!(off <= 0.05, "the crossing is painted at {at:?}");
        }
        other => panic!("one point expected: {other:?}"),
    }
    assert_eq!(asked(&doc, "pipe", &pipe), 0, "the kernel was asked");
    // The same lines listed one by one: no Chain Selection to name.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": pipe, "def": {"type": "pipe",
               "path": {"sketch": "F1", "curves": lines}, "size": 2, "operation": "new_body"}}),
    );
    let error = failure(&doc, &pipe);
    assert!(
        error.message.contains(
            "the path crosses or touches itself, so the pipe along it would cross itself there; \
             change the path so that it does not"
        ),
        "{error:?}"
    );
}

#[test]
fn a_planar_chain_whose_legs_lie_closer_than_the_section_is_refused() {
    let mut doc = Document::new(MockKernel::default());
    // A U: two 40 mm legs 10 mm apart.
    let lines = planar_lines(
        &mut doc,
        &[
            ([0.0, 0.0], [40.0, 0.0]),
            ([40.0, 0.0], [40.0, 10.0]),
            ([40.0, 10.0], [0.0, 10.0]),
        ],
    );
    let pipe = |size: f64| {
        json!({"type": "pipe", "path": {"sketch": "F1", "curves": [lines[0]], "chain": true},
               "size": size, "operation": "new_body"})
    };
    let wide = add(&mut doc, pipe(12.0));
    let error = failure(&doc, &wide);
    assert!(
        error.message.starts_with(
            "the path comes within 10 mm of itself, closer than the pipe's section of 12 mm is wide"
        ),
        "{error:?}"
    );
    assert!(
        error
            .message
            .contains("Chain Selection also took the curves joined to the picked ones"),
        "{error:?}"
    );
    assert!(user_text_leaks(&error.message).is_none(), "{error:?}");
    assert_eq!(error.places.len(), 2, "{error:?}");
    assert_eq!(asked(&doc, "pipe", &wide), 0, "the kernel was asked");
    // An 8 mm section fits between the legs.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": wide, "def": pipe(8.0)}),
    );
    assert_eq!(status(&doc, &wide), FeatureStatus::Ok);
}

#[test]
fn a_chain_of_edges_whose_legs_lie_closer_than_the_section_is_refused() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 40, "width": 30, "height": 20, "operation": "new_body"}}),
    );
    // The box's top front, right and back edges: a U of two 40 mm legs
    // 30 mm apart.
    let edges = [
        ("E{F1:side0|F1:top}", [0.0, 0.0, 20.0], [40.0, 0.0, 20.0]),
        ("E{F1:side1|F1:top}", [40.0, 0.0, 20.0], [40.0, 30.0, 20.0]),
        ("E{F1:side2|F1:top}", [40.0, 30.0, 20.0], [0.0, 30.0, 20.0]),
    ];
    let mut names = Vec::new();
    for (name, start, end) in edges {
        let key = name
            .parse::<mitcad_model::topo::TopoName>()
            .unwrap()
            .to_string();
        doc.kernel()
            .named_curves
            .borrow_mut()
            .insert(key.clone(), Curve3::Line { start, end });
        names.push(key);
    }
    let pipe = |size: f64| {
        json!({"type": "pipe", "path": {"body": "F1.b0", "edges": names}, "size": size,
               "operation": "new_body"})
    };
    let wide = add(&mut doc, pipe(40.0));
    let error = failure(&doc, &wide);
    assert!(
        error.message.starts_with(
            "the path comes within 30 mm of itself, closer than the pipe's section of 40 mm is wide, \
             so the pipe would pass through itself there; make the section smaller than 30 mm"
        ),
        "{error:?}"
    );
    assert!(user_text_leaks(&error.message).is_none(), "{error:?}");
    assert_eq!(asked(&doc, "pipe", &wide), 0, "the kernel was asked");
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": wide, "def": pipe(20.0)}),
    );
    assert_eq!(status(&doc, &wide), FeatureStatus::Ok);
}
