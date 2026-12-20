// SPDX-License-Identifier: MIT
//! A sketch on a coordinate system keeps its frame (mitcad#5469, cloud
//! report #2115): Create Sketch's `upright` (mitcad#692) turned a new sketch
//! on a coordinate system so that the design's +Z was up, off the frame's
//! X. Now `sketch.create` and `sketch.redefine_plane` with `upright` leave a
//! coordinate system's and a joint origin's frame as it is: the sketch's x,
//! y and normal are the frame's X, Y and Z, and no own frame is stored. The
//! frame's YZ and XZ planes are own frames on it (what the application
//! stores for a pick of the triad's X or Y line) and follow the coordinate
//! system when its references change. Origin planes keep their upright
//! turn. With the mock kernel: the frames are datums.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn uid(result: &Value) -> String {
    result["uid"].as_str().unwrap().to_owned()
}

fn vector(value: &Value) -> [f64; 3] {
    std::array::from_fn(|i| {
        value[i]
            .as_f64()
            .unwrap_or_else(|| panic!("no vector: {value}"))
    })
}

fn minus(v: [f64; 3]) -> [f64; 3] {
    v.map(|c| -c)
}

/// A datum's or a sketch's frame: its origin, x axis, y axis and normal.
fn frame_of(frame: &Value) -> [[f64; 3]; 4] {
    [
        vector(&frame["origin"]),
        vector(&frame["x_axis"]),
        vector(&frame["y_axis"]),
        vector(&frame["normal"]),
    ]
}

fn datum(doc: &Document<MockKernel>, uid: &str) -> [[f64; 3]; 4] {
    let datum = query(doc, json!({"query": "datum", "uid": uid}));
    assert_eq!(datum["type"], "plane", "{datum}");
    frame_of(&datum)
}

fn sketch_frame(doc: &Document<MockKernel>, uid: &str) -> [[f64; 3]; 4] {
    let sketch = query(doc, json!({"query": "sketch", "uid": uid}));
    assert!(sketch["frame"].is_object(), "{uid} has no frame: {sketch}");
    frame_of(&sketch["frame"])
}

/// The own frame sketch `uid`'s definition stores, if any.
fn stored_frame(doc: &Document<MockKernel>, uid: &str) -> Option<Value> {
    let feature = query(doc, json!({"query": "feature", "uid": uid}));
    feature["def"].get("frame").cloned()
}

#[track_caller]
fn assert_axes(what: &str, got: [[f64; 3]; 4], origin: [f64; 3], axes: [[f64; 3]; 3]) {
    let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() <= 1e-9);
    assert!(
        near(got[0], origin)
            && near(got[1], axes[0])
            && near(got[2], axes[1])
            && near(got[3], axes[2]),
        "{what}: origin {:?}, x {:?}, y {:?}, normal {:?}; expected origin {origin:?}, axes {axes:?}",
        got[0],
        got[1],
        got[2],
        got[3]
    );
}

/// CoordinateSystem1 (F2) at (10, 10, 10): its Z the normal of Plane1
/// (F1, through the X axis tilted `tilt` from XY), its X the component's X
/// turned `turn` about Z, so that X leans out of the XY plane and the
/// upright turn would put the design's +Z up instead.
fn design() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    for (name, expression) in [("tilt", "30 deg"), ("turn", "20 deg")] {
        command(
            &mut d,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    let plane = command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "angle", "line": "x", "angle": "tilt", "plane": "xy"}}}),
    );
    assert_eq!(uid(&plane), "F1");
    let frame = command(&mut d, coordinate_system([10.0, 10.0, 10.0]));
    assert_eq!(uid(&frame), "F2");
    let status = query(&d, json!({"query": "feature", "uid": "F2"}))["status"].clone();
    assert_eq!(status, "ok");
    d
}

/// The command that adds CoordinateSystem1 at `origin` (F2 from then on),
/// or edits it there.
fn coordinate_system(origin: [f64; 3]) -> Value {
    json!({"cmd": "add_feature", "def": coordinate_system_def(origin)})
}

fn coordinate_system_def(origin: [f64; 3]) -> Value {
    json!({"type": "coordinate_system", "origin": {"point": origin},
           "z_axis": "F1", "angle": "turn"})
}

const YZ: [[f64; 3]; 2] = [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
const XZ: [[f64; 3]; 2] = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];

fn own_frame(axes: [[f64; 3]; 2]) -> Value {
    json!({"origin": [0, 0, 0], "x_axis": axes[0], "y_axis": axes[1]})
}

