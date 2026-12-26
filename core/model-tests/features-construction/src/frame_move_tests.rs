// SPDX-License-Identifier: MIT
//! Coordinate System to Coordinate System (mitcad#3223): Move/Copy's
//! `frame_to_frame` takes bodies and feature curves from a start frame onto
//! a target frame, each a coordinate system or defined in the move from
//! a point and axes, with the kernel of the construction tests
//! (the mock with the geometry of extruded rectangles, `prism_kernel`), so
//! that the frames follow the bodies they are on. Save as Component fixes
//! only a frame's references outside the saved component (mitcad#3450).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::BodyUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName, VertexName};
use mitcad_model_api::DocumentApi;

use crate::construction_tests::{
    BACK, FRONT, LEFT, REGION, RIGHT, assert_near, block, command, edge, face, prism_kernel, query,
    side, top, vertex,
};

/// The block of [`block`] (F2.b0: x 0..60, y 0..40, z 0..20, its height
/// d3) and a 10 x 10 x 5 block beside it (sketch F3, extrude F4, body
/// F4.b0: x 100..110, y 0..10, z 0..5).
fn two_blocks() -> Document<MockKernel> {
    let mut doc = block();
    command(
        &mut doc,
        json!([{"cmd": "sketch.create"},
               {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [100, 0], "width": 10, "height": 10},
               {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F3", "region": REGION}],
                "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}]),
    );
    doc
}

/// The small block's bottom corner at (100, 0, 0).
fn small_corner() -> Value {
    let faces = [
        format!("F4:start({REGION})"),
        format!("F4:side({FRONT})"),
        format!("F4:side({LEFT})"),
    ];
    let name = VertexName::new(faces.map(|f| f.parse::<FaceName>().unwrap())).unwrap();
    json!({"body": "F4.b0", "vertex": name.to_string()})
}

/// A frame on the big block's top at its back right corner (60, 40, 20):
/// Z the top's normal (+Z), X along the back's top edge away from the
/// corner (-X), so Y is -Y.
fn top_frame() -> Value {
    json!({"origin": vertex([&top(), &side(RIGHT), &side(BACK)]),
           "z_axis": face(&top()), "x_axis": edge(&top(), &side(BACK))})
}

/// Adds a feature; returns its uid.
fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": def}));
    added["uid"].as_str().unwrap().to_owned()
}

/// Adds a move that evaluates; returns its uid.
fn moved(doc: &mut Document<MockKernel>, def: Value) -> String {
    let uid = add(doc, def.clone());
    let feature = query(doc, json!({"query": "feature", "uid": uid}));
    assert_eq!(feature["status"], "ok", "{def}: {}", feature["error"]);
    uid
}

/// Why the model refuses a move of these fields.
fn refusal(doc: &mut Document<MockKernel>, def: Value) -> String {
    let command = json!({"cmd": "add_feature", "def": def});
    doc.command(&command.to_string())
        .map(|r| panic!("{command} succeeded: {r}"))
        .unwrap_err()
        .to_string()
}

/// The error a move of these fields fails with when evaluated.
fn failure(doc: &mut Document<MockKernel>, def: Value) -> String {
    let uid = add(doc, def.clone());
    let feature = query(doc, json!({"query": "feature", "uid": uid}));
    feature["error"]
        .as_str()
        .unwrap_or_else(|| panic!("{def} did not fail"))
        .to_owned()
}

/// A move of the small block from `from` to `to`.
fn move_small(from: Value, to: Value, copy: bool) -> Value {
    json!({"type": "move", "bodies": ["F4.b0"], "copy": copy,
           "transform": {"type": "frame_to_frame", "from": from, "to": to}})
}

/// A body's bounds, low corner then high corner.
fn bounds(doc: &Document<MockKernel>, body: &str) -> (Value, Value) {
    let uid: BodyUid = body.parse().unwrap();
    let shape = doc
        .body_shape(uid)
        .unwrap_or_else(|| panic!("no body {body}"));
    let bounds = shape.bounds.expect("bounds");
    (json!(bounds.min), json!(bounds.max))
}

#[track_caller]
fn assert_bounds(doc: &Document<MockKernel>, body: &str, min: [f64; 3], max: [f64; 3]) {
    let (low, high) = bounds(doc, body);
    assert_near(&low, min);
    assert_near(&high, max);
}

/// The small block taken from its bottom corner (the component's axes)
/// onto the frame on the big block's top: its X runs along -X there and
/// its Y along -Y, so it lies on the top in the back right corner. A
/// taller big block lifts it with the top.
#[test]
fn a_body_moved_onto_a_frame_on_another_body_follows_that_body() {
    let mut doc = two_blocks();
    assert_bounds(&doc, "F4.b0", [100.0, 0.0, 0.0], [110.0, 10.0, 5.0]);
    moved(
        &mut doc,
        move_small(json!({"origin": small_corner()}), top_frame(), false),
    );
    assert_bounds(&doc, "F4.b0", [50.0, 30.0, 20.0], [60.0, 40.0, 25.0]);

    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d3", "value": 25}),
    );
    assert_bounds(&doc, "F4.b0", [50.0, 30.0, 25.0], [60.0, 40.0, 30.0]);
}

/// With Create Copy the small block stays and its copy goes onto the
/// frame.
#[test]
fn a_copy_keeps_the_original() {
    let mut doc = two_blocks();
    let uid = moved(
        &mut doc,
        move_small(json!({"origin": small_corner()}), top_frame(), true),
    );
    assert_bounds(&doc, "F4.b0", [100.0, 0.0, 0.0], [110.0, 10.0, 5.0]);
    assert_bounds(
        &doc,
        &format!("{uid}.b0"),
        [50.0, 30.0, 20.0],
        [60.0, 40.0, 25.0],
    );
}

/// The frames may be Coordinate System features and origin planes, and
/// the flips turn an axis round, Y following: onto the XY plane with Z
/// flipped (Y then -Y), the block hangs below it in -Y.
#[test]
fn frames_are_coordinate_systems_or_planes_with_their_axes_flipped() {
    let mut doc = two_blocks();
    let start = add(
        &mut doc,
        json!({"type": "coordinate_system", "origin": small_corner()}),
    );
    moved(
        &mut doc,
        move_small(
            json!({"coordinate_system": start}),
            json!({"coordinate_system": "xy", "flip_z": true}),
            false,
        ),
    );
    assert_bounds(&doc, "F4.b0", [0.0, -10.0, -5.0], [10.0, 0.0, 0.0]);

    // A frame defined in the move flips alike: X turned round about the
    // top frame's Z (X then +X, Y +Y).
    let mut doc = two_blocks();
    let mut flipped = top_frame();
    flipped["flip_x"] = json!(true);
    moved(
        &mut doc,
        move_small(json!({"origin": small_corner()}), flipped, false),
    );
    assert_bounds(&doc, "F4.b0", [60.0, 40.0, 20.0], [70.0, 50.0, 25.0]);
}

/// The definition is saved as written and read back to the same result.
#[test]
fn a_frame_to_frame_move_is_saved_and_reopened() {
    let mut doc = two_blocks();
    let uid = moved(
        &mut doc,
        move_small(json!({"origin": small_corner()}), top_frame(), false),
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let feature = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid.as_str())
        .expect("the move");
    assert_eq!(
        feature["transform"],
        json!({"type": "frame_to_frame", "from": {"origin": small_corner()}, "to": top_frame()})
    );
    let mut loaded = Document::from_json(&saved, prism_kernel()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.to_json(), saved);
    assert_bounds(&loaded, "F4.b0", [50.0, 30.0, 20.0], [60.0, 40.0, 25.0]);
}

/// A frame that cannot be built is refused in words: given both ways or
/// not at all, a coordinate system that has no axes, and at evaluation an
/// X axis along the Z axis.
#[test]
fn frames_that_cannot_be_built_are_refused_in_words() {
    let mut doc = two_blocks();
    let both = refusal(
        &mut doc,
        move_small(
            json!({"coordinate_system": "xy", "origin": small_corner()}),
            top_frame(),
            false,
        ),
    );
    assert!(
        both.contains("the start frame is either a coordinate system or a point with axes"),
        "{both}"
    );
    let none = refusal(&mut doc, move_small(json!({}), top_frame(), false));
    assert!(none.contains("the start frame is not given"), "{none}");
    let axis = refusal(
        &mut doc,
        move_small(
            json!({"origin": small_corner()}),
            json!({"coordinate_system": "z"}),
            false,
        ),
    );
    assert!(
        axis.contains("the target frame: it has no axes of its own"),
        "{axis}"
    );
    let axes = refusal(
        &mut doc,
        move_small(
            json!({"origin": small_corner()}),
            json!({"coordinate_system": "xy", "z_axis": "z"}),
            false,
        ),
    );
    assert!(axes.contains("leave its own axes out"), "{axes}");
    // Two upright edges: X along Z.
    let along = failure(
        &mut doc,
        move_small(
            json!({"origin": small_corner()}),
            json!({"origin": vertex([&top(), &side(RIGHT), &side(BACK)]),
                   "z_axis": edge(&side(RIGHT), &side(BACK)),
                   "x_axis": edge(&side(FRONT), &side(RIGHT))}),
            false,
        ),
    );
    assert!(
        along.contains("the target frame: the X axis is along the Z axis"),
        "{along}"
    );
}

/// The `feature_curves` query's curve of a feature.
fn drawn_curve(doc: &Document<MockKernel>, uid: &str) -> Option<Vec<[f64; 3]>> {
    let curves = query(doc, json!({"query": "feature_curves"}));
    let curve = curves
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["uid"] == uid)?;
    Some(
        curve["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| std::array::from_fn(|i| p[i].as_f64().unwrap()))
            .collect(),
    )
}

#[track_caller]
fn assert_curve_moved(curve: &[[f64; 3]], moved: &[[f64; 3]], by: impl Fn([f64; 3]) -> [f64; 3]) {
    assert_eq!(curve.len(), moved.len());
    for (p, q) in curve.iter().zip(moved) {
        assert_near(&json!(q), by(*p));
    }
}

/// A Helix Curve about Z at the origin moved from the origin's frame onto
/// the frame on the block's top: the Move's own curve, the helix no longer
/// drawn where it was; it follows a taller block. With Create Copy both
/// are drawn; a feature that makes no curve is refused.
#[test]
fn a_helix_curve_moves_from_frame_to_frame() {
    let mut doc = block();
    let helix = add(
        &mut doc,
        json!({"type": "helix_curve", "axis": "z", "radius": 5, "pitch": 2, "revolutions": 3}),
    );
    let around = drawn_curve(&doc, &helix).expect("the helix is drawn");
    let def = |copy: bool| {
        json!({"type": "move", "bodies": [], "curves": [helix], "copy": copy,
               "transform": {"type": "frame_to_frame", "from": {"origin": "origin"},
                             "to": top_frame()}})
    };
    let uid = moved(&mut doc, def(false));
    assert_eq!(drawn_curve(&doc, &helix), None, "the helix moved");
    let on_top = drawn_curve(&doc, &uid).expect("the move's curve");
    // X along -X, Y along -Y, from the corner (60, 40, 20).
    assert_curve_moved(&around, &on_top, |p| {
        [60.0 - p[0], 40.0 - p[1], 20.0 + p[2]]
    });
    let feature = query(&doc, json!({"query": "feature", "uid": uid}));
    assert_eq!(feature["def"]["curves"], json!([helix]));

    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d3", "value": 25}),
    );
    let higher = drawn_curve(&doc, &uid).expect("the move's curve");
    assert_curve_moved(&around, &higher, |p| {
        [60.0 - p[0], 40.0 - p[1], 25.0 + p[2]]
    });

    // A copy: the helix stays drawn where it is.
    let mut doc = block();
    let helix_again = add(
        &mut doc,
        json!({"type": "helix_curve", "axis": "z", "radius": 5, "pitch": 2, "revolutions": 3}),
    );
    assert_eq!(helix_again, helix);
    let copied = moved(&mut doc, def(true));
    assert_eq!(drawn_curve(&doc, &helix).as_deref(), Some(&around[..]));
    let copy = drawn_curve(&doc, &copied).expect("the copy's curve");
    assert_curve_moved(&around, &copy, |p| [60.0 - p[0], 40.0 - p[1], 20.0 + p[2]]);
    let refused = refusal(
        &mut doc,
        json!({"type": "move", "bodies": [], "curves": ["F2"],
               "transform": {"type": "frame_to_frame", "from": {"origin": "origin"},
                             "to": top_frame()}}),
    );
    assert!(
        refused.contains("a feature that makes no curve"),
        "{refused}"
    );
}

