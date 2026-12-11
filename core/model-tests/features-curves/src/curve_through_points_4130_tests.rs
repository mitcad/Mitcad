// SPDX-License-Identifier: MIT
//! Curve Through Points (mitcad#4130, GitHub mitcad/Mitcad#1353) with the
//! mock kernel, in designs without a sketch for the route: a spline
//! through construction points of Points from Coordinates that are not in
//! one plane, free at both ends, Perpendicular to an origin plane and to a
//! box's face, Tangent to a construction plane; a straight path through
//! them with corner radii, a sharp corner at 0, a radius that does not fit
//! and two that overlap, each said in words with its corner marked; both
//! followed when a point, a support or a radius changes, a Pipe and a
//! Sweep along them made again; sketch points and fixed points as points;
//! the refusals; the design file, an edit and an undo keeping the order,
//! the ends and the radii; the preview's readout.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::notice::{FeatureError, NoticePlace, user_text_leaks};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-7;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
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

/// A failure's message for a person: in words, no ids or coordinates.
fn said(error: &FeatureError) -> String {
    let message = error.message.clone();
    assert!(user_text_leaks(&message).is_none(), "{message}");
    assert!(!message.contains('('), "{message}");
    message
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

/// What adding `def` is refused with.
fn refused(doc: &mut Document<MockKernel>, def: Value) -> String {
    let value = json!({"cmd": "add_feature", "def": def});
    doc.command(&value.to_string())
        .map(|r| panic!("{value} was added: {r}"))
        .unwrap_err()
        .to_string()
}

/// A point of Points from Coordinates in the component's frame.
fn coordinates(at: [f64; 3]) -> Value {
    json!({"type": "construction_point",
           "definition": {"type": "coordinates", "frame": "origin",
                          "x": at[0], "y": at[1], "z": at[2]}})
}

/// The points as construction points, one feature each; their uids.
fn points(doc: &mut Document<MockKernel>, rows: &[[f64; 3]]) -> Vec<String> {
    rows.iter()
        .map(|at| {
            let point = add(doc, coordinates(*at));
            ok(doc, &point);
            point
        })
        .collect()
}

/// Four points that are not in one plane: a cable's route.
const ROUTE: [[f64; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [40.0, 0.0, 10.0],
    [40.0, 30.0, 20.0],
    [80.0, 30.0, 0.0],
];

/// A Curve Through Points through these points, in order.
fn through(uids: &[String]) -> Value {
    json!({"type": "curve_through_points",
           "points": uids.iter().map(|u| json!({"at": u})).collect::<Vec<_>>()})
}

/// A straight one with these radii at the points (none where None).
fn straight(uids: &[String], radii: &[Option<f64>]) -> Value {
    let points: Vec<Value> = uids
        .iter()
        .zip(radii)
        .map(|(u, r)| match r {
            Some(r) => json!({"at": u, "radius": r}),
            None => json!({"at": u}),
        })
        .collect();
    json!({"type": "curve_through_points", "form": "straight", "points": points})
}

fn pieces(doc: &Document<MockKernel>, feature: &str) -> Vec<Curve3> {
    doc.feature_curve(uid(feature))
        .expect("a curve")
        .iter()
        .map(|p| p.curve.clone())
        .collect()
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= TOL)
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn unit(v: [f64; 3]) -> [f64; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / n, v[1] / n, v[2] / n]
}

/// A spline's point at `t` by de Boor's algorithm.
fn spline_at(curve: &Curve3, t: f64) -> [f64; 3] {
    let Curve3::BSpline {
        degree,
        poles,
        knots,
        ..
    } = curve
    else {
        panic!("not a spline: {curve:?}");
    };
    let p = *degree as usize;
    let n = poles.len();
    let mut span = p;
    while span + 1 < n && knots[span + 1] <= t {
        span += 1;
    }
    let mut d: Vec<[f64; 3]> = (0..=p).map(|j| poles[span - p + j]).collect();
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = span - p + j;
            let den = knots[i + p + 1 - r] - knots[i];
            let a = if den == 0.0 {
                0.0
            } else {
                (t - knots[i]) / den
            };
            let before = d[j - 1];
            d[j] = std::array::from_fn(|k| (1.0 - a) * before[k] + a * d[j][k]);
        }
    }
    d[p]
}

