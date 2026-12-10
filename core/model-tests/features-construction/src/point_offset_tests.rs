// SPDX-License-Identifier: MIT
//! Point Offset from Plane or Face and Points from Coordinates
//! (mitcad#3953, GitHub mitcad/Mitcad#1352), with the mock kernel's box: a
//! base point on an origin plane, a construction plane and a planar face
//! placed as a hole's By Pick places a hole (the `place_frame` query's
//! origin), moved along the normal by zero and either sign, on a curved
//! face along the normal where it is picked, following its support and its
//! offset; points at coordinates in the component's frame and in a turned
//! Coordinate System, following the frame and their own values, saved and
//! opened again, added as one undo step; a Flex item routed through them,
//! and a 3D sketch's line linked to them that a Pipe follows.

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-9;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    doc.command(&value.to_string())
        .map(|r| panic!("{value} succeeded: {r}"))
        .unwrap_err()
        .to_string()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn xyz(value: &Value) -> [f64; 3] {
    std::array::from_fn(|k| {
        value[k]
            .as_f64()
            .unwrap_or_else(|| panic!("{value} is not a point"))
    })
}

#[track_caller]
fn assert_at(actual: [f64; 3], expected: [f64; 3]) {
    assert!(
        (0..3).all(|k| (actual[k] - expected[k]).abs() < TOL),
        "expected {expected:?}, got {actual:?}"
    );
}

/// A 60 x 40 x 20 box at the origin (Box1, F1, body F1.b0), whose faces
/// and edges the mock kernel gives on its bounds.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.box_face_outlines.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 60, "width": 40, "height": 20, "operation": "new_body"}}),
    );
    doc
}

fn top() -> Value {
    json!({"body": "F1.b0", "face": "F1:top"})
}

/// The top's edge along x at y = 0 and its edge along y at x = 0.
fn top_edges() -> (Value, Value) {
    (
        json!({"body": "F1.b0", "edge": "E{F1:side0|F1:top}"}),
        json!({"body": "F1.b0", "edge": "E{F1:side3|F1:top}"}),
    )
}

/// Adds a construction point of `definition`; its uid, after checking
/// that it evaluates.
fn add_point(doc: &mut Document<MockKernel>, definition: Value) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_point", "definition": definition}}),
    );
    let uid = added["uid"].as_str().unwrap().to_owned();
    let feature = query(doc, json!({"query": "feature", "uid": uid}));
    assert_eq!(
        feature["status"], "ok",
        "{definition}: {}",
        feature["error"]
    );
    uid
}

/// Where a construction point is.
fn point(doc: &Document<MockKernel>, uid: &str) -> [f64; 3] {
    let datum = query(doc, json!({"query": "datum", "uid": uid}));
    assert_eq!(datum["type"], "point", "{datum}");
    xyz(&datum["point"])
}

/// Where a hole's By Pick puts a hole of the placement `at`, and the
/// normal there (the model's `place_frame`).
fn placed(doc: &Document<MockKernel>, at: &Value) -> ([f64; 3], [f64; 3]) {
    let frame = query(doc, json!({"query": "place_frame", "at": at}));
    (xyz(&frame["origin"]), xyz(&frame["axis"]))
}

fn moved(base: [f64; 3], normal: [f64; 3], offset: f64) -> [f64; 3] {
    std::array::from_fn(|k| base[k] + normal[k] * offset)
}

/// The parameter a feature's value slot holds (`definition.offset`).
fn parameter(doc: &Document<MockKernel>, uid: &str, path: &[&str]) -> String {
    let feature = query(doc, json!({"query": "feature", "uid": uid}));
    let mut slot = &feature["def"];
    for key in path {
        slot = &slot[*key];
    }
    slot.as_str()
        .unwrap_or_else(|| panic!("{uid} has no parameter at {path:?}: {feature}"))
        .to_owned()
}

fn set(doc: &mut Document<MockKernel>, name: &str, value: f64) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": name, "value": value}),
    );
}