/// The blocks of [`two_blocks`], the big one (F2.b0, its height d3) in a
/// component Base whose occurrence places it 200 mm along X, the small one
/// (F4.b0) in the root; the occurrence's path and Base's uid.
fn blocks_in_two_components() -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(prism_kernel());
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Base",
               "transform": {"translation": [200, 0, 0]}}),
    );
    let occurrence = made["occurrence"]
        .as_str()
        .expect("an occurrence")
        .to_owned();
    let component = made["component"].as_str().expect("a component").to_owned();
    command(
        &mut doc,
        json!([{"cmd": "sketch.create"},
               {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
               {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F1", "region": REGION}],
                "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
               {"cmd": "activate_component", "component": "C0"},
               {"cmd": "sketch.create"},
               {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [100, 0], "width": 10, "height": 10},
               {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F3", "region": REGION}],
                "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}]),
    );
    assert_bounds(&doc, "F4.b0", [100.0, 0.0, 0.0], [110.0, 10.0, 5.0]);
    (doc, occurrence, component)
}

/// [`top_frame`] picked through the occurrence `path`: each reference with
/// the path beside it.
fn top_frame_in(path: &str) -> Value {
    let mut frame = top_frame();
    for key in ["origin", "z_axis", "x_axis"] {
        frame[format!("{key}_occurrence")] = json!(path);
    }
    frame
}

/// A frame picked through another component's occurrence (mitcad#3432):
/// the small block of the root goes onto the frame on the top of Base's
/// block where Base's occurrence places it (its back right top corner at
/// (260, 40, 20)), and follows when that block grows and when the
/// occurrence moves; saved and reopened, the paths stay.
#[test]
fn a_body_moved_onto_a_frame_on_a_body_of_another_component_follows_that_body() {
    let (mut doc, base, _) = blocks_in_two_components();
    let uid = moved(
        &mut doc,
        move_small(
            json!({"origin": small_corner()}),
            top_frame_in(&base),
            false,
        ),
    );
    assert_bounds(&doc, "F4.b0", [250.0, 30.0, 20.0], [260.0, 40.0, 25.0]);

    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d3", "value": 25}),
    );
    assert_bounds(&doc, "F4.b0", [250.0, 30.0, 25.0], [260.0, 40.0, 30.0]);

    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": base,
               "transform": {"translation": [300, 0, 0]}}),
    );
    assert_bounds(&doc, "F4.b0", [350.0, 30.0, 25.0], [360.0, 40.0, 30.0]);

    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let feature = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid.as_str())
        .expect("the move");
    assert_eq!(feature["transform"]["to"], top_frame_in(&base));
    let mut loaded = Document::from_json(&saved, prism_kernel()).unwrap();
    loaded.recompute();
    assert_bounds(&loaded, "F4.b0", [350.0, 30.0, 25.0], [360.0, 40.0, 30.0]);
}