/// Whether the spline runs through `point`: at one of its knots (a knot
/// at each inner point) or at an end.
fn runs_through(curve: &Curve3, point: [f64; 3]) -> bool {
    let Curve3::BSpline { knots, .. } = curve else {
        panic!("not a spline: {curve:?}");
    };
    knots.iter().any(|t| near(spline_at(curve, *t), point))
}

/// The directions a spline leaves its first pole and reaches its last.
fn end_directions(curve: &Curve3) -> ([f64; 3], [f64; 3]) {
    let Curve3::BSpline { poles, .. } = curve else {
        panic!("not a spline: {curve:?}");
    };
    let n = poles.len();
    (
        unit(sub(poles[1], poles[0])),
        unit(sub(poles[n - 1], poles[n - 2])),
    )
}

fn line_ends(curve: &Curve3) -> ([f64; 3], [f64; 3]) {
    match curve {
        Curve3::Line { start, end } => (*start, *end),
        other => panic!("not a line: {other:?}"),
    }
}

#[test]
fn a_spline_through_construction_points_without_a_sketch() {
    let mut doc = Document::new(MockKernel::default());
    let uids = points(&mut doc, &ROUTE);
    let curve = add(&mut doc, through(&uids));
    assert_eq!(curve, "F5");
    ok(&doc, &curve);
    // No sketch in the design: the route is the points' own.
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let types: Vec<&str> = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        types,
        [
            "construction_point",
            "construction_point",
            "construction_point",
            "construction_point",
            "curve_through_points"
        ]
    );
    // One smooth piece through every point in order.
    let spline = pieces(&doc, &curve);
    assert_eq!(spline.len(), 1, "{spline:?}");
    let Curve3::BSpline { degree, poles, .. } = &spline[0] else {
        panic!("{spline:?}");
    };
    assert_eq!(*degree, 3);
    assert!(near(poles[0], ROUTE[0]) && near(poles[poles.len() - 1], ROUTE[3]));
    for point in ROUTE {
        assert!(runs_through(&spline[0], point), "{point:?}");
    }
    let names: Vec<String> = doc
        .feature_curve(uid(&curve))
        .unwrap()
        .iter()
        .map(|p| p.name.clone())
        .collect();
    assert_eq!(names, ["F5:curve1"]);
    // A curve feature: listed with the others, a Pipe's path.
    let listed = query(&doc, json!({"query": "feature_curves"}));
    assert!(
        listed.to_string().contains("CurveThroughPoints1"),
        "{listed}"
    );
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": curve}, "size": 4, "operation": "new_body"}),
    );
    ok(&doc, &pipe);

    // The third point moved: the spline runs through it there, and the
    // pipe is made again.
    let pipes = doc.kernel().count("pipe");
    let moved = [40.0, 45.0, 25.0];
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uids[2], "def": coordinates(moved)}),
    );
    ok(&doc, &curve);
    ok(&doc, &pipe);
    let spline = pieces(&doc, &curve);
    assert!(runs_through(&spline[0], moved));
    assert!(!runs_through(&spline[0], ROUTE[2]));
    assert!(
        doc.kernel().count("pipe") > pipes,
        "the pipe was made again"
    );
}

