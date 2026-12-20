// SPDX-License-Identifier: MIT
//! Surface finish symbols on the mock kernel (mitcad#4170): one slid past
//! its edge's end onto the edge's line, drawing its own extension line
//! and keeping its place when the edge grows; standing square to its
//! edge on the side away from the material, turned by a rotation; one of
//! the sheet without a view, moved and edited; each undone, kept in the
//! design file and drawn by the export.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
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

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}: {}", sheet(doc)["annotations"]))
}

fn group(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .cloned()
        .unwrap_or_else(|| panic!("no group of annotation {id}"))
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}

/// A group's lines, in the order drawn.
fn lines(group: &Value) -> Vec<([f64; 2], [f64; 2])> {
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| {
            let line = i.get("line")?;
            Some((point(&line[0]), point(&line[1])))
        })
        .collect()
}

fn fills(group: &Value) -> usize {
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i.get("fill").is_some())
        .count()
}

/// A group's requirement's angle, radians.
fn writing_angle(group: &Value) -> f64 {
    group["items"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|i| i.get("text").and(i["angle"].as_f64()))
        .unwrap_or_else(|| panic!("no requirement: {group}"))
}

/// A 40 x 30 x 20 block, the kernel listing its front's left and right
/// upright sides (0: x 0, 1: x 40, each z 0 to 20); a drawing with a front
/// view at 1:1 (the block's front 80..120 x 110..130 on the sheet).
/// Returns the sides' names.
fn block() -> (Document<MockKernel>, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .take(2)
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        for (name, x) in names.iter().zip([0.0, 40.0]) {
            curves.insert(
                name.clone(),
                CurveGeometry::Line {
                    start: [x, 0.0, 0.0],
                    end: [x, 0.0, 20.0],
                },
            );
        }
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    (doc, names)
}

fn pick(edge: &str) -> Value {
    json!({"body": "F2.b0", "edge": edge})
}

/// The file saved and read again is the same; the saved file's drawing.
fn reopened(doc: &Document<MockKernel>) -> Value {
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    let file: Value = serde_json::from_str(&saved).unwrap();
    file["drawings"][0].clone()
}

/// The drawing exported as SVG.
fn exported(doc: &mut Document<MockKernel>, name: &str) -> String {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let svg = dir.join(format!("{name}.svg"));
    command(
        doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": svg.to_string_lossy()}),
    );
    let text = std::fs::read_to_string(&svg).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    text
}