#[test]
fn an_upright_sketch_on_a_coordinate_system_keeps_its_x_and_y() {
    let mut d = design();
    let [origin, x, y, z] = datum(&d, "F2");
    // The frame's X leans out of the XY plane: an upright sketch's x lies
    // in it (square to the design's Z), so the turn would show.
    assert!(x[2].abs() > 0.1, "the frame's X {x:?}");

    // Create Sketch, as the application sends it.
    let depth = d.undo_depth();
    let added = command(
        &mut d,
        json!({"cmd": "sketch.create", "plane": "F2", "upright": true}),
    );
    let on_frame = uid(&added);
    assert_eq!(d.undo_depth(), depth + 1, "one undo step");
    assert_axes(
        "Create Sketch on CoordinateSystem1",
        sketch_frame(&d, &on_frame),
        origin,
        [x, y, z],
    );
    assert!(stored_frame(&d, &on_frame).is_none(), "no own frame stored");

    // Change Sketch Plane of an upright sketch on XZ onto it: the own frame
    // of XZ goes, and none comes in its place.
    let moved = uid(&command(
        &mut d,
        json!({"cmd": "sketch.create", "plane": "xz", "upright": true}),
    ));
    assert!(stored_frame(&d, &moved).is_some(), "XZ's upright frame");
    command(
        &mut d,
        json!({"cmd": "sketch.redefine_plane", "sketch": moved, "plane": "F2", "upright": true}),
    );
    assert_axes(
        "Change Sketch Plane onto CoordinateSystem1",
        sketch_frame(&d, &moved),
        origin,
        [x, y, z],
    );
    assert!(stored_frame(&d, &moved).is_none(), "no own frame stored");

    // Unchanged: the XZ origin plane's upright frame, seen from FRONT, and a
    // construction plane's upright turn (Plane1's own y is not the
    // design's Z projected onto it).
    let xz = uid(&command(
        &mut d,
        json!({"cmd": "sketch.create", "plane": "xz", "upright": true}),
    ));
    assert_axes(
        "XZ",
        sketch_frame(&d, &xz),
        [0.0; 3],
        [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
    );
    let tilted = uid(&command(
        &mut d,
        json!({"cmd": "sketch.create", "plane": "F1", "upright": true}),
    ));
    let [_, _, up, _] = sketch_frame(&d, &tilted);
    assert!(
        up[0].abs() < 1e-9 && up[2] > 0.0,
        "a construction plane's upright y is the design's Z projected: {up:?}"
    );

    // A script without `upright` gets the frame as ever.
    let plain = uid(&command(
        &mut d,
        json!({"cmd": "sketch.create", "plane": "F2"}),
    ));
    assert_axes(
        "without upright",
        sketch_frame(&d, &plain),
        origin,
        [x, y, z],
    );
}

#[test]
fn an_upright_sketch_on_a_joint_origin_keeps_its_x_and_y() {
    let mut d = Document::new(MockKernel::default());
    // A joint origin whose X leans out of the XY plane.
    let joint = uid(&command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin",
               "geometry": {"origin": [5, 0, 0], "normal": [0, -0.6, 0.8], "x_axis": [1, 0, 1]}}}),
    ));
    let [origin, x, y, z] = datum(&d, &joint);
    assert!(x[2].abs() > 0.1, "the joint origin's X {x:?}");
    let on_joint = uid(&command(
        &mut d,
        json!({"cmd": "sketch.create", "plane": joint, "upright": true}),
    ));
    assert_axes(
        "Create Sketch on a joint origin",
        sketch_frame(&d, &on_joint),
        origin,
        [x, y, z],
    );
    assert!(stored_frame(&d, &on_joint).is_none(), "no own frame stored");
}

#[test]
fn the_yz_and_xz_planes_of_a_coordinate_system_follow_it() {
    let mut d = design();
    // As the application stores a pick of the triad's X line (the YZ
    // plane) and its Y line (the XZ plane), with `upright` beside it.
    let yz = uid(&command(
        &mut d,
        json!({"cmd": "sketch.create", "plane": "F2", "upright": true, "frame": own_frame(YZ)}),
    ));
    let xz = uid(&command(
        &mut d,
        json!({"cmd": "sketch.create", "plane": "F2", "upright": true, "frame": own_frame(XZ)}),
    ));
    let check = |d: &Document<MockKernel>, when: &str| {
        let [origin, x, y, z] = datum(d, "F2");
        // YZ: x along the frame's Y, y along its Z, normal its X.
        assert_axes(
            &format!("YZ {when}"),
            sketch_frame(d, &yz),
            origin,
            [y, z, x],
        );
        // XZ: x along its X, y along its Z, normal its -Y (seen from -Y,
        // as the origin's XZ plane is).
        assert_axes(
            &format!("XZ {when}"),
            sketch_frame(d, &xz),
            origin,
            [x, z, minus(y)],
        );
        // The own frames stay as stored: on the frame, not in the design.
        for (sketch, axes) in [(&yz, YZ), (&xz, XZ)] {
            let stored = stored_frame(d, sketch).expect("an own frame");
            assert_eq!(vector(&stored["x_axis"]), axes[0], "{when}: {stored}");
            assert_eq!(vector(&stored["y_axis"]), axes[1], "{when}: {stored}");
        }
        [origin, x, y, z]
    };
    let before = check(&d, "as made");

    // Its references change: Plane1 tilts further, X turns the other way,
    // and the origin moves.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "tilt", "expression": "55 deg"}),
    );
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "turn", "expression": "-35 deg"}),
    );
    command(
        &mut d,
        json!({"cmd": "edit_feature", "uid": "F2", "def": coordinate_system_def([-4.0, 12.0, 30.0])}),
    );
    let after = check(&d, "after the edit");
    assert_ne!(before[0], after[0], "the origin moved");
    assert!(
        (0..3).any(|i| (before[1][i] - after[1][i]).abs() > 0.1),
        "the frame turned: {:?} -> {:?}",
        before[1],
        after[1]
    );
    assert!(
        (0..3).any(|i| (before[3][i] - after[3][i]).abs() > 0.1),
        "the frame tilted: {:?} -> {:?}",
        before[3],
        after[3]
    );
}