/// On an origin plane, a construction plane and a planar face the base is
/// where a hole's By Pick of the same placement puts the hole, and the
/// point lies the offset along the normal from it: zero, up and down.
#[test]
fn a_point_offset_from_a_plane_or_a_planar_face_starts_where_a_hole_would() {
    let mut doc = block();
    let offset_plane = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 30}}}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    let (edge1, edge2) = top_edges();
    let placements = [
        // The origin plane XY from its own axes.
        json!({"face": "xy", "offset1": 10, "offset2": 15}),
        // The construction plane 30 up from the origin axes along it, on
        // the side of the pick.
        json!({"face": offset_plane, "edge1": "x", "offset1": 7, "edge2": "y", "offset2": 9,
               "near": [20, 20, 30]}),
        // The block's top from two of its edges.
        json!({"face": top(), "edge1": edge1, "offset1": 10, "edge2": edge2, "offset2": 15,
               "align": edge1}),
    ];
    let expected = [[10.0, 15.0, 0.0], [9.0, 7.0, 30.0], [15.0, 10.0, 20.0]];
    for (at, base) in placements.iter().zip(expected) {
        let (hole, normal) = placed(&doc, at);
        assert_at(hole, base);
        assert_at(normal, [0.0, 0.0, 1.0]);
        for offset in [0.0, 5.0, -5.0] {
            let uid = add_point(
                &mut doc,
                json!({"type": "face_offset", "at": at, "offset": offset}),
            );
            assert_at(point(&doc, &uid), moved(base, normal, offset));
        }
    }
    // Flip turns the normal round.
    let mut flipped = placements[2].clone();
    flipped["flip"] = json!(true);
    let uid = add_point(
        &mut doc,
        json!({"type": "face_offset", "at": flipped, "offset": 5}),
    );
    assert_at(point(&doc, &uid), [15.0, 10.0, 15.0]);
}

/// The point follows its support and its offset, both parameters.
#[test]
fn a_point_offset_from_a_face_follows_the_face_and_its_offset() {
    let mut doc = block();
    let (edge1, edge2) = top_edges();
    let uid = add_point(
        &mut doc,
        json!({"type": "face_offset", "offset": 5,
               "at": {"face": top(), "edge1": edge1, "offset1": 10,
                      "edge2": edge2, "offset2": 15}}),
    );
    assert_at(point(&doc, &uid), [15.0, 10.0, 25.0]);
    // A taller block lifts the base with its top.
    let height = parameter(&doc, "F1", &["height"]);
    set(&mut doc, &height, 32.0);
    assert_at(point(&doc, &uid), [15.0, 10.0, 37.0]);
    // The offset is the point's own parameter, either sign.
    let offset = parameter(&doc, &uid, &["definition", "offset"]);
    set(&mut doc, &offset, -12.0);
    assert_at(point(&doc, &uid), [15.0, 10.0, 20.0]);
    // So are the distances from the edges.
    let first = parameter(&doc, &uid, &["definition", "at", "offset1"]);
    set(&mut doc, &first, 25.0);
    assert_at(point(&doc, &uid), [15.0, 25.0, 20.0]);
    // An edit to another face rebuilds it there.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": {"type": "construction_point",
               "definition": {"type": "face_offset", "offset": 3,
                              "at": {"face": "xz", "offset1": 4, "offset2": 6}}}}),
    );
    let (base, normal) = placed(&doc, &json!({"face": "xz", "offset1": 4, "offset2": 6}));
    assert_at(point(&doc, &uid), moved(base, normal, 3.0));
}