#[test]
fn a_finish_slides_onto_its_edges_line_stands_square_to_it_and_turns() {
    let (mut doc, names) = block();
    let id = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "finish",
               "picks": [pick(&names[1])], "finish": {"process": "removal", "text": "Ra 1.6"}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    // On the right side's middle (120, 120), square to it on its right,
    // away from the view's middle: every line right of the side.
    let finish = annotation(&doc, id);
    assert_eq!(finish["finish"]["stand"], "right", "{finish}");
    let g = group(&doc, id);
    assert!(near(lines(&g)[0].0, [120.0, 120.0]), "{g}");
    assert!(
        lines(&g)
            .iter()
            .all(|(a, b)| a[0] >= 120.0 - 1e-6 && b[0] >= 120.0 - 1e-6),
        "{g}"
    );
    // Reading from the right.
    assert!((writing_angle(&g) - std::f64::consts::FRAC_PI_2).abs() < 1e-9);

    // Its tip dragged 15 mm up: a quarter of the side past its top, on
    // its line, with an extension line from 1 mm off the side's end to 2
    // mm past the tip; one undo step.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "slide": [0.5, 15]}),
    );
    assert_eq!(
        undo_label(&doc),
        format!("Move surface finish symbol {id} of Drawing1")
    );
    let slid = annotation(&doc, id);
    assert!(
        (slid["tip_along"].as_f64().unwrap() - 1.25).abs() < 1e-9,
        "{slid}"
    );
    assert_eq!(slid["picks"][0]["edge"], names[1].as_str());
    let g = group(&doc, id);
    assert!(near(lines(&g)[0].0, [120.0, 135.0]), "{g}");
    assert_eq!(fills(&g), 0, "no leader: {g}");
    let extension = |doc: &Document<MockKernel>| {
        lines(&group(doc, id))
            .into_iter()
            .find(|(a, b)| (a[0] - 120.0).abs() < 1e-6 && (b[0] - 120.0).abs() < 1e-6)
    };
    let (from, to) = extension(&doc).expect("an extension line");
    assert!(
        near(from, [120.0, 131.0]) && near(to, [120.0, 137.0]),
        "{from:?} {to:?}"
    );

    // The model changes: the side twice as long. A quarter past its new
    // end, its extension line with it.
    doc.kernel().edge_curves.borrow_mut().insert(
        names[1].clone(),
        CurveGeometry::Line {
            start: [40.0, 0.0, 0.0],
            end: [40.0, 0.0, 40.0],
        },
    );
    let (from, to) = extension(&doc).expect("an extension line");
    assert!(
        near(from, [120.0, 151.0]) && near(to, [120.0, 162.0]),
        "{from:?} {to:?}"
    );

    // Rotation 30: turned so whatever its edge; its requirement at 30
    // degrees.
    let mut turned = annotation(&doc, id)["finish"].clone();
    turned["rotation"] = json!(30.0);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "finish": turned}),
    );
    assert_eq!(
        undo_label(&doc),
        format!("Edit surface finish symbol {id} of Drawing1")
    );
    assert_eq!(annotation(&doc, id)["finish"]["rotation"], 30.0);
    let angle = writing_angle(&group(&doc, id));
    assert!((angle - 30f64.to_radians()).abs() < 1e-9, "{angle}");
    // More than a whole turn: refused.
    turned["rotation"] = json!(400.0);
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "finish": turned}),
    );
    assert!(error.contains("degrees"), "{error}");

    // Undone: square to its side again, then back on the side's middle
    // (its place along it kept since it was added, mitcad#4109); redone.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(annotation(&doc, id)["finish"]["rotation"].is_null());
    command(&mut doc, json!({"cmd": "undo"}));
    let along = annotation(&doc, id)["tip_along"].as_f64();
    assert!(along.is_none_or(|t| (t - 0.5).abs() < 1e-9), "{along:?}");
    assert!(extension(&doc).is_none());
    command(&mut doc, json!({"cmd": "redo"}));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(annotation(&doc, id)["finish"]["rotation"], 30.0);

    // Saved and read again: its place past the end, its side and its
    // rotation kept; the export draws it.
    let drawing = reopened(&doc);
    let kept = &drawing["sheets"][0]["views"][0]["annotations"][0];
    assert!(
        (kept["tip_along"].as_f64().unwrap() - 1.25).abs() < 1e-9,
        "{kept}"
    );
    assert_eq!(kept["finish"]["rotation"], 30.0, "{kept}");
    assert_eq!(kept["finish"]["stand"], "right", "{kept}");
    assert!(exported(&mut doc, "finish-run-on").contains("Ra 1.6"));
}

#[test]
fn a_new_finish_stands_away_from_the_material_its_view_shows() {
    use mitcad_model::datum::SurfaceGeometry;
    use mitcad_model::kernel::Curve3;
    // Without a face seen face on beside it: away from the view's middle,
    // left of the left side.
    let (mut doc, names) = block();
    let id = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "finish",
               "picks": [pick(&names[0])]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    assert_eq!(annotation(&doc, id)["finish"]["stand"], "left");
    assert!(
        lines(&group(&doc, id))
            .iter()
            .all(|(a, b)| a[0] <= 80.0 + 1e-6 && b[0] <= 80.0 + 1e-6)
    );

    // A planar face the view sees face on left of the side (x -40 to 0,
    // z 0 to 20): the material there, the symbol on the side's right.
    let (mut doc, names) = block();
    let body: BodyUid = "F2.b0".parse().unwrap();
    let faces = doc
        .kernel()
        .face_geometries(doc.body_shape(body).unwrap())
        .unwrap();
    let face = faces
        .iter()
        .flat_map(|(n, _)| n.iter())
        .find(|n| n.contains(":side(c1["))
        .unwrap_or_else(|| panic!("no side face: {faces:?}"))
        .clone();
    doc.kernel().surfaces.borrow_mut().insert(
        face.clone(),
        SurfaceGeometry::Plane {
            origin: [0.0, 0.0, 0.0],
            normal: [0.0, -1.0, 0.0],
        },
    );
    let corners = [
        [-40.0, 0.0, 0.0],
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 20.0],
        [-40.0, 0.0, 20.0],
    ];
    let edge: mitcad_model::EdgeName = names[0].parse().unwrap();
    doc.kernel().face_boundaries.borrow_mut().insert(
        face,
        (0..4)
            .map(|i| {
                (
                    edge.clone(),
                    Curve3::Line {
                        start: corners[i],
                        end: corners[(i + 1) % 4],
                    },
                )
            })
            .collect(),
    );
    // Given a rotation: no side worked out.
    let id = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "finish",
               "picks": [pick(&names[0])], "finish": {"text": "Ra 3.2", "rotation": 0}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let finish = annotation(&doc, id)["finish"].clone();
    assert!(finish["stand"].is_null(), "{finish}");
    // Its Rotation back to Auto (as an older file's finish edited): the
    // side away from the material.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "finish": {"text": "Ra 3.2"}}),
    );
    assert_eq!(annotation(&doc, id)["finish"]["stand"], "right");
    assert!(
        lines(&group(&doc, id))
            .iter()
            .all(|(a, b)| a[0] >= 80.0 - 1e-6 && b[0] >= 80.0 - 1e-6)
    );
}

