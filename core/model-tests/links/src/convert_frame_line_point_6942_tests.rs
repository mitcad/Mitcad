// SPDX-License-Identifier: MIT
//! Convert to Features of a part whose mount frame is named as a line or as
//! a point (mitcad#6942), with the mock kernel. A fitting inserted with
//! options, placed away from the origin and turned, its frame `end_b` on the
//! top face of a plate, and on that frame, by the part's link: a
//! construction axis (the frame's z), a construction point (its origin), a
//! Flex item's node and a Curve on Face's end. Converted, the joint origin
//! that stands for the frame is that line and that point: all are where they
//! were and follow the fitting when it is moved, in the design opened from
//! its file too. Undo gives the old state back. Both kinds of source, as in
//! `convert_frame_links_6940_tests`.
//!
//! An axis and a point in the part's own component, which need no link, the
//! same: a derived part made in a component of the design, as a linked
//! fitting's component changes only with its file. A construction plane is
//! still no line and no point.

use serde_json::{Value, json};

use mitcad_model::datum::{Datum, Vec3};
use mitcad_model::features::GeomRef;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::TopoName;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use mitcad_model_commands::prelude::ConvertDerivedCommands;

use super::convert_frame_links_6940_tests::{FILE, add, fitting, run, turned, written};
use super::own_frame_links_6939_tests::Rig;
use super::purchased_inserted_tests::base;
use super::purchased_items_tests::command;

const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The frame `end_b` in the fitting: its origin; its z is up.
const END_B: Vec3 = [5.0, 0.0, 23.0];

fn assert_near(got: Vec3, want: Vec3, what: &str) {
    assert!(
        (0..3).all(|k| (got[k] - want[k]).abs() < 1e-6),
        "{what}: {got:?}, not {want:?}"
    );
}

/// The fitting turned ([`turned`]: its z is the design's x) with `end_b` at
/// (x, 10, 20), on the plate's top.
fn place(x: f64) -> Transform {
    Transform::translation([x - 123.0, -10.0, 25.0]).after(&turned())
}

fn axis_is(doc: &Document<MockKernel>, uid: FeatureUid, origin: Vec3, direction: Vec3, what: &str) {
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{what}: axis");
    let Some(Datum::Axis(found)) = doc.datum(uid) else {
        panic!("{what}: no axis");
    };
    assert_near(found.origin, origin, what);
    assert_near(found.direction, direction, what);
}

fn point_is(doc: &Document<MockKernel>, uid: FeatureUid, point: Vec3, what: &str) {
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{what}: point");
    let Some(Datum::Point(found)) = doc.datum(uid) else {
        panic!("{what}: no point");
    };
    assert_near(found.point, point, what);
}

/// The design's features on the frame, by the part's link.
struct OnFrame {
    axis: FeatureUid,
    point: FeatureUid,
    flex: FeatureUid,
    curve: FeatureUid,
}

impl OnFrame {
    /// Each is where the frame is, with `end_b` at `at` in the design.
    fn check(&self, doc: &Document<MockKernel>, at: Vec3, what: &str) {
        axis_is(doc, self.axis, at, [1.0, 0.0, 0.0], what);
        point_is(doc, self.point, at, what);

        assert_eq!(doc.status(self.flex), Some(&FeatureStatus::Ok), "{what}");
        let asked = json!({"query": "flex", "uid": self.flex.to_string()}).to_string();
        let answer: Value = serde_json::from_str(&doc.query(&asked).unwrap()).unwrap();
        let node = &answer["nodes"][1];
        assert_eq!(node["lost"], false, "{what}: {answer}");
        let node: Vec3 = std::array::from_fn(|k| node["point"][k].as_f64().unwrap());
        assert_near(node, at, what);

        // The mock's curve is the polyline through its points.
        assert_eq!(doc.status(self.curve), Some(&FeatureStatus::Ok), "{what}");
        let curve = doc.feature_curve(self.curve).expect("a curve");
        let [piece] = curve.as_slice() else {
            panic!("{what}: {curve:?}");
        };
        let Curve3::BSpline { poles, .. } = &piece.curve else {
            panic!("{what}: {:?}", piece.curve);
        };
        assert_near(poles[0], at, what);
    }

