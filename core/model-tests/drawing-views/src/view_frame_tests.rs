// SPDX-License-Identifier: MIT
//! Orient In (mitcad#3661) on the mock kernel: a base view of one
//! occurrence oriented in its component keeps a nested subassembly's
//! arrangement and its projected, section and detail views where they are
//! as the occurrence is turned and moved, fits the sheet the same way, and
//! takes Current View in its own axes; one oriented in the assembly follows
//! the occurrence; only a base view of one occurrence takes the frame.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn view_of(doc: &Document<MockKernel>, id: u64) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id} in D1"))
}

fn box_of(doc: &Document<MockKernel>, id: u64) -> [[f64; 2]; 2] {
    let view = view_of(doc, id);
    assert_ne!(view["broken"], true, "{view}");
    let corner = |i: usize| {
        [0, 1].map(|k| {
            view["box"][i][k]
                .as_f64()
                .unwrap_or_else(|| panic!("{view}"))
        })
    };
    [corner(0), corner(1)]
}

fn size(b: [[f64; 2]; 2]) -> [f64; 2] {
    [b[1][0] - b[0][0], b[1][1] - b[0][1]]
}

fn same_box(a: [[f64; 2]; 2], b: [[f64; 2]; 2]) {
    for (p, q) in a.iter().zip(&b) {
        assert!(near(p[0], q[0]) && near(p[1], q[1]), "{a:?} != {b:?}");
    }
}

fn added(doc: &mut Document<MockKernel>, cmd: Value) -> u64 {
    let result = command(doc, cmd);
    result["view"]
        .as_u64()
        .unwrap_or_else(|| panic!("{result}"))
}

/// A block of `width` x `depth` x `height` at the active component's
/// origin, its sketch `sketch` (the extrude the next feature).
fn block(doc: &mut Document<MockKernel>, sketch: &str, width: f64, depth: f64, height: f64) {
    command(
        doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0], "width": width, "height": depth},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
              "extent": {"type": "distance", "distance": height}, "operation": "new_body"}},
        ]),
    );
}

/// Frame (a subassembly, O1) holding Plate (a 40 x 30 x 5 block at its
/// origin) and Rail (a 10 x 30 x 10 block placed 50 mm along its x), in
/// the root. Seen from above in Frame's own axes it is 60 x 30. Returns
/// Frame's occurrence.
fn frame_assembly() -> (Document<MockKernel>, String) {
    let mut doc = Document::new(MockKernel::default());
    let created = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Frame"}),
    );
    let frame = created["occurrence"].as_str().unwrap().to_owned();
    let frame_component = created["component"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate"}),
    );
    block(&mut doc, "F1", 40.0, 30.0, 5.0);
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": frame_component}),
    );
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Rail",
               "transform": {"translation": [50, 0, 0]}}),
    );
    block(&mut doc, "F3", 10.0, 30.0, 10.0);
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    (doc, frame)
}

/// Frame turned a quarter about z and moved, as a joint or a drag would.
fn turn(doc: &mut Document<MockKernel>, frame: &str) {
    command(
        doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": frame,
               "transform": {"translation": [200, 40, 0],
                             "rotation": {"axis": [0, 0, 1], "angle": std::f64::consts::FRAC_PI_2}}}),
    );
}