#[test]
fn sketch_points_and_fixed_points_are_points_too() {
    let mut doc = Document::new(MockKernel::default());
    let sketch = add(
        &mut doc,
        json!({"type": "spatial_sketch", "support": "xy",
               "points": [{"id": "p1", "at": [0, 0, 5]}, {"id": "p2", "at": [20, 10, 15]}]}),
    );
    let point = points(&mut doc, &[[10.0, -10.0, 10.0]]).remove(0);
    let curve = add(
        &mut doc,
        json!({"type": "curve_through_points",
               "points": [{"at": {"sketch": sketch, "point": "p1"}}, {"at": point},
                          {"at": {"sketch": sketch, "point": "p2"}},
                          {"at": {"point": [30, 0, 0]}}]}),
    );
    ok(&doc, &curve);
    let spline = pieces(&doc, &curve);
    for at in [
        [0.0, 0.0, 5.0],
        [10.0, -10.0, 10.0],
        [20.0, 10.0, 15.0],
        [30.0, 0.0, 0.0],
    ] {
        assert!(runs_through(&spline[0], at), "{at:?}");
    }
}

#[test]
fn a_spline_end_perpendicular_to_a_plane_or_a_face() {
    let mut doc = Document::new(MockKernel::default());
    // Box1 (F1): x 0 to 20, y 0 to 10, z 0 to 10, its top face at z = 10.
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.box_face_outlines.set(true);
    add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 20, "width": 10,
               "height": 10, "operation": "new_body"}),
    );
    // From above the box's top to a point beside it, ending on XY.
    let uids = points(
        &mut doc,
        &[
            [10.0, 5.0, 15.0],
            [30.0, 5.0, 25.0],
            [50.0, 20.0, 10.0],
            [60.0, 30.0, 0.0],
        ],
    );
    let mut def = through(&uids);
    def["start"] = json!({"condition": "perpendicular",
                          "support": {"body": "F1.b0", "face": "F1:top"}});
    def["end"] = json!({"condition": "perpendicular", "support": "xy"});
    let curve = add(&mut doc, def);
    ok(&doc, &curve);
    let spline = pieces(&doc, &curve);
    let (leaves, reaches) = end_directions(&spline[0]);
    // Up from the top, the way the next point lies; down into XY, the way
    // the curve comes to its end.
    assert!(near(leaves, [0.0, 0.0, 1.0]), "{leaves:?}");
    assert!(near(reaches, [0.0, 0.0, -1.0]), "{reaches:?}");
    for point in [[10.0, 5.0, 15.0], [60.0, 30.0, 0.0]] {
        assert!(runs_through(&spline[0], point), "{point:?}");
    }
    // Free ends again: the curve no longer leaves straight up.
    let free = add(&mut doc, through(&uids));
    let (leaves, _) = end_directions(&pieces(&doc, &free)[0]);
    assert!(leaves[0].abs() > 1e-3, "{leaves:?}");
}

#[test]
fn a_spline_end_tangent_to_a_construction_plane_follows_it() {
    let mut doc = Document::new(MockKernel::default());
    // Plane1 (F1) 10 above XY.
    add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 10}}),
    );
    let uids = points(
        &mut doc,
        &[
            [0.0, 0.0, 10.0],
            [30.0, 10.0, 30.0],
            [60.0, -10.0, 20.0],
            [90.0, 0.0, 40.0],
        ],
    );
    let mut def = through(&uids);
    def["start"] = json!({"condition": "tangent", "support": "F1"});
    let curve = add(&mut doc, def);
    ok(&doc, &curve);
    let spline = pieces(&doc, &curve);
    // It leaves along the plane, towards the next point seen from above.
    let (leaves, _) = end_directions(&spline[0]);
    assert!(near(leaves, unit([30.0, 10.0, 0.0])), "{leaves:?}");
    assert!(runs_through(&spline[0], [0.0, 0.0, 10.0]));

    // The plane moved up 5: the start point is off it, said in words with
    // the point marked.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F1",
               "def": {"type": "construction_plane",
                       "definition": {"type": "offset", "plane": "xy", "distance": 15}}}),
    );
    let error = failure(&doc, &curve);
    assert_eq!(
        said(&error),
        "a tangent end's point must lie on its support: the marked end point is off the face \
         or plane; move the point onto it or take Perpendicular"
    );
    assert_eq!(error.places, [NoticePlace::point([0.0, 0.0, 10.0])]);
    // The point moved onto it again: the curve follows.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uids[0], "def": coordinates([0.0, 0.0, 15.0])}),
    );
    ok(&doc, &curve);
    let (leaves, _) = end_directions(&pieces(&doc, &curve)[0]);
    assert!(near(leaves, unit([30.0, 10.0, 0.0])), "{leaves:?}");

    // A next point straight above the start: no direction along the plane.
    let above = points(&mut doc, &[[0.0, 0.0, 40.0], [20.0, 0.0, 50.0]]);
    let mut def = through(&[uids[0].clone(), above[0].clone(), above[1].clone()]);
    def["start"] = json!({"condition": "tangent", "support": "F1"});
    let lone = add(&mut doc, def);
    let error = failure(&doc, &lone);
    assert!(
        said(&error).starts_with("the point next to the marked tangent end lies straight off"),
        "{}",
        error.message
    );
    assert_eq!(error.places, [NoticePlace::point([0.0, 0.0, 15.0])]);
    // An end Perpendicular there is made.
    let mut def = through(&[uids[0].clone(), above[0].clone(), above[1].clone()]);
    def["start"] = json!({"condition": "perpendicular", "support": "F1"});
    let up = add(&mut doc, def);
    ok(&doc, &up);
}