    /// Each feature with how its definition names the frame.
    fn names(&self, doc: &Document<MockKernel>) -> Vec<(FeatureUid, Value)> {
        [
            (self.axis, "/definition/edge"),
            (self.point, "/definition/point"),
            (self.flex, "/nodes/1/on"),
            (self.curve, "/start/point"),
        ]
        .into_iter()
        .map(|(uid, at)| {
            let def = written(doc, uid);
            let name = def.pointer(at).unwrap_or_else(|| panic!("{at}: {def}"));
            (uid, name.clone())
        })
        .collect()
    }
}

/// A 60 x 40 plate of the design, 20 mm high: its top face.
fn plate(doc: &mut Document<MockKernel>) -> Value {
    let sketch = run(doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    run(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0], "width": 60,
               "height": 40}),
    );
    let plate = add(
        doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": REGION}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}),
    );
    let top = format!("{plate}:end({REGION})")
        .parse::<TopoName>()
        .unwrap()
        .to_string();
    json!({"body": format!("{plate}.b0"), "face": top})
}

/// A construction axis on `frame` as a line.
fn axis_on(frame: &Value) -> Value {
    json!({"type": "construction_axis", "definition": {"type": "edge", "edge": frame}})
}

/// A construction point on `frame` as a point.
fn point_on(frame: &Value) -> Value {
    json!({"type": "construction_point", "definition": {"type": "point", "point": frame}})
}

fn lines_and_points_stay_and_follow(extruded: bool) {
    let what = if extruded { "extruded" } else { "box" };
    let dir = mitcad_model::testing::unique_temp_dir(&format!("6942-convert-{what}"));
    std::fs::write(dir.join(FILE), fitting(extruded).to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let top = plate(&mut doc);
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": FILE, "link": true,
               "base": base(&dir), "parameters": {"Height": "41 mm"}}),
    );
    let component: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let at: OccurrenceUid = doc.assembly().occurrences_of(component).next().unwrap().uid;
    let part = doc.derived_part_of(component).expect("a derived part");
    doc.set_occurrence_transform(at, place(10.0), false)
        .unwrap();

    let frame = json!({"mount": format!("{part}:mount(end_b)")});
    let link = json!({"source": at.to_string()});
    let mut of_part = json!({});
    of_part[part.to_string()] = link.clone();
    let mut linked = |mut def: Value| {
        def["datum_links"] = of_part.clone();
        add(&mut doc, def)
    };
    let axis = linked(axis_on(&frame));
    let point = linked(point_on(&frame));
    let flex = linked(json!({"type": "flex",
        "item": {"name": "Hose 10", "section": {"type": "round", "diameter": 10},
                 "wall": 1.5, "bend_radius": 30},
        "nodes": [{"id": "n1", "at": [-110, -10, 20]},
                  {"id": "n2", "at": [10, 10, 20], "on": frame}]}));
    let curve = linked(json!({"type": "curve_on_face", "face": top,
        "points": [[12, 12, 20], [40, 30, 20]],
        "start": {"condition": "coincident", "point": frame}}));
    let on = OnFrame {
        axis,
        point,
        flex,
        curve,
    };
    on.check(&doc, [10.0, 10.0, 20.0], &format!("{what}, before"));
    let before = doc.to_json();

    let answer = run(
        &mut doc,
        json!({"cmd": "convert_derived_part", "component": component.to_string()}),
    );
    assert_eq!(answer["history"], extruded, "{answer}");
    assert!(doc.feature(part).is_none(), "{answer}");
    on.check(&doc, [10.0, 10.0, 20.0], &format!("{what}, converted"));

    // All name the one joint origin and have the part's link for it.
    let names = on.names(&doc);
    let origin = names[0].1.clone();
    let made = answer["features"].as_array().unwrap();
    assert!(made.iter().any(|f| f["uid"] == origin), "{answer}");
    let mut of_origin = json!({});
    of_origin[origin.as_str().unwrap()] = link;
    for (uid, name) in names {
        assert_eq!(name, origin, "{what}: {uid}");
        let def = written(&doc, uid);
        assert_eq!(def["datum_links"], of_origin, "{what}: {def}");
    }
    // And read at the timeline marker, in the fitting's coordinates.
    let origin = GeomRef::Datum(origin.as_str().unwrap().parse().unwrap());
    let line = doc.resolve_axis(&origin).unwrap();
    assert_near(line.origin, END_B, what);
    assert_near(line.direction, [0.0, 0.0, 1.0], what);
    assert_near(doc.resolve_point(&origin).unwrap(), END_B, what);

    // Moved, in the design as it is and in the one opened from its file.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    on.check(&opened, [10.0, 10.0, 20.0], &format!("{what}, opened"));
    for doc in [&mut doc, &mut opened] {
        doc.set_occurrence_transform(at, place(15.0), false)
            .unwrap();
        on.check(doc, [15.0, 10.0, 20.0], &format!("{what}, moved"));
    }

    // Back to before the move and the conversion.
    doc.undo().unwrap();
    on.check(
        &doc,
        [10.0, 10.0, 20.0],
        &format!("{what}, the move undone"),
    );
    assert_eq!(doc.undo().as_deref(), Some("Convert to Features"));
    assert_eq!(doc.to_json(), before);
    on.check(&doc, [10.0, 10.0, 20.0], &format!("{what}, undone"));
    for (uid, name) in on.names(&doc) {
        assert_eq!(name, frame, "{what}: {uid}");
    }
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn lines_and_points_on_the_frame_of_an_extruded_part_stay_and_follow_when_it_is_converted() {
    lines_and_points_stay_and_follow(true);
}