/// On a curved face (the block's top made a sphere about (30, 20, 0) of
/// radius 50) the point goes along the sphere's normal where it was
/// picked, by zero and either sign.
#[test]
fn a_point_offset_from_a_curved_face_goes_along_its_normal_at_the_pick() {
    let mut doc = block();
    {
        let kernel = doc.kernel();
        kernel.surfaces.borrow_mut().insert(
            "F1:top".to_owned(),
            SurfaceGeometry::Sphere {
                center: [30.0, 20.0, 0.0],
                radius: 50.0,
            },
        );
        kernel
            .projected_faces
            .borrow_mut()
            .insert("F1:top".to_owned(), ([30.0, 20.0, 0.0], 50.0));
    }
    // Picked off the surface: the nearest point (60, 20, 40), the normal
    // (0.6, 0, 0.8) there.
    for (offset, expected) in [
        (0.0, [60.0, 20.0, 40.0]),
        (10.0, [66.0, 20.0, 48.0]),
        (-10.0, [54.0, 20.0, 32.0]),
    ] {
        let uid = add_point(
            &mut doc,
            json!({"type": "face_offset", "face": top(), "near": [63, 20, 44], "offset": offset}),
        );
        assert_at(point(&doc, &uid), expected);
    }
}

/// A placement that is not a point on a plane, both forms at once, a
/// placement's own offset and an unfinished pick are refused.
#[test]
fn a_point_offset_takes_one_base_on_a_plane_or_a_face() {
    let mut doc = block();
    let add = |definition: Value| json!({"cmd": "add_feature", "def": {"type": "construction_point", "definition": definition}});
    for (definition, said) in [
        (
            json!({"type": "face_offset", "at": {"axis": "z"}, "offset": 1}),
            "a point on a plane or a planar face",
        ),
        (
            json!({"type": "face_offset", "at": {"face": "xy", "offset1": 1, "offset2": 2},
                   "face": top(), "near": [1, 1, 20], "offset": 1}),
            "either at",
        ),
        (
            json!({"type": "face_offset", "at": {"face": "xy", "offset1": 1, "offset2": 2,
                   "offset": 4}, "offset": 1}),
            "its own offset",
        ),
        (
            json!({"type": "face_offset", "face": top(), "offset": 1}),
            "either at",
        ),
    ] {
        let error = refused(&mut doc, add(definition.clone()));
        assert!(error.contains(said), "{definition}: {error}");
    }
}

/// Adds the coordinate rows as points of `frame`, one feature each, all
/// as one undo step (as the panel's OK adds them); their uids.
fn add_rows(doc: &mut Document<MockKernel>, frame: &Value, rows: &[[f64; 3]]) -> Vec<String> {
    let depth = query(doc, json!({"query": "document"}))["undo_depth"].clone();
    let uids: Vec<String> = rows
        .iter()
        .map(|[x, y, z]| {
            add_point(
                doc,
                json!({"type": "coordinates", "frame": frame, "x": x, "y": y, "z": z}),
            )
        })
        .collect();
    command(
        doc,
        json!({"cmd": "merge_undo", "depth": depth, "label": "Points from Coordinates"}),
    );
    uids
}