#[test]
fn a_finish_on_the_sheet_is_a_general_symbol() {
    let (mut doc, _) = block();
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "finish", "sheet": 0,
               "at": [30, 250], "finish": {"process": "removal", "text": "Ra 6.3"}}),
    );
    let id = added["annotation"].as_u64().unwrap();
    assert_eq!(
        undo_label(&doc),
        format!("Add surface finish symbol {id} to Drawing1")
    );
    let entry = annotation(&doc, id);
    assert_eq!(entry["type"], "finish", "{entry}");
    assert!(entry["view"].is_null(), "{entry}");
    assert_eq!(entry["label"], "Ra 6.3");
    // Upright with its root at its place, no leader.
    let g = group(&doc, id);
    assert_eq!(g["class"], "surface-finish");
    assert_eq!(fills(&g), 0, "{g}");
    assert!(near(lines(&g)[0].0, [30.0, 250.0]), "{g}");
    assert!(writing_angle(&g).abs() < 1e-12);

    // Moved by a drag, turned by its rotation.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "move": [10, -5]}),
    );
    assert_eq!(
        undo_label(&doc),
        format!("Move surface finish symbol {id} of Drawing1")
    );
    assert!(near(lines(&group(&doc, id))[0].0, [40.0, 245.0]));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "finish": {"process": "removal", "text": "Ra 6.3", "rotation": 90}}),
    );
    let angle = writing_angle(&group(&doc, id));
    assert!(
        (angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9,
        "{angle}"
    );

    // What it is not: a text, a pick, a side of an edge, a slide.
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "finish", "sheet": 0,
               "at": [30, 250], "text": "X"}),
    );
    assert!(error.contains("no text of its own"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "finish", "sheet": 0,
               "picks": [[85, 120]]}),
    );
    assert!(error.contains("no picks"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "finish", "sheet": 0,
               "at": [30, 250], "finish": {"stand": "left"}}),
    );
    assert!(error.contains("no edge"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "text": "X"}),
    );
    assert!(error.contains("no text of its own"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "slide": [0, 5]}),
    );
    assert!(
        error.contains("its finish, a place, a height and its colors only"),
        "{error}"
    );
    // A text note still takes no finish.
    let note = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "text", "sheet": 0,
               "at": [30, 30], "text": "ALL OVER"}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": note,
               "finish": {"text": "Ra 6.3"}}),
    );
    assert!(
        error.contains("a text, a place and a height only"),
        "{error}"
    );

    // Saved and read again: a note of the sheet with its finish and no
    // text; the export draws it.
    let drawing = reopened(&doc);
    let kept = &drawing["sheets"][0]["notes"][0];
    assert_eq!(kept["at"], json!([40.0, 245.0]), "{kept}");
    assert_eq!(kept["finish"]["rotation"], 90.0, "{kept}");
    assert!(kept.get("text").is_none(), "{kept}");
    assert!(exported(&mut doc, "finish-sheet").contains("Ra 6.3"));
    // Deleted like any annotation.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": id}),
    );
    assert!(
        !sheet(&doc)["annotations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == id)
    );
}