#[test]
fn lines_and_points_on_the_frame_of_a_plain_part_stay_and_follow_when_it_is_converted() {
    lines_and_points_stay_and_follow(false);
}

#[test]
fn a_line_and_a_point_in_the_parts_own_component_stay_when_it_is_converted() {
    // From the source the inserted fitting left in the design.
    let mut doc = Rig::new().doc;
    let source = doc.state().library_sources.iter().next().unwrap().id;
    let (component, _) = doc
        .create_component(
            Some("Bracket"),
            Transform::translation([0.0, 0.0, 200.0]),
            true,
        )
        .unwrap();
    let part = add(
        &mut doc,
        json!({"type": "derived_part", "source": source, "parameters": {"Height": "41 mm"}}),
    );
    let frame = json!({"mount": format!("{part}:mount(end_b)")});
    let axis = add(&mut doc, axis_on(&frame));
    let point = add(&mut doc, point_on(&frame));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // In the component's own coordinates, so its place says nothing here.
    let check = |doc: &Document<MockKernel>, what: &str| {
        axis_is(doc, axis, END_B, [0.0, 0.0, 1.0], what);
        point_is(doc, point, END_B, what);
    };
    check(&doc, "before");
    let before = doc.to_json();
    let answer = run(
        &mut doc,
        json!({"cmd": "convert_derived_part", "component": component.to_string()}),
    );
    assert!(doc.feature(part).is_none(), "{answer}");
    check(&doc, "converted");
    let origin = written(&doc, axis)["definition"]["edge"].clone();
    assert!(origin.is_string(), "{origin}");
    for uid in [axis, point] {
        let def = written(&doc, uid);
        assert!(def.get("datum_links").is_none(), "{def}");
    }
    assert_eq!(written(&doc, point)["definition"]["point"], origin);
    assert_eq!(doc.undo().as_deref(), Some("Convert to Features"));
    assert_eq!(doc.to_json(), before);
    check(&doc, "undone");
}

#[test]
fn a_construction_plane_is_still_no_line_and_no_point() {
    let mut doc = Document::new(MockKernel::default());
    let plane = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 7}}),
    );
    let mut refused = |def: Value, not: &str| {
        let error = command(&mut doc, json!({"cmd": "add_feature", "def": def})).unwrap_err();
        assert!(error.contains(not), "{error}");
    };
    refused(
        json!({"type": "construction_axis",
               "definition": {"type": "edge", "edge": plane.to_string()}}),
        "is a construction plane, not an axis or a straight edge",
    );
    refused(
        json!({"type": "construction_point",
               "definition": {"type": "point", "point": plane.to_string()}}),
        "is a construction plane, not a point or a vertex",
    );
    let plane = GeomRef::Datum(plane);
    assert!(doc.resolve_axis(&plane).is_err());
    assert!(doc.resolve_point(&plane).is_err());
}
