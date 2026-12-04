// SPDX-License-Identifier: MIT
//! The face's own edges in a sketch on a cylindrical or conical face
//! (mitcad#3324) with the mock kernel: the `plane_geometry` query lists the
//! edges and vertices on the sketch's face as in its plane, as their
//! developments (what `sketch.project` makes of them), and those off the
//! face, with `out_of_plane`, developed too, with their heights above the
//! face; a sketch point held on a projected end circle and on a straight
//! edge along the face follows the rod's length and radius; the same on a
//! cone. The application's constraint tools and Sketch Dimension pick from
//! this answer (tools/ui-scripts/sketch-curved-face-edges.mitcad-ui on
//! OCCT).

use std::f64::consts::{FRAC_PI_3, FRAC_PI_6, PI, TAU};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::{ConeFace, Curve3};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName, VertexName};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(
        &doc.query(&query.to_string())
            .unwrap_or_else(|e| panic!("{query}: {e}")),
    )
    .unwrap()
}

fn status_ok(doc: &Document<MockKernel>, feature: &str) {
    match doc.status(feature.parse().unwrap()) {
        Some(FeatureStatus::Ok) => {}
        other => panic!("{feature}: {other:?}"),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn near(v: &Value, p: [f64; 2]) -> bool {
    let q = xy(v);
    close(q[0], p[0]) && close(q[1], p[1])
}

/// The `plane_geometry` answer of a sketch (with `out_of_plane`, the items
/// off its face too).
fn plane_geometry(doc: &Document<MockKernel>, sketch: &str, out_of_plane: bool) -> Vec<Value> {
    query(
        doc,
        json!({"query": "plane_geometry", "sketch": sketch, "out_of_plane": out_of_plane}),
    )
    .as_array()
    .unwrap()
    .clone()
}

/// The item of that source.
fn item<'a>(items: &'a [Value], source: &str) -> &'a Value {
    items
        .iter()
        .find(|i| i["source"] == source)
        .unwrap_or_else(|| panic!("no {source} in {items:?}"))
}

/// A sketch entity's solved geometry by its id.
fn entity(doc: &Document<MockKernel>, sketch: &str, id: &str) -> Value {
    let s = query(doc, json!({"query": "sketch", "uid": sketch}));
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
        .clone()
}

fn point_at(doc: &Document<MockKernel>, sketch: &str, id: &str) -> [f64; 2] {
    xy(&entity(doc, sketch, id)["at"])
}

/// The body's faces by their roles: the side, the start and the end.
fn faces(doc: &Document<MockKernel>) -> (FaceName, FaceName, FaceName) {
    let shape = doc
        .body_shape(BodyUid::new(FeatureUid(2), 0))
        .expect("Body1")
        .clone();
    let role = |r: &str| {
        shape
            .faces
            .iter()
            .find(|f| f.role == r)
            .unwrap_or_else(|| panic!("no {r} face in {shape:?}"))
            .clone()
    };
    (role("side"), role("start"), role("end"))
}

fn edge(a: &FaceName, b: &FaceName) -> String {
    EdgeName::new(a.clone(), b.clone()).to_string()
}

fn circle(z: f64, radius: f64) -> Curve3 {
    Curve3::Conic {
        center: [0.0, 0.0, z],
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: radius,
        minor: radius,
        start: 0.0,
        end: TAU,
        closed: true,
    }
}

/// The rod's named edges where the mock kernel finds them: its end circles
/// (at z = 0 and `length`), a straight edge along its side at 60 degrees
/// (as a seam would be, named with a face `F2:seam`), and a line on its
/// top inside the side; a corner on the side at the straight edge's top.
struct Rod {
    bottom: String,
    top: String,
    straight: String,
    inside: String,
    corner: String,
}

