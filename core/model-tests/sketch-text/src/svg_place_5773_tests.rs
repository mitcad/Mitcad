// SPDX-License-Identifier: MIT
//! Insert SVG's placement panel on planes other than XY (mitcad#5773,
//! follow-up of mitcad#5709), with the mock kernel. The panel draws a new
//! sketch's drawing on the frame the `image_reference_outline` query gives
//! for the plane (`newSketchFrame`, app/files/MainWindowSvgPlace.cpp), and
//! OK makes the sketch with `sketch.create` on that plane: the two frames
//! must be the same one, on an origin plane, a construction plane at an
//! angle, an offset plane, a model face, and the XY plane of an active
//! sub-component (whose occurrence the panel then places it by, as the
//! sketch is drawn there). Then the insert is one undo step: the new sketch
//! with its drawing (`merge_undo`), or the one edit of the edited sketch.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

type V3 = [f64; 3];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn document(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))
}

fn logo() -> String {
    format!(
        "{}/../../model/data/svg/logo.svg",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn v3(value: &Value) -> V3 {
    let number = |i: usize| {
        value[i]
            .as_f64()
            .unwrap_or_else(|| panic!("no point: {value}"))
    };
    [number(0), number(1), number(2)]
}

fn near3(a: V3, b: V3) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The frame (origin, x, y) the panel draws a new sketch's drawing on,
/// read as `newSketchFrame` reads it: a 2 x 2 pixel image 2 mm wide
/// centred on the plane's origin, unturned; its centre is the origin, half
/// its top edge x, half its left edge (bottom to top) y.
fn panel_frame(doc: &Document<MockKernel>, plane: &Value) -> [V3; 3] {
    let outline = query(
        doc,
        json!({"query": "image_reference_outline", "plane": plane, "pixels": [2, 2],
               "center": [0.0, 0.0], "angle": 0.0, "flip": false, "width": 2.0}),
    );
    let corners: Vec<V3> = outline["corners"]
        .as_array()
        .unwrap_or_else(|| panic!("no corners: {outline}"))
        .iter()
        .map(v3)
        .collect();
    assert_eq!(corners.len(), 4, "{outline}");
    let (top_left, top_right, bottom_right, bottom_left) =
        (corners[0], corners[1], corners[2], corners[3]);
    let mut frame = [[0.0; 3]; 3];
    for i in 0..3 {
        frame[0][i] = (top_left[i] + bottom_right[i]) / 2.0;
        frame[1][i] = (top_right[i] - top_left[i]) / 2.0;
        frame[2][i] = (top_left[i] - bottom_left[i]) / 2.0;
    }
    frame
}

/// The sketch's frame (origin, x axis, y axis) as the `sketch` query
/// gives it, in its component's coordinates.
fn sketch_frame(doc: &Document<MockKernel>, uid: &str) -> [V3; 3] {
    let sketch = query(doc, json!({"query": "sketch", "uid": uid}));
    let frame = &sketch["frame"];
    assert!(frame.is_object(), "no frame: {sketch}");
    [
        v3(&frame["origin"]),
        v3(&frame["x_axis"]),
        v3(&frame["y_axis"]),
    ]
}

/// A 60 x 40 x 20 block (Sketch1 F1, Extrude1 F2, Body1 F2.b0), a plane at
/// 30 degrees to XY about the Y axis (Plane1 F3) and a plane 15 mm above
/// XY (Plane2 F4).
fn block_and_planes() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40}),
    );
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "angle", "line": "y", "angle": "30 deg", "plane": "xy"}}}),
    );
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 15}}}),
    );
    d
}

/// The block's top face as the panel sends a selected planar face.
fn top_face() -> Value {
    json!({"face": format!("F2:end({R})"), "body": "F2.b0"})
}