#[test]
fn a_straight_path_with_corner_radii() {
    let mut doc = Document::new(MockKernel::default());
    let uids = points(&mut doc, &ROUTE);
    // 5 mm at the second point, a sharp corner (0) at the third.
    let curve = add(
        &mut doc,
        straight(&uids, &[None, Some(5.0), Some(0.0), None]),
    );
    ok(&doc, &curve);
    let path = pieces(&doc, &curve);
    assert_eq!(path.len(), 4, "{path:?}");
    // The first segment stops where the arc begins, the arc ends where the
    // second segment starts; the sharp corner is the points' own.
    let (start, before_arc) = line_ends(&path[0]);
    assert!(near(start, ROUTE[0]));
    let Curve3::Conic {
        major, minor, end, ..
    } = &path[1]
    else {
        panic!("{:?}", path[1]);
    };
    assert!((major - 5.0).abs() < TOL && (minor - 5.0).abs() < TOL);
    let in_dir = unit(sub(ROUTE[1], ROUTE[0]));
    let out_dir = unit(sub(ROUTE[2], ROUTE[1]));
    let turn = (in_dir[0] * out_dir[0] + in_dir[1] * out_dir[1] + in_dir[2] * out_dir[2]).acos();
    assert!((end - turn).abs() < 1e-9);
    let setback = 5.0 * (turn / 2.0).tan();
    let expected: [f64; 3] = std::array::from_fn(|k| ROUTE[1][k] - in_dir[k] * setback);
    assert!(near(before_arc, expected), "{before_arc:?}");
    let (after_arc, corner) = line_ends(&path[2]);
    let expected: [f64; 3] = std::array::from_fn(|k| ROUTE[1][k] + out_dir[k] * setback);
    assert!(near(after_arc, expected), "{after_arc:?}");
    assert!(near(corner, ROUTE[2]));
    assert_eq!(line_ends(&path[3]), (ROUTE[2], ROUTE[3]));

    // A 3 mm circle swept along it.
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "yz"}));
    let sketch = "F6";
    let circle = command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": sketch, "center": [0, 0], "diameter": 3}),
    );
    let region = circle["region"].as_str().unwrap().to_owned();
    let sweep = add(
        &mut doc,
        json!({"type": "sweep", "profiles": [{"sketch": sketch, "region": region}],
               "path": {"feature": curve}, "operation": "new_body"}),
    );
    ok(&doc, &sweep);

    // The radius is a parameter: a larger one rounds more.
    let feature = query(&doc, json!({"query": "feature", "uid": curve}));
    let radius = feature["def"]["points"][1]["radius"]
        .as_str()
        .unwrap_or_else(|| panic!("{feature}"))
        .to_owned();
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": radius, "value": 12}),
    );
    ok(&doc, &curve);
    ok(&doc, &sweep);
    let Curve3::Conic { major, .. } = &pieces(&doc, &curve)[1] else {
        panic!()
    };
    assert!((major - 12.0).abs() < TOL);
    // One that runs past the 41 mm segment beside it: said, the corner
    // marked; the sweep along it fails with it.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": radius, "value": 500}),
    );
    let error = failure(&doc, &curve);
    assert_eq!(
        said(&error),
        "the radius at the marked corner does not fit: its arc would run past the end of a \
         straight segment beside it; give a smaller radius"
    );
    assert_eq!(error.places, [NoticePlace::point(ROUTE[1])]);
    assert!(!matches!(status(&doc, &sweep), FeatureStatus::Ok));
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": radius, "value": 0}),
    );
    ok(&doc, &curve);
    assert_eq!(pieces(&doc, &curve).len(), 3, "a sharp corner at 0");
}