fn rod_edges(doc: &Document<MockKernel>, radius: f64, length: f64) -> Rod {
    let (side, start, end) = faces(doc);
    let seam: FaceName = "F2:seam".parse().unwrap();
    let rod = Rod {
        bottom: edge(&side, &start),
        top: edge(&side, &end),
        straight: edge(&side, &seam),
        inside: edge(&end, &seam),
        corner: VertexName::new([side.clone(), end.clone(), seam.clone()])
            .unwrap()
            .to_string(),
    };
    let at = |r: f64, z: f64| [r * FRAC_PI_3.cos(), r * FRAC_PI_3.sin(), z];
    let mut curves = doc.kernel().named_curves.borrow_mut();
    curves.insert(rod.bottom.clone(), circle(0.0, radius));
    curves.insert(rod.top.clone(), circle(length, radius));
    curves.insert(
        rod.straight.clone(),
        Curve3::Line {
            start: at(radius, 0.0),
            end: at(radius, length),
        },
    );
    curves.insert(
        rod.inside.clone(),
        Curve3::Line {
            start: [radius / 2.0, 0.0, length],
            end: [0.0, radius / 2.0, length],
        },
    );
    *doc.kernel().extra_edges.borrow_mut() = vec![rod.straight.clone(), rod.inside.clone()];
    *doc.kernel().vertices.borrow_mut() = vec![
        (rod.corner.clone(), at(radius, length)),
        // The top's centre, on the axis: no place in the sketch.
        (
            "V{F2:end(r{c1})|F2:seam|F2:axis}".to_owned(),
            [0.0, 0.0, length],
        ),
    ];
    rod
}

/// Sketch1 (F1) with a circle of diameter 20 (d1) extruded 30 (d2) into the
/// rod F2.b0 along +Z; Sketch2 (F3) on its side, its origin on the +X side
/// at z = 0, x around the rod towards +Y, y up.
fn rod_sketch() -> (Document<MockKernel>, Rod) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 20}),
    );
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1}"}],
               "extent": {"type": "distance", "distance": 30}, "operation": "new_body"}}),
    );
    status_ok(&d, "F2");
    let rod = rod_edges(&d, 10.0, 30.0);
    let (side, _, _) = faces(&d);
    command(
        &mut d,
        json!({"cmd": "sketch.create",
               "plane": {"face": side.to_string(), "body": "F2.b0", "developed": {}}}),
    );
    status_ok(&d, "F3");
    (d, rod)
}

#[test]
fn the_rods_own_edges_are_in_a_sketch_on_its_side_as_their_developments() {
    let (d, rod) = rod_sketch();
    let s = query(&d, json!({"query": "sketch", "uid": "F3"}));
    assert!(near(&s["frame"]["x_axis"], [0.0, 1.0]), "{s}");
    let items = plane_geometry(&d, "F3", false);
    // The end circles are lines once around the rod, 2 pi 10 long, at
    // their heights; the straight edge a line along the rod at 10 pi / 3
    // around it; its corner at its top. Nothing else is on the face.
    let turn = TAU * 10.0;
    let bottom = item(&items, &rod.bottom);
    assert_eq!(bottom["kind"], "line", "{bottom}");
    assert!(near(&bottom["geometry"]["start"], [0.0, 0.0]), "{bottom}");
    assert!(near(&bottom["geometry"]["end"], [turn, 0.0]), "{bottom}");
    assert!(bottom.get("in_plane").is_none(), "{bottom}");
    let top = item(&items, &rod.top);
    assert!(near(&top["geometry"]["start"], [0.0, 30.0]), "{top}");
    assert!(near(&top["geometry"]["end"], [turn, 30.0]), "{top}");
    let around = 10.0 * FRAC_PI_3;
    let straight = item(&items, &rod.straight);
    assert_eq!(straight["kind"], "line", "{straight}");
    assert!(
        near(&straight["geometry"]["start"], [around, 0.0]),
        "{straight}"
    );
    assert!(
        near(&straight["geometry"]["end"], [around, 30.0]),
        "{straight}"
    );
    let corner = item(&items, &rod.corner);
    assert_eq!(corner["kind"], "vertex", "{corner}");
    assert!(near(&corner["geometry"]["at"], [around, 30.0]), "{corner}");
    assert_eq!(items.len(), 4, "{items:?}");

    // Out of the face (Sketch Dimension, mitcad#866): the line on the top
    // inside the side, developed (a quarter turn at the top), 5 below the
    // face; the top's centre on the axis has no place.
    let all = plane_geometry(&d, "F3", true);
    assert_eq!(all.len(), 5, "{all:?}");
    let inside = item(&all, &rod.inside);
    assert_eq!(inside["in_plane"], false, "{inside}");
    assert_eq!(inside["kind"], "line", "{inside}");
    assert!(near(&inside["geometry"]["start"], [0.0, 30.0]), "{inside}");
    assert!(
        near(&inside["geometry"]["end"], [5.0 * PI, 30.0]),
        "{inside}"
    );
    let path = inside["path"].as_array().unwrap();
    assert!(close(path[0][2].as_f64().unwrap(), -5.0), "{inside}");
    assert!(near(&path[0], [0.0, 30.0]), "{inside}");
    assert!(
        close(
            inside["height"].as_f64().unwrap(),
            5.0 / 2.0_f64.sqrt() - 10.0
        ),
        "{inside}"
    );
}