/// The logo inserted into `sketch` at scale 0.5 with its lower left at
/// (10, 20), as OK sends it: 50 x 30 mm, its text centred at (35, 25) of
/// the sketch (the drawing's (50, 10) at scale 1).
fn insert_half(doc: &mut Document<MockKernel>, sketch: &str) {
    let made = command(
        doc,
        json!({"cmd": "sketch.import_svg", "sketch": sketch, "path": logo(), "scale": 0.5,
               "at": [10.0, 20.0], "stroke_outline": false}),
    );
    assert_eq!(made["size"], json!([50.0, 30.0]), "{made}");
    assert_eq!(made["warnings"], json!([]), "{made}");
    let texts = query(doc, json!({"query": "sketch", "uid": sketch}))["texts"].clone();
    let at = &texts[0]["at"];
    assert!(
        (at[0].as_f64().unwrap() - 35.0).abs() < 1e-9
            && (at[1].as_f64().unwrap() - 25.0).abs() < 1e-9,
        "{texts}"
    );
}

#[test]
fn a_new_sketch_gets_the_frame_the_panel_draws_on() {
    for plane in [
        json!("xy"),
        json!("xz"),
        json!("yz"),
        json!("F3"),
        json!("F4"),
        top_face(),
    ] {
        let mut d = block_and_planes();
        let drawn = panel_frame(&d, &plane);
        // Unit axes at a right angle: the panel takes a sketch millimetre
        // along them as a design millimetre.
        assert!(
            (dot(drawn[1], drawn[1]) - 1.0).abs() < 1e-9,
            "{plane}: {drawn:?}"
        );
        assert!(
            (dot(drawn[2], drawn[2]) - 1.0).abs() < 1e-9,
            "{plane}: {drawn:?}"
        );
        assert!(dot(drawn[1], drawn[2]).abs() < 1e-9, "{plane}: {drawn:?}");
        // OK: sketch.create on the plane as the panel sends it (no upright
        // frame), the drawing into it.
        let created = command(&mut d, json!({"cmd": "sketch.create", "plane": plane}));
        let uid = created["uid"]
            .as_str()
            .expect("the new sketch's uid")
            .to_owned();
        let made = sketch_frame(&d, &uid);
        for (axis, name) in ["origin", "x axis", "y axis"].iter().enumerate() {
            assert!(
                near3(drawn[axis], made[axis]),
                "{plane}: the panel's {name} {:?}, the sketch's {:?}",
                drawn[axis],
                made[axis]
            );
        }
        // Edited: the drawing goes where the sketch's own frame puts it,
        // which stays.
        insert_half(&mut d, &uid);
        let edited = sketch_frame(&d, &uid);
        assert!(
            (0..3).all(|axis| near3(made[axis], edited[axis])),
            "{plane}"
        );
    }
}

#[test]
fn the_planes_frames_lie_where_the_planes_are() {
    let d = block_and_planes();
    // Plane1 holds the Y axis and is 30 degrees from XY.
    let angled = panel_frame(&d, &json!("F3"));
    let normal = cross(angled[1], angled[2]);
    assert!(near3(angled[0], [0.0, 0.0, 0.0]), "{angled:?}");
    assert!(normal[1].abs() < 1e-9, "{normal:?}");
    assert!(
        (normal[2].abs() - 30f64.to_radians().cos()).abs() < 1e-9,
        "{normal:?}"
    );
    // Plane2 15 mm above XY, the top face 20 mm: their frames there,
    // normal to Z.
    for (plane, height) in [(json!("F4"), 15.0), (top_face(), 20.0)] {
        let frame = panel_frame(&d, &plane);
        assert!((frame[0][2] - height).abs() < 1e-9, "{plane}: {frame:?}");
        assert!(
            frame[1][2].abs() < 1e-9 && frame[2][2].abs() < 1e-9,
            "{plane}: {frame:?}"
        );
    }
}