#[test]
fn two_corner_radii_that_overlap_are_said_with_both_corners() {
    let mut doc = Document::new(MockKernel::default());
    // A step: 10 along X, 4 up, 10 along X again, right angles.
    let rows = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 0.0, 4.0],
        [20.0, 0.0, 4.0],
    ];
    let uids = points(&mut doc, &rows);
    let curve = add(
        &mut doc,
        straight(&uids, &[None, Some(3.0), Some(3.0), None]),
    );
    let error = failure(&doc, &curve);
    assert_eq!(
        said(&error),
        "the radii at the two marked corners overlap: their arcs together need more than the \
         straight segment between them; give smaller radii"
    );
    assert_eq!(
        error.places,
        [NoticePlace::point(rows[1]), NoticePlace::point(rows[2])]
    );
    // 2 and 2 take the 4 mm whole: the two arcs meet.
    let fits = add(
        &mut doc,
        straight(&uids, &[None, Some(2.0), Some(2.0), None]),
    );
    ok(&doc, &fits);
    let path = pieces(&doc, &fits);
    assert_eq!(path.len(), 4, "{path:?}");
    assert!(matches!(path[1], Curve3::Conic { .. }) && matches!(path[2], Curve3::Conic { .. }));
}

#[test]
fn what_cannot_be_a_curve_through_points_is_refused() {
    let mut doc = Document::new(MockKernel::default());
    let uids = points(&mut doc, &ROUTE[..3]);
    // One point.
    let error = refused(&mut doc, through(&uids[..1]));
    assert!(error.contains("pick two points or more"), "{error}");
    // A radius at an end.
    let error = refused(&mut doc, straight(&uids, &[Some(2.0), None, None]));
    assert!(
        error.contains("the first and the last point have no corner"),
        "{error}"
    );
    // A radius on a spline.
    let mut def = through(&uids);
    def["points"][1]["radius"] = json!(2);
    let error = refused(&mut doc, def);
    assert!(error.contains("a spline has no corners"), "{error}");
    // End conditions on a straight curve.
    let mut def = straight(&uids, &[None, None, None]);
    def["end"] = json!({"condition": "tangent", "support": "xy"});
    let error = refused(&mut doc, def);
    assert!(
        error.contains("end conditions belong to a spline"),
        "{error}"
    );
    // A negative radius.
    let error = refused(&mut doc, straight(&uids, &[None, Some(-1.0), None]));
    assert!(error.contains("cannot be negative"), "{error}");
    // A support that is no face or plane.
    let mut def = through(&uids);
    def["start"] = json!({"condition": "perpendicular", "support": "z"});
    refused(&mut doc, def);
    // The same point twice in a row: said with the place.
    let twice = add(
        &mut doc,
        through(&[uids[0].clone(), uids[1].clone(), uids[1].clone()]),
    );
    let error = failure(&doc, &twice);
    assert!(
        said(&error).starts_with("two points one after the other are at the same place"),
        "{}",
        error.message
    );
    assert_eq!(error.places, [NoticePlace::point(ROUTE[1])]);
    // Each point once: made.
    let curve = add(&mut doc, through(&uids));
    ok(&doc, &curve);
}