#[test]
fn a_point_on_a_projected_edge_of_the_face_follows_the_rod() {
    let (mut d, rod) = rod_sketch();
    let items = plane_geometry(&d, "F3", false);
    // Two free points, each held on a projected edge of the face (as the
    // constraint tools project them): the top circle and the straight edge.
    for at in [[3.0, 28.0], [9.0, 12.0]] {
        command(
            &mut d,
            json!({"cmd": "sketch.add_point", "sketch": "F3", "at": at}),
        );
    }
    let mut held = Vec::new();
    for (source, point) in [(&rod.top, "p1"), (&rod.straight, "p2")] {
        let projected = command(
            &mut d,
            json!({"cmd": "sketch.project", "sketch": "F3", "source": source,
                   "body": "F2.b0", "linked": true}),
        );
        let curve = projected["entities"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .find(|id| id.starts_with('c'))
            .unwrap_or_else(|| panic!("no curve: {projected}"))
            .to_owned();
        // The projection is where the query said: the tools take it again
        // for the same edge.
        let made = entity(&d, "F3", &curve);
        let listed = item(&items, source);
        assert_eq!(made["type"], listed["kind"], "{made} {listed}");
        let made_ends = [xy(&made["geometry"]["start"]), xy(&made["geometry"]["end"])];
        assert!(
            close(made_ends[0][0], xy(&listed["geometry"]["start"])[0])
                && close(made_ends[0][1], xy(&listed["geometry"]["start"])[1])
                && close(made_ends[1][0], xy(&listed["geometry"]["end"])[0])
                && close(made_ends[1][1], xy(&listed["geometry"]["end"])[1]),
            "{made_ends:?} {listed}"
        );
        command(
            &mut d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F3",
                   "constraint": {"type": "coincident", "point": point, "entity": curve}}),
        );
        held.push(point);
    }
    status_ok(&d, "F3");
    let p1 = point_at(&d, "F3", "p1");
    assert!(close(p1[1], 30.0), "{p1:?}");
    let p2 = point_at(&d, "F3", "p2");
    assert!(close(p2[0], 10.0 * FRAC_PI_3), "{p2:?}");

    // The rod 40 long: the point stays on the top circle, now at 40.
    rod_edges(&d, 10.0, 40.0);
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "d2", "value": 40}),
    );
    status_ok(&d, "F3");
    let p1 = point_at(&d, "F3", "p1");
    assert!(close(p1[1], 40.0), "{p1:?}");
    assert!(close(p1[0], 3.0), "{p1:?}");

    // The rod 30 across: the straight edge is 15 pi / 3 around it; the
    // point on it follows.
    rod_edges(&d, 15.0, 40.0);
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "d1", "value": 30}),
    );
    status_ok(&d, "F3");
    let p2 = point_at(&d, "F3", "p2");
    assert!(close(p2[0], 15.0 * FRAC_PI_3), "{p2:?}");
    let p1 = point_at(&d, "F3", "p1");
    assert!(close(p1[1], 40.0), "{p1:?}");
    assert_eq!(held, ["p1", "p2"]);
}