/// Rows of positive, negative and zero values in the component's frame
/// and in a Coordinate System turned a quarter about Z: each a point of its
/// own, that follows the frame and its own values.
#[test]
fn points_from_coordinates_lie_along_the_frames_axes() {
    let mut doc = Document::new(MockKernel::default());
    let rows = [[10.0, -5.0, 0.0], [0.0, 0.0, 0.0], [-20.0, 30.0, 7.5]];
    let plain = add_rows(&mut doc, &json!("origin"), &rows);
    for (uid, row) in plain.iter().zip(rows) {
        assert_at(point(&doc, uid), row);
    }
    // A frame at (10, 20, 30), turned 90 degrees about Z: X along +Y, Y
    // along -X.
    let frame = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "coordinate_system",
               "origin": {"point": [10, 20, 30]}, "angle": "90 deg", "offset": 4}}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    let datum = query(&doc, json!({"query": "datum", "uid": frame}));
    assert_at(xyz(&datum["x_axis"]), [0.0, 1.0, 0.0]);
    assert_at(xyz(&datum["y_axis"]), [-1.0, 0.0, 0.0]);
    let turned = add_rows(&mut doc, &json!(frame), &rows);
    let expected = [[15.0, 30.0, 34.0], [10.0, 20.0, 34.0], [-20.0, 0.0, 41.5]];
    for (uid, at) in turned.iter().zip(expected) {
        assert_at(point(&doc, uid), at);
    }
    // The frame moved along its Z: every point of it follows, the
    // component's do not.
    let offset = parameter(&doc, &frame, &["offset"]);
    set(&mut doc, &offset, 10.0);
    for (uid, at) in turned.iter().zip(expected) {
        assert_at(point(&doc, uid), [at[0], at[1], at[2] + 6.0]);
    }
    assert_at(point(&doc, &plain[2]), rows[2]);
    // A point's own value moves that point only.
    let x = parameter(&doc, &turned[0], &["definition", "x"]);
    set(&mut doc, &x, -1.0);
    assert_at(point(&doc, &turned[0]), [15.0, 19.0, 40.0]);
    assert_at(point(&doc, &turned[1]), [10.0, 20.0, 40.0]);

    // Saved and opened again: the same points, each its own feature with
    // its own frame reference and values.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let definition = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == json!(turned[2]))
        .expect("the third point")["definition"]
        .clone();
    assert_eq!(definition["type"], "coordinates", "{definition}");
    assert_eq!(definition["frame"], json!(frame), "{definition}");
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(
        query(&opened, json!({"query": "datums"})),
        query(&doc, json!({"query": "datums"}))
    );

    // One undo takes the whole batch back.
    let before = query(&doc, json!({"query": "datums"}))
        .as_array()
        .unwrap()
        .len();
    add_rows(
        &mut doc,
        &json!("origin"),
        &[[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]],
    );
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo"],
        "Points from Coordinates"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        query(&doc, json!({"query": "datums"}))
            .as_array()
            .unwrap()
            .len(),
        before
    );
}

/// A frame that is not one and coordinates that are not lengths are
/// refused; nothing is added.
#[test]
fn points_from_coordinates_refuse_what_is_no_frame() {
    let mut doc = Document::new(MockKernel::default());
    let axis = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_axis",
               "definition": {"type": "fixed", "origin": [0, 0, 0], "direction": [0, 0, 1]}}}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    let features = query(&doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .len();
    for definition in [
        json!({"type": "coordinates", "frame": axis, "x": 1, "y": 2, "z": 3}),
        json!({"type": "coordinates", "frame": "z", "x": 1, "y": 2, "z": 3}),
        json!({"type": "coordinates", "frame": "origin", "x": 1, "y": 2}),
    ] {
        refused(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "construction_point",
                   "definition": definition}}),
        );
    }
    assert_eq!(
        query(&doc, json!({"query": "timeline"}))["features"]
            .as_array()
            .unwrap()
            .len(),
        features
    );
}

fn hose() -> Value {
    json!({"name": "Hose 10", "section": {"type": "round", "diameter": 10},
           "wall": 1.5, "bend_radius": 30})
}

/// The last request of `op` the kernel got.
fn spec(doc: &Document<MockKernel>, op: &str) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|line| line.starts_with(op))
        .cloned()
        .unwrap_or_default()
}

/// A Flex item routed through a point offset from the block's top and a
/// point at coordinates follows them when they move.
#[test]
fn a_flex_item_routes_through_both_kinds_of_point() {
    let mut doc = block();
    let (edge1, edge2) = top_edges();
    let above = add_point(
        &mut doc,
        json!({"type": "face_offset", "offset": 5,
               "at": {"face": top(), "edge1": edge1, "offset1": 10,
                      "edge2": edge2, "offset2": 15}}),
    );
    let far = add_point(
        &mut doc,
        json!({"type": "coordinates", "frame": "origin", "x": 90, "y": 10, "z": 40}),
    );
    let item = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "flex", "item": hose(), "nodes": [
            {"id": "n1", "at": [15, 10, 25], "on": above},
            {"id": "n2", "at": [90, 10, 40], "on": far}]}}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(doc.status(item.parse().unwrap()), Some(&FeatureStatus::Ok));
    let route = spec(&doc, "flex_route");
    assert!(
        route.contains("nodes [15,10,25") && route.contains("; 90,10,40"),
        "{route}"
    );
    let offset = parameter(&doc, &above, &["definition", "offset"]);
    set(&mut doc, &offset, 8.0);
    let z = parameter(&doc, &far, &["definition", "z"]);
    set(&mut doc, &z, 50.0);
    let route = spec(&doc, "flex_route");
    assert!(
        route.contains("nodes [15,10,28") && route.contains("; 90,10,50"),
        "{route}"
    );
}