#[test]
fn an_origin_plane_of_an_active_sub_component_gets_the_frame_the_panel_draws_on() {
    // Part, placed turned a quarter clockwise about Z and 200 mm along Y,
    // active.
    let mut d = Document::new(MockKernel::default());
    let created = command(
        &mut d,
        json!({"cmd": "create_component", "name": "Part",
               "transform": {"translation": [0, 200, 0],
                             "rotation": {"axis": [0, 0, 1], "angle": -std::f64::consts::FRAC_PI_2}}}),
    );
    let part = created["component"]
        .as_str()
        .expect("the component")
        .to_owned();
    command(
        &mut d,
        json!({"cmd": "activate_component", "component": part}),
    );
    assert_eq!(document(&d)["active_component"], json!(part));
    // The outline of XY is the plane's own frame; the panel moves it by
    // the placement of the occurrence the active component's origin is
    // drawn at.
    let drawn = panel_frame(&d, &json!("xy"));
    assert!(near3(drawn[0], [0.0, 0.0, 0.0]), "{drawn:?}");
    assert!(near3(drawn[1], [1.0, 0.0, 0.0]), "{drawn:?}");
    assert!(near3(drawn[2], [0.0, 1.0, 0.0]), "{drawn:?}");
    // The new sketch goes into Part, on Part's XY with that frame in
    // Part's coordinates, so its occurrence puts it where the panel drew.
    let uid = command(&mut d, json!({"cmd": "sketch.create", "plane": "xy"}))["uid"]
        .as_str()
        .expect("the new sketch's uid")
        .to_owned();
    assert_eq!(
        query(&d, json!({"query": "feature", "uid": uid}))["component"],
        json!(part)
    );
    let made = sketch_frame(&d, &uid);
    assert!(
        (0..3).all(|axis| near3(drawn[axis], made[axis])),
        "{made:?}"
    );
    insert_half(&mut d, &uid);
}

#[test]
fn ok_into_a_new_sketch_is_one_undo_step() {
    let mut d = block_and_planes();
    let before = document(&d);
    let depth = before["undo_depth"].as_u64().unwrap();
    // OK as insertPlacedSvg sends it, on Plane1.
    let uid = command(&mut d, json!({"cmd": "sketch.create", "plane": "F3"}))["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    insert_half(&mut d, &uid);
    command(
        &mut d,
        json!({"cmd": "merge_undo", "depth": depth, "label": "Insert logo.svg"}),
    );
    let after = document(&d);
    assert_eq!(after["undo_depth"], json!(depth + 1), "{after}");
    assert_eq!(after["undo"], json!("Insert logo.svg"), "{after}");
    // One undo: no sketch, the design as before; the next undo is the
    // step before the insert.
    command(&mut d, json!({"cmd": "undo"}));
    let undone = document(&d);
    assert_eq!(undone["features"], before["features"], "{undone}");
    assert_eq!(undone["undo_depth"], before["undo_depth"], "{undone}");
    assert_eq!(undone["undo"], before["undo"], "{undone}");
}

#[test]
fn ok_into_the_edited_sketch_is_one_undo_step() {
    let mut d = block_and_planes();
    let uid = command(&mut d, json!({"cmd": "sketch.create", "plane": top_face()}))["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut d,
        json!({"cmd": "sketch.add_circle", "sketch": uid, "center": [5, 5], "diameter": 4}),
    );
    let before = document(&d);
    let sketch_before = query(&d, json!({"query": "sketch", "uid": uid}));
    insert_half(&mut d, &uid);
    let after = document(&d);
    assert_eq!(
        after["undo_depth"],
        json!(before["undo_depth"].as_u64().unwrap() + 1),
        "{after}"
    );
    // One undo: the sketch as it was, with its circle; the next undo is
    // the step before (the circle).
    command(&mut d, json!({"cmd": "undo"}));
    let undone = document(&d);
    assert_eq!(undone["undo_depth"], before["undo_depth"], "{undone}");
    assert_eq!(undone["undo"], before["undo"], "{undone}");
    let sketch_now = query(&d, json!({"query": "sketch", "uid": uid}));
    assert_eq!(sketch_now["entities"], sketch_before["entities"]);
    assert_eq!(sketch_now["texts"], sketch_before["texts"]);
}