/// A coordinate system of another component, picked whole through its
/// occurrence (mitcad#3432), is a target frame too; without the path it
/// is refused in words, as geometry of another component.
#[test]
fn a_coordinate_system_of_another_component_is_a_frame_through_its_occurrence() {
    let (mut doc, base, base_component) = blocks_in_two_components();
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": base_component}),
    );
    // At Base's top back right corner, with Base's axes.
    let corner = add(
        &mut doc,
        json!({"type": "coordinate_system",
               "origin": vertex([&top(), &side(RIGHT), &side(BACK)])}),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let refused = refusal(
        &mut doc,
        move_small(
            json!({"origin": small_corner()}),
            json!({"coordinate_system": corner}),
            false,
        ),
    );
    assert!(refused.contains("is in Base"), "{refused}");
    moved(
        &mut doc,
        move_small(
            json!({"origin": small_corner()}),
            json!({"coordinate_system": corner, "coordinate_system_occurrence": base}),
            false,
        ),
    );
    // The component's axes at (260, 40, 20): the block's corner there.
    assert_bounds(&doc, "F4.b0", [260.0, 40.0, 20.0], [270.0, 50.0, 25.0]);
}

/// A frame defined in the move takes an offset along its Z and an angle
/// about it after its flips, as a Coordinate System (mitcad#3432): the
/// start frame 5 mm up the small block's side, the target frame on the big
/// block's top turned 90 deg (its X along -Y, its Y along +X) and raised
/// 5 mm. The values are the move's parameters, saved with it.
#[test]
fn a_frame_defined_in_the_move_takes_an_offset_and_an_angle() {
    let mut doc = two_blocks();
    let mut to = top_frame();
    to["offset"] = json!(5);
    to["angle"] = json!("90 deg");
    let uid = moved(
        &mut doc,
        move_small(json!({"origin": small_corner(), "offset": 5}), to, false),
    );
    // Its corner (local 0, 0, -5 in the start frame) at (60, 40, 20).
    assert_bounds(&doc, "F4.b0", [60.0, 30.0, 20.0], [70.0, 40.0, 25.0]);

    let feature = query(&doc, json!({"query": "feature", "uid": uid}));
    let to = &feature["def"]["transform"]["to"];
    assert!(
        to.get("offset").is_some() && to.get("angle").is_some(),
        "{to}"
    );
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, prism_kernel()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.to_json(), saved);
    assert_bounds(&loaded, "F4.b0", [60.0, 30.0, 20.0], [70.0, 40.0, 25.0]);

    // A coordinate system picked whole takes them too: the XY plane
    // raised 5 mm and turned 90 deg.
    let mut doc = two_blocks();
    moved(
        &mut doc,
        move_small(
            json!({"origin": small_corner()}),
            json!({"coordinate_system": "xy", "offset": 5, "angle": "90 deg"}),
            false,
        ),
    );
    // X along +Y, Y along -X: x -10..0, y 0..10, z 5..10.
    assert_bounds(&doc, "F4.b0", [-10.0, 0.0, 5.0], [0.0, 10.0, 10.0]);
}