#[test]
fn a_sketch_on_a_cone_has_its_end_circles_and_a_generator() {
    // A block (F2.b0) whose side F2:side(c1[c4,c2]) the mock takes for a
    // cone with its apex at z = 40 opening downwards (half angle 30
    // degrees), its edges the circles at z = 0 and z = 20 and a generator
    // at 60 degrees about the axis.
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 60, "height": 40}),
    );
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    let side: FaceName = "F2:side(c1[c4,c2])".parse().unwrap();
    let other: FaceName = "F2:side(c2[c1,c3])".parse().unwrap();
    let (_, start, end) = faces(&d);
    d.kernel().face_cones.borrow_mut().insert(
        side.to_string(),
        ConeFace {
            apex: [0.0, 0.0, 40.0],
            axis: [0.0, 0.0, -1.0],
            half_angle: FRAC_PI_6,
            internal: false,
        },
    );
    let tan = FRAC_PI_6.tan();
    *d.kernel().curves.borrow_mut() = vec![circle(0.0, 40.0 * tan), circle(20.0, 20.0 * tan)];
    let (bottom, top, generator) = (edge(&side, &start), edge(&side, &end), edge(&side, &other));
    {
        let mut curves = d.kernel().named_curves.borrow_mut();
        curves.insert(bottom.clone(), circle(0.0, 40.0 * tan));
        curves.insert(top.clone(), circle(20.0, 20.0 * tan));
        let at = |z: f64| {
            let r = (40.0 - z) * tan;
            [r * FRAC_PI_3.cos(), r * FRAC_PI_3.sin(), z]
        };
        curves.insert(
            generator.clone(),
            Curve3::Line {
                start: at(0.0),
                end: at(20.0),
            },
        );
    }
    command(
        &mut d,
        json!({"cmd": "sketch.create",
               "plane": {"face": side.to_string(), "body": "F2.b0", "developed": {}}}),
    );
    status_ok(&d, "F3");
    let items = plane_geometry(&d, "F3", false);
    // The apex's image is on the sketch's y axis, 40 / cos 30 above the
    // origin (on the base circle at z = 0).
    let apex = [0.0, 40.0 / FRAC_PI_6.cos()];
    let from_apex = |p: [f64; 2]| (p[0] - apex[0]).hypot(p[1] - apex[1]);
    // The end circles: curves at their distances from the apex.
    for (source, distance) in [
        (&bottom, 40.0 / FRAC_PI_6.cos()),
        (&top, 20.0 / FRAC_PI_6.cos()),
    ] {
        let circle = item(&items, source);
        assert_ne!(circle["kind"], "vertex", "{circle}");
        assert!(circle.get("in_plane").is_none(), "{circle}");
        let geometry = &circle["geometry"];
        let points: Vec<[f64; 2]> = match circle["kind"].as_str().unwrap() {
            // A clamped B-spline's first and last control points are its
            // ends.
            "spline" => geometry["control"]
                .as_array()
                .map(|ps| ps.iter().map(xy).collect())
                .unwrap_or_default(),
            _ => vec![xy(&geometry["start"]), xy(&geometry["end"])],
        };
        assert!(!points.is_empty(), "{circle}");
        for p in [points[0], points[points.len() - 1]] {
            assert!((from_apex(p) - distance).abs() < 1e-6, "{p:?} {circle}");
        }
    }
    // The generator: a line through the apex's image, 60 degrees about the
    // axis a turn of 30 in the development (sin 30 of it).
    let line = item(&items, &generator);
    assert_eq!(line["kind"], "line", "{line}");
    let (a, b) = (xy(&line["geometry"]["start"]), xy(&line["geometry"]["end"]));
    assert!(
        (from_apex(a) - 40.0 / FRAC_PI_6.cos()).abs() < 1e-6,
        "{line}"
    );
    assert!(
        (from_apex(b) - 20.0 / FRAC_PI_6.cos()).abs() < 1e-6,
        "{line}"
    );
    let cross = (a[0] - apex[0]) * (b[1] - apex[1]) - (a[1] - apex[1]) * (b[0] - apex[0]);
    assert!(cross.abs() < 1e-6, "{line}");
    let turned = (a[0] - apex[0]).atan2(apex[1] - a[1]).abs();
    assert!(close(turned, FRAC_PI_6), "{turned} {line}");

    // A point held on the projected generator lies on it.
    command(
        &mut d,
        json!({"cmd": "sketch.add_point", "sketch": "F3", "at": [5, 5]}),
    );
    let projected = command(
        &mut d,
        json!({"cmd": "sketch.project", "sketch": "F3", "source": generator,
               "body": "F2.b0", "linked": true}),
    );
    let curve = projected["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|id| id.starts_with('c'))
        .unwrap()
        .to_owned();
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F3",
               "constraint": {"type": "coincident", "point": "p1", "entity": curve}}),
    );
    status_ok(&d, "F3");
    let p = point_at(&d, "F3", "p1");
    let off = (p[0] - apex[0]) * (b[1] - apex[1]) - (p[1] - apex[1]) * (b[0] - apex[0]);
    assert!(off.abs() < 1e-6, "{p:?} {line}");

    // A point held on the projected top circle: its development, a spline
    // (made so by sketch.project itself, so that it follows its edge
    // without a warning), at the circle's distance from the apex.
    command(
        &mut d,
        json!({"cmd": "sketch.add_point", "sketch": "F3", "at": [-2, 20]}),
    );
    let projected = command(
        &mut d,
        json!({"cmd": "sketch.project", "sketch": "F3", "source": top,
               "body": "F2.b0", "linked": true}),
    );
    let curve = projected["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|id| id.starts_with('c'))
        .unwrap()
        .to_owned();
    assert_eq!(entity(&d, "F3", &curve)["type"], "spline");
    let added = query(&d, json!({"query": "sketch", "uid": "F3"}));
    let free = added["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "point" && near(&e["at"], [-2.0, 20.0]))
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .next()
        .unwrap_or_else(|| panic!("no free point in {added}"));
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F3",
               "constraint": {"type": "coincident", "point": free, "entity": curve}}),
    );
    status_ok(&d, "F3");
    let s = query(&d, json!({"query": "sketch", "uid": "F3"}));
    assert!(
        s.get("warnings")
            .is_none_or(|w| w.as_array().is_some_and(Vec::is_empty)),
        "{s}"
    );
    let p = point_at(&d, "F3", &free);
    assert!(
        (from_apex(p) - 20.0 / FRAC_PI_6.cos()).abs() < 1e-5,
        "{p:?} {s}"
    );
}

#[test]
fn a_planar_sketch_keeps_its_plane_geometry() {
    // The rod's top face sketch: the top circle in its plane, as before;
    // the side's straight edge out of it.
    let (mut d, rod) = rod_sketch();
    let (_, _, end) = faces(&d);
    command(
        &mut d,
        json!({"cmd": "sketch.create", "plane": {"face": end.to_string(), "body": "F2.b0"}}),
    );
    status_ok(&d, "F4");
    let items = plane_geometry(&d, "F4", false);
    let top = item(&items, &rod.top);
    assert_eq!(top["kind"], "circle", "{top}");
    assert!(items.iter().all(|i| i["source"] != rod.straight.as_str()));
    assert!(items.iter().all(|i| i["source"] != rod.bottom.as_str()));
}