#[test]
fn a_subassemblys_view_keeps_its_arrangement_and_its_views_in_its_own_axes() {
    let (mut doc, frame) = frame_assembly();
    let subject = json!({"type": "occurrence", "occurrence": frame});
    // Oriented in Frame by default: one occurrence.
    let base = added(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [90, 200], "scale": "1:1", "subject": subject}),
    );
    assert_eq!(view_of(&doc, base)["frame"], "component");
    let ([w, h], own) = (size(box_of(&doc, base)), box_of(&doc, base));
    assert!(near(w, 60.0) && near(h, 30.0), "{own:?}");
    // Its projected, section and detail views take its frame.
    let right = added(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": base,
               "side": "below"}),
    );
    let section = added(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": base,
               "line": [[50, 200], [140, 200]], "at": [250, 200]}),
    );
    // The detail round Plate's right-hand edge (40 mm along Frame's x).
    let detail = added(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": base,
               "center": [100, 200], "radius": 8, "at": [250, 120]}),
    );
    for id in [right, section, detail] {
        assert_eq!(view_of(&doc, id)["frame"], "component", "view {id}");
    }
    // A second view of Frame, oriented in the assembly.
    let assembled = added(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [90, 80], "scale": "1:1", "subject": subject, "frame": "assembly"}),
    );
    let before: Vec<[[f64; 2]; 2]> = [right, section, detail]
        .iter()
        .map(|id| box_of(&doc, *id))
        .collect();

    // Turned a quarter and moved: Frame's own view, with its views and its
    // children's arrangement, stays; the assembly's sees it turned.
    turn(&mut doc, &frame);
    same_box(box_of(&doc, base), own);
    for (id, was) in [right, section, detail].iter().zip(&before) {
        same_box(box_of(&doc, *id), *was);
    }
    let [w, h] = size(box_of(&doc, assembled));
    assert!(near(w, 30.0) && near(h, 60.0), "{w} x {h}");

    // Switched to the assembly: the view and its views follow Frame now,
    // and say so; its section still cuts it and its detail still shows
    // the edge (no view is broken or empty).
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": base, "frame": "assembly"}),
    );
    for id in [base, right, section, detail] {
        assert_eq!(view_of(&doc, id)["frame"], "assembly", "view {id}");
        box_of(&doc, id);
    }
    let [w, h] = size(box_of(&doc, base));
    assert!(near(w, 30.0) && near(h, 60.0), "{w} x {h}");
    // And back: as it was.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": base, "frame": "component"}),
    );
    same_box(box_of(&doc, base), own);
    for id in [right, section, detail] {
        box_of(&doc, id);
    }
}

#[test]
fn a_view_in_its_component_fits_the_sheet_and_takes_the_camera_in_its_own_axes() {
    let (mut doc, frame) = frame_assembly();
    let subject = json!({"type": "occurrence", "occurrence": frame});
    let fitted = added(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [120, 150], "scale": "fit", "subject": subject}),
    );
    let fit = view_of(&doc, fitted)["scale_text"].clone();
    // Turned: a view fitted now in Frame's axes takes the same scale.
    turn(&mut doc, &frame);
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": fitted}),
    );
    let again = added(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [120, 150], "scale": "fit", "subject": subject}),
    );
    assert_eq!(view_of(&doc, again)["scale_text"], fit);
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": again}),
    );

    // Current View from above, the screen's up along the design's y: both
    // frames see what the camera sees, 30 wide and 60 high.
    let camera = json!({"toward_eye": [0, 0, 1], "up": [0, 1, 0]});
    let own = added(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "camera": camera,
               "at": [90, 150], "scale": "1:1", "subject": subject}),
    );
    let assembled = added(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "camera": camera,
               "at": [250, 150], "scale": "1:1", "subject": subject, "frame": "assembly"}),
    );
    for id in [own, assembled] {
        let [w, h] = size(box_of(&doc, id));
        assert!(near(w, 30.0) && near(h, 60.0), "view {id}: {w} x {h}");
    }
    // Frame put back square: the view taken in its axes stays as taken,
    // the assembly's turns with it.
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": frame,
               "transform": {"translation": [0, 0, 0]}}),
    );
    let [w, h] = size(box_of(&doc, own));
    assert!(near(w, 30.0) && near(h, 60.0), "{w} x {h}");
    let [w, h] = size(box_of(&doc, assembled));
    assert!(near(w, 60.0) && near(h, 30.0), "{w} x {h}");
    // The camera's direction is its own: it does not go with one given.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": own, "camera": camera,
               "direction": "top"}),
    );
    assert!(error.contains("not both"), "{error}");
}

#[test]
fn only_a_base_view_of_one_occurrence_is_oriented_in_its_component() {
    let (mut doc, frame) = frame_assembly();
    // The whole design: in the assembly, and refused in a component.
    let design = added(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [120, 150], "scale": "1:1"}),
    );
    assert_eq!(view_of(&doc, design)["frame"], "assembly");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "frame": "component"}),
    );
    assert!(
        error.contains("only when it shows one occurrence"),
        "{error}"
    );
    // A projected view takes its base view's.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": design,
               "side": "right", "frame": "assembly"}),
    );
    assert!(error.contains("only a base view"), "{error}");
    // Shows changed to one occurrence: the frame stays as it was until it
    // is chosen.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": design,
               "subject": {"type": "occurrence", "occurrence": frame}}),
    );
    assert_eq!(view_of(&doc, design)["frame"], "assembly");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": design, "frame": "component"}),
    );
    assert_eq!(view_of(&doc, design)["frame"], "component");
    // Saved as `component`; a view in the assembly saves no field.
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(
        saved["drawings"][0]["sheets"][0]["views"][0]["frame"], "component",
        "{saved}"
    );
}