#[test]
fn the_design_keeps_the_order_the_ends_and_the_radii() {
    let mut doc = Document::new(MockKernel::default());
    let uids = points(&mut doc, &ROUTE);
    let mut spline = through(&uids);
    spline["start"] = json!({"condition": "perpendicular", "support": "xy"});
    spline["end"] = json!({"condition": "tangent", "support": "xy"});
    let ends = add(&mut doc, spline.clone());
    ok(&doc, &ends);
    let path = add(
        &mut doc,
        straight(&uids, &[None, Some(5.0), Some(3.0), None]),
    );
    ok(&doc, &path);
    let before = pieces(&doc, &path);
    let feature = query(&doc, json!({"query": "feature", "uid": ends}));
    assert_eq!(feature["def"]["start"], spline["start"], "{feature}");
    assert_eq!(feature["def"]["end"], spline["end"], "{feature}");
    assert!(feature["def"].get("form").is_none(), "{feature}");

    // Saved and opened again: the same curves.
    let saved = doc.to_json();
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.recompute();
    ok(&opened, &ends);
    ok(&opened, &path);
    assert_eq!(pieces(&opened, &path), before);
    assert_eq!(pieces(&opened, &ends), pieces(&doc, &ends));
    let feature = query(&opened, json!({"query": "feature", "uid": path}));
    let order: Vec<Value> = feature["def"]["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["at"].clone())
        .collect();
    assert_eq!(order, uids.iter().map(|u| json!(u)).collect::<Vec<_>>());
    assert_eq!(feature["def"]["form"], "straight");
    assert!(feature["def"]["points"][0].get("radius").is_none());
    assert!(feature["def"]["points"][3].get("radius").is_none());

    // An edit runs through the points the other way, its radii with them;
    // an undo brings the order and the radii back.
    let reversed: Vec<String> = uids.iter().rev().cloned().collect();
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": path,
               "def": straight(&reversed, &[None, Some(3.0), Some(5.0), None])}),
    );
    ok(&doc, &path);
    let edited = pieces(&doc, &path);
    assert_eq!(edited.len(), 5);
    assert!(near(line_ends(&edited[0]).0, ROUTE[3]));
    command(&mut doc, json!({"cmd": "undo"}));
    ok(&doc, &path);
    assert_eq!(pieces(&doc, &path), before);
    let feature = query(&doc, json!({"query": "feature", "uid": path}));
    assert_eq!(
        feature["def"]["points"][0]["at"],
        json!(uids[0]),
        "{feature}"
    );
}

#[test]
fn the_preview_reads_the_length_and_the_ends() {
    let mut doc = Document::new(MockKernel::default());
    let rows = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 20.0, 0.0]];
    let uids = points(&mut doc, &rows);
    let mut preview = |def: Value| -> Value {
        let command = json!({"cmd": "add_feature", "def": def});
        serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap()
    };
    let report = preview(straight(&uids, &[None, None, None]));
    let run = &report["curve_through_points"];
    assert!(
        (run["length"].as_f64().unwrap() - 30.0).abs() < 1e-6,
        "{report}"
    );
    assert_eq!(run["start"], json!([0.0, 0.0, 0.0]), "{report}");
    assert_eq!(run["direction"], json!([1.0, 0.0, 0.0]), "{report}");
    assert_eq!(run["end"], json!([10.0, 20.0, 0.0]), "{report}");
    assert_eq!(run["pieces"], 2, "{report}");
    assert!(report.get("composite_curve").is_none(), "{report}");
    // The view draws the previewed curve.
    assert!(report["curve"]["points"].is_array(), "{report}");
    // A curve that cannot be made has no readout.
    let report = preview(straight(&uids, &[None, Some(50.0), None]));
    assert!(report.get("curve_through_points").is_none(), "{report}");
}