/// A 3D sketch's line from one point to the other, linked to both, is the
/// path of a Pipe; when a point moves, the line's end goes with it and the
/// pipe is made again along it.
#[test]
fn a_linked_3d_sketch_route_follows_the_points_and_its_pipe_with_it() {
    let mut doc = block();
    let (edge1, edge2) = top_edges();
    let start = add_point(
        &mut doc,
        json!({"type": "face_offset", "offset": 5,
               "at": {"face": top(), "edge1": edge1, "offset1": 10,
                      "edge2": edge2, "offset2": 15}}),
    );
    let end = add_point(
        &mut doc,
        json!({"type": "coordinates", "frame": "origin", "x": 90, "y": 10, "z": 40}),
    );
    let sketch = command(&mut doc, json!({"cmd": "sketch3d.create"}))["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    let line = command(
        &mut doc,
        json!({"cmd": "sketch3d.add_line", "sketch": sketch, "start": [14, 9, 24],
               "end": [89, 11, 41], "start_source": {"datum": start},
               "end_source": {"datum": end}}),
    );
    let ends = |doc: &Document<MockKernel>| {
        let answer = query(doc, json!({"query": "sketch3d", "uid": sketch}));
        let at = |id: &Value| {
            let found = answer["points"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["id"] == *id)
                .unwrap_or_else(|| panic!("{id} in {answer}"))
                .clone();
            xyz(&found["at"])
        };
        (at(&line["start"]), at(&line["end"]))
    };
    let (a, b) = ends(&doc);
    assert_at(a, [15.0, 10.0, 25.0]);
    assert_at(b, [90.0, 10.0, 40.0]);
    // The sketch lists the records as linked points.
    let references = query(&doc, json!({"query": "sketch3d", "uid": sketch}))["references"].clone();
    assert!(
        references.as_array().is_some_and(|list| list
            .iter()
            .any(|r| r["source"] == json!({"datum": start}) && r["kind"] == "point")),
        "{references}"
    );
    let pipe = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "pipe", "size": 4, "operation": "new_body",
               "path": {"spatial_sketch": sketch, "curves": [line["made"][0]]}}}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(doc.status(pipe.parse().unwrap()), Some(&FeatureStatus::Ok));
    let pipes = |doc: &Document<MockKernel>| doc.kernel().calls.borrow().get("pipe").copied();
    let before = pipes(&doc);

    // The face-offset point moves up 3, the other along its x.
    let offset = parameter(&doc, &start, &["definition", "offset"]);
    set(&mut doc, &offset, 8.0);
    let x = parameter(&doc, &end, &["definition", "x"]);
    set(&mut doc, &x, 100.0);
    let (a, b) = ends(&doc);
    assert_at(a, [15.0, 10.0, 28.0]);
    assert_at(b, [100.0, 10.0, 40.0]);
    assert_eq!(doc.status(pipe.parse().unwrap()), Some(&FeatureStatus::Ok));
    assert!(pipes(&doc) > before, "the pipe is made again");
}

/// A 3D sketch's linked point takes a construction point only.
#[test]
fn a_3d_sketch_links_to_a_construction_point_only() {
    let mut doc = Document::new(MockKernel::default());
    let plane = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 5}}}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    let sketch = command(&mut doc, json!({"cmd": "sketch3d.create"}))["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    let line = json!({"cmd": "sketch3d.add_line", "sketch": sketch, "start": [0, 0, 5],
                      "end": [10, 0, 5], "start_source": {"datum": plane}});
    // Refused by the sketch's check, or else the sketch fails saying so.
    let error = match doc.command(&line.to_string()) {
        Err(error) => error.to_string(),
        Ok(_) => query(&doc, json!({"query": "feature", "uid": sketch}))["error"].to_string(),
    };
    assert!(error.contains("is not a construction point"), "{error}");
}