/// A vertex of the small block (F4.b0) where three of its faces meet.
fn small_vertex(faces: [String; 3]) -> Value {
    let name = VertexName::new(faces.map(|f| f.parse::<FaceName>().unwrap())).unwrap();
    json!({"body": "F4.b0", "vertex": name.to_string()})
}

/// The small block of [`two_blocks`] moved from its bottom corner onto a
/// frame whose origin is the top back right corner of the big block
/// (260, 40, 20; picked through Base's occurrence, 200 mm along X) and
/// whose axes are on the small block itself, `h` its height: Z along the
/// construction axis from its bottom front left corner (100, 0, 0) to its
/// top back left one (100, 10, h), X along its bottom front edge pointing
/// away from the origin (-X). Z is (0, 10, h) / n, Y (0, -h, 10) / n, n
/// the length of (0, 10, h); the block's low and high corners.
fn turned_onto_base(h: f64) -> ([f64; 3], [f64; 3]) {
    let n = (100.0 + h * h).sqrt();
    let across = 10.0 * h / n;
    (
        [250.0, 40.0 - across, 20.0],
        [260.0, 40.0 + across, 20.0 + n],
    )
}

/// Save as Component of a move whose target frame mixes references
/// inside and outside the saved component (mitcad#3450): the big block in
/// Base, the small one (as high as the parameter `height`) and its
/// construction axis in Mover, moved onto the frame of
/// [`turned_onto_base`]. Saved, only the origin on Base is fixed, where it
/// is in Mover's coordinates; the axes stay Mover's own geometry, so a
/// taller block in the new design turns the frame about the origin, which
/// stays where it was.
#[test]
fn save_as_component_fixes_only_the_frame_references_outside_it() {
    let dir = mitcad_model::testing::unique_temp_dir("3450-frame");
    let mut doc = Document::new(prism_kernel());
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Base",
               "transform": {"translation": [200, 0, 0]}}),
    );
    let base = made["occurrence"]
        .as_str()
        .expect("an occurrence")
        .to_owned();
    command(
        &mut doc,
        json!([{"cmd": "sketch.create"},
               {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
               {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F1", "region": REGION}],
                "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
               {"cmd": "activate_component", "component": "C0"},
               {"cmd": "add_parameter", "name": "height", "expression": "5 mm"}]),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Mover",
               "transform": {"translation": [0, 0, 0]}}),
    );
    let mover = made["component"].as_str().expect("a component").to_owned();
    command(
        &mut doc,
        json!([{"cmd": "sketch.create"},
               {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [100, 0], "width": 10, "height": 10},
               {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F3", "region": REGION}],
                "extent": {"type": "distance", "distance": "height"}, "operation": "new_body"}}]),
    );
    assert_bounds(&doc, "F4.b0", [100.0, 0.0, 0.0], [110.0, 10.0, 5.0]);
    let small = |face: &str| format!("F4:{face}");
    let start = small(&format!("start({REGION})"));
    let end = small(&format!("end({REGION})"));
    let axis = add(
        &mut doc,
        json!({"type": "construction_axis", "definition": {"type": "two_points",
               "point1": small_vertex([start.clone(), small(&format!("side({FRONT})")),
                                       small(&format!("side({LEFT})"))]),
               "point2": small_vertex([end, small(&format!("side({BACK})")),
                                       small(&format!("side({LEFT})"))])}}),
    );
    let bottom_front = EdgeName::new(
        start.parse().unwrap(),
        small(&format!("side({FRONT})")).parse().unwrap(),
    );
    let mut to = top_frame_in(&base);
    to["z_axis"] = json!(axis);
    to["x_axis"] = json!({"body": "F4.b0", "edge": bottom_front.to_string()});
    for key in ["z_axis_occurrence", "x_axis_occurrence"] {
        to.as_object_mut().unwrap().remove(key);
    }
    let uid = moved(
        &mut doc,
        move_small(json!({"origin": small_corner()}), to, false),
    );
    let (low, high) = turned_onto_base(5.0);
    assert_bounds(&doc, "F4.b0", low, high);
    let move_name = query(&doc, json!({"query": "feature", "uid": uid}))["name"]
        .as_str()
        .unwrap()
        .to_owned();

    // Listed: the origin on Base:1 alone, frozen.
    let listed = query(
        &doc,
        json!({"query": "save_component_as_design", "component": mover}),
    );
    assert_eq!(listed["blocked"], Value::Null, "{listed}");
    let references = listed["references"].as_array().unwrap();
    assert_eq!(references.len(), 1, "{listed}");
    assert_eq!(references[0]["kind"], "point");
    assert_eq!(references[0]["target"], "Base:1");
    assert_eq!(references[0]["frozen"], true);
    assert_eq!(
        references[0]["message"],
        format!("{move_name}: its point on Base:1, frozen at its current geometry")
    );

    let before = doc.to_json();
    let path = dir.join("Mover.mitcad");
    let saved = command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": mover,
               "path": path, "base": dir}),
    );
    assert_eq!(saved["references"], listed["references"], "{saved}");
    assert_eq!(doc.to_json(), before);

    // Opened: the move builds to the same place, its origin a fixed point
    // where Base's corner is, its axes still Mover's geometry.
    let text = std::fs::read_to_string(&path).unwrap();
    let mut opened = Document::from_json(&text, prism_kernel()).unwrap();
    opened.recompute();
    for f in opened.features() {
        assert!(
            opened.status(f.uid).is_some_and(|s| s.is_ok()),
            "{}: {:?}",
            f.name,
            opened.status(f.uid)
        );
    }
    let frozen = opened
        .features()
        .find(|f| f.name == move_name)
        .expect("the move")
        .uid;
    let feature = query(
        &opened,
        json!({"query": "feature", "uid": frozen.to_string()}),
    );
    let to = &feature["def"]["transform"]["to"];
    assert_near(&to["origin"]["point"], [260.0, 40.0, 20.0]);
    for key in [
        "origin_occurrence",
        "z_axis_occurrence",
        "x_axis_occurrence",
    ] {
        assert!(to.get(key).is_none(), "{to}");
    }
    assert!(to.get("coordinate_system").is_none(), "{to}");
    assert!(to["z_axis"].is_string(), "the construction axis: {to}");
    assert!(to["x_axis"].get("edge").is_some(), "the block's edge: {to}");
    let bodies: Vec<BodyUid> = opened
        .instances()
        .into_iter()
        .filter(|i| i.visible)
        .map(|i| i.body)
        .collect();
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    let body = bodies[0].to_string();
    assert_bounds(&opened, &body, low, high);

    // A taller block turns the frame about the origin, which stays.
    command(
        &mut opened,
        json!({"cmd": "set_parameter", "name": "height", "value": 10}),
    );
    let (low, high) = turned_onto_base(10.0);
    assert_bounds(&opened, &body, low, high);
    let _ = std::fs::remove_dir_all(&dir);
}
