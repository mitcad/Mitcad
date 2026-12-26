// SPDX-License-Identifier: MIT
//! Drawing annotations in colors of their own (mitcad#3188, GitHub #816):
//! two dimensions in different colors on one sheet; a color set and set
//! back to Auto for several annotations as one undo step; kept through
//! saving, opening and a change of the model or the view; drawn in it on
//! the sheet and in the SVG and the PDF, on layers in its color index in
//! the DXF and the DWG read back; Auto as the sheet was before.

use serde_json::{Value, json};

use mitcad_dwg::objects::{Color, Kind};
use mitcad_dxf::Geometry;
use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

pub(super) fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

pub(super) fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

pub(super) fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

pub(super) fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

pub(super) fn undo_depth(doc: &Document<MockKernel>) -> u64 {
    query(doc, json!({"query": "document"}))["undo_depth"]
        .as_u64()
        .unwrap()
}

/// The first sheet as the `drawing` query draws it.
fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

pub(super) fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// The color the sheet draws annotation `id`'s group in (`#rrggbb`), None
/// for the sheet's ink.
pub(super) fn drawn_color(doc: &Document<MockKernel>, id: u64) -> Option<String> {
    let groups = sheet(doc)["groups"].clone();
    let group = groups
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}"))
        .cloned()
        .unwrap_or_else(|| panic!("no group of annotation {id}"));
    group["color"].as_str().map(str::to_owned)
}

/// A fresh folder of a test's own beside the test program in the build
/// tree, not in the system's temporary folder.
pub(super) fn own_folder(name: &str) -> std::path::PathBuf {
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The drawing written to a file of this name in `dir`.
pub(super) fn export(doc: &mut Document<MockKernel>, dir: &std::path::Path, name: &str) -> String {
    let path = dir.join(name).to_string_lossy().into_owned();
    command(
        doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path}),
    );
    path
}

/// The edits of a multiple selection's Color, run as the application runs
/// them: one command each, merged into one undo step.
fn color_selection(doc: &mut Document<MockKernel>, ids: &[u64], color: Value) {
    let depth = undo_depth(doc);
    for id in ids {
        command(
            doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                   "color": color}),
        );
    }
    command(
        doc,
        json!({"cmd": "merge_undo", "depth": depth,
               "label": "Set the color of the selected annotations of Drawing1"}),
    );
}

/// A block 40 x 30 x 20 (F2.b0) with a circle of 5 mm radius on its top at
/// (20, 15); a drawing with its front view at 1:1 at [100, 120] (view 1)
/// and the top view above it (view 2); two linear dimensions between the
/// front's sides (1 and 2), a diameter (3) and a center mark (4) on the
/// circle. Returns the block's edges by name: the sides first, then the
/// circle.
pub(super) fn plate() -> (Document<MockKernel>, Vec<String>) {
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
        .collect();
    assert!(names.len() >= 3, "{names:?}");
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        for (name, x) in [(&names[0], 0.0), (&names[1], 40.0)] {
            curves.insert(
                name.clone(),
                CurveGeometry::Line {
                    start: [x, 0.0, 0.0],
                    end: [x, 0.0, 20.0],
                },
            );
        }
        curves.insert(
            names[2].clone(),
            CurveGeometry::Circle {
                center: [20.0, 15.0, 20.0],
                normal: [0.0, 0.0, 1.0],
                radius: 5.0,
                start: [25.0, 15.0, 20.0],
                end: [25.0, 15.0, 20.0],
            },
        );
    }
    // The circle on the top is drawn: its center mark is of what the view
    // shows (mitcad#1286).
    doc.kernel().drawn_curves.borrow_mut().push(
        (0..=32)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / 32.0;
                [20.0 + 5.0 * a.cos(), 15.0 + 5.0 * a.sin(), 20.0]
            })
            .collect(),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    );
    let pick = |edge: &str| json!({"body": "F2.b0", "edge": edge});
    for at in [[100, 100], [100, 90]] {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
                   "picks": [pick(&names[0]), pick(&names[1])], "at": at}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": "diameter",
               "picks": [pick(&names[2])]}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": "center_mark",
               "picks": [pick(&names[2])]}),
    );
    for id in 1..=4 {
        let a = annotation(&doc, id);
        assert_eq!(a["broken"], false, "{a}");
        assert!(a.get("color").is_none(), "Auto by default: {a}");
        assert_eq!(drawn_color(&doc, id), None);
    }
    (doc, names)
}

#[test]
fn two_dimensions_show_in_different_colors_and_keep_them() {
    let (mut doc, names) = plate();
    // The palette the panel lists: Auto's colors by name, `#rrggbb` and
    // their DXF color index.
    let colors = sheet(&doc)["annotation_colors"].clone();
    assert_eq!(colors.as_array().unwrap().len(), 7, "{colors}");
    assert_eq!(
        colors[0],
        json!({"color": "red", "rgb": "#ff0000", "index": 1})
    );
    assert_eq!(
        colors[4],
        json!({"color": "blue", "rgb": "#0000ff", "index": 5})
    );

    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "color": "red"}),
    );
    assert_eq!(undo_label(&doc), "Color dimension 1 of Drawing1");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 2,
               "color": "blue"}),
    );
    assert_eq!(annotation(&doc, 1)["color"], "red");
    assert_eq!(annotation(&doc, 2)["color"], "blue");
    assert_eq!(drawn_color(&doc, 1).as_deref(), Some("#ff0000"));
    assert_eq!(drawn_color(&doc, 2).as_deref(), Some("#0000ff"));
    // The others stay in the sheet's ink.
    assert_eq!(drawn_color(&doc, 3), None);
    assert_eq!(drawn_color(&doc, 4), None);
    assert_eq!(annotation(&doc, 1)["label"], "40");

    // Saved and opened again: the colors kept; a dimension in Auto writes
    // none.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let stored = &file["drawings"][0]["sheets"][0]["views"][0]["annotations"];
    assert_eq!(stored[0]["color"], "red", "{stored}");
    assert_eq!(stored[1]["color"], "blue", "{stored}");
    let diameter = &file["drawings"][0]["sheets"][0]["views"][1]["annotations"][0];
    assert!(diameter.get("color").is_none(), "{diameter}");
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(annotation(&loaded, 1)["color"], "red");
    assert_eq!(annotation(&loaded, 2)["color"], "blue");

    // The view moved and the model changed: the dimensions follow, in
    // their colors.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [10, 0]}),
    );
    doc.kernel().edge_curves.borrow_mut().insert(
        names[1].clone(),
        CurveGeometry::Line {
            start: [45.0, 0.0, 0.0],
            end: [45.0, 0.0, 20.0],
        },
    );
    assert_eq!(annotation(&doc, 1)["label"], "45");
    assert_eq!(drawn_color(&doc, 1).as_deref(), Some("#ff0000"));
    assert_eq!(drawn_color(&doc, 2).as_deref(), Some("#0000ff"));
    // Edited otherwise, it keeps its color.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "format": {"before": "2 x"}}),
    );
    assert_eq!(annotation(&doc, 1)["color"], "red");

    // Auto: the sheet's ink again, nothing written.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "color": null}),
    );
    assert_eq!(undo_label(&doc), "Color dimension 1 of Drawing1");
    assert!(annotation(&doc, 1).get("color").is_none());
    assert_eq!(drawn_color(&doc, 1), None);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(drawn_color(&doc, 1).as_deref(), Some("#ff0000"));
}

#[test]
fn a_multiple_selection_is_colored_and_reset_in_one_step() {
    let (mut doc, _) = plate();
    color_selection(&mut doc, &[1, 2, 3, 4], json!("green"));
    assert_eq!(
        undo_label(&doc),
        "Set the color of the selected annotations of Drawing1"
    );
    for id in 1..=4 {
        assert_eq!(annotation(&doc, id)["color"], "green", "{id}");
        assert_eq!(drawn_color(&doc, id).as_deref(), Some("#00ff00"), "{id}");
    }
    // One undo takes all of them back to Auto, one redo colors them again.
    command(&mut doc, json!({"cmd": "undo"}));
    for id in 1..=4 {
        assert!(annotation(&doc, id).get("color").is_none(), "{id}");
        assert_eq!(drawn_color(&doc, id), None, "{id}");
    }
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(drawn_color(&doc, 3).as_deref(), Some("#00ff00"));
    // Reset to Auto together: one step.
    color_selection(&mut doc, &[1, 2, 3, 4], Value::Null);
    for id in 1..=4 {
        assert_eq!(drawn_color(&doc, id), None, "{id}");
    }
    command(&mut doc, json!({"cmd": "undo"}));
    for id in 1..=4 {
        assert_eq!(drawn_color(&doc, id).as_deref(), Some("#00ff00"), "{id}");
    }

    // What takes no color is refused one, in words (a line drawn on the
    // sheet keeps its pen in the sheet's ink, mitcad#5680); an unknown
    // color too.
    let line = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "line", "sheet": 0,
               "points": [[20, 20], [60, 20]]}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1",
               "annotation": line["annotation"], "color": "red"}),
    );
    assert!(error.contains("has a color of its own"), "{error}");
    assert!(error.contains("keeps the sheet's ink"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1",
               "annotation": line["annotation"], "text_color": "auto"}),
    );
    assert!(error.contains("keeps the sheet's ink"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "color": "purple"}),
    );
    assert!(error.contains("purple"), "{error}");
}

#[test]
fn colored_annotations_are_exported_in_their_colors() {
    let (mut doc, _) = plate();
    let dir = own_folder("annotation-colors");
    // Before any color: the files as they were.
    let plain_svg = std::fs::read_to_string(export(&mut doc, &dir, "plain.svg")).unwrap();
    let plain_dxf = mitcad_dxf::read_file(export(&mut doc, &dir, "plain.dxf")).unwrap();
    assert!(!plain_svg.contains("#ff0000"));
    assert!(
        !plain_dxf
            .layers
            .iter()
            .any(|l| l.name.starts_with("DIMENSION_")),
        "{:?}",
        plain_dxf.layers
    );

    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "color": "red"}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 4,
               "color": "blue"}),
    );

    // SVG (and the print, which prints it): its lines, arrows and text red.
    let svg = std::fs::read_to_string(export(&mut doc, &dir, "sheet.svg")).unwrap();
    let start = svg.find(r#"id="A1">"#).expect("the dimension's group");
    let red = &svg[start..start + svg[start..].find("</g>").unwrap()];
    assert!(red.contains(r##"stroke="#ff0000""##), "{red}");
    assert!(red.contains(r##"fill="#ff0000" stroke="none""##), "{red}");
    assert!(red.contains(r##" fill="#ff0000">40</text>"##), "{red}");
    assert!(!red.contains("black"), "{red}");
    let start = svg
        .find(r#"id="A2">"#)
        .expect("the other dimension's group");
    let ink = &svg[start..start + svg[start..].find("</g>").unwrap()];
    assert!(ink.contains(r#"stroke="black""#), "{ink}");

    // PDF: the red ink set for its group, black again after it.
    let pdf = std::fs::read(export(&mut doc, &dir, "sheet.pdf")).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    let at = text.find("1 0 0 RG 1 0 0 rg").expect("the red ink");
    assert!(text[at..].contains("(40) Tj"), "its text after it");
    assert!(text[at..].contains("0 G 0 g"), "black again");
    assert!(text.contains("0 0 1 RG 0 0 1 rg"), "the blue center mark");

    // DXF read back: the red dimension's lines, arrow outlines and text on
    // layers of color index 1, by layer; the other dimension where it was.
    let dxf = mitcad_dxf::read_file(export(&mut doc, &dir, "sheet.dxf")).unwrap();
    for name in ["DIMENSION_RED_THIN", "DIMENSION_RED_TEXT"] {
        let layer = dxf.layer(name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(layer.color, 1, "{name}");
    }
    let blue: Vec<_> = dxf
        .layers
        .iter()
        .filter(|l| l.name.starts_with("CENTER_MARK_BLUE_"))
        .collect();
    assert!(!blue.is_empty(), "{:?}", dxf.layers);
    assert!(blue.iter().all(|l| l.color == 5), "{blue:?}");
    let on = |layer: &str| dxf.entities.iter().filter(|e| e.layer == layer).count();
    assert!(on("DIMENSION_RED_THIN") > 0);
    assert!(dxf.entities.iter().any(|e| e.layer == "DIMENSION_RED_TEXT"
        && matches!(&e.geometry, Geometry::Text(t) if t.content == "40")));
    // As many entities as before, the colored ones moved to their layers.
    assert_eq!(dxf.entities.len(), plain_dxf.entities.len());
    assert_eq!(
        on("TEXT") + on("DIMENSION_RED_TEXT"),
        plain_dxf
            .entities
            .iter()
            .filter(|e| e.layer == "TEXT")
            .count()
    );

    // DWG read back: the same layers in the same colors, the entities on
    // them by layer.
    let bytes = std::fs::read(export(&mut doc, &dir, "sheet.dwg")).unwrap();
    let file = mitcad_dwg::read(&bytes).unwrap();
    assert!(file.failed.is_empty(), "{:?}", file.failed);
    let back = mitcad_dwg::flat::drawing(&file);
    for name in ["DIMENSION_RED_THIN", "DIMENSION_RED_TEXT"] {
        assert_eq!(back.layer(name).map(|l| l.color), Some(1), "{name}");
    }
    let layers: std::collections::HashMap<u64, (String, Color)> = file
        .objects
        .values()
        .filter_map(|o| match &o.kind {
            Kind::Layer(l) => Some((o.handle, (l.name.clone(), l.color))),
            _ => None,
        })
        .collect();
    let mut red_entities = 0;
    for object in file.objects.values() {
        if let Kind::Entity(common, _) = &object.kind
            && let Some((name, color)) = common.layer.and_then(|h| layers.get(&h))
            && name.starts_with("DIMENSION_RED_")
        {
            red_entities += 1;
            assert_eq!(common.color, Color::ByLayer, "{name}");
            assert_eq!(*color, Color::Index(1), "{name}");
        }
    }
    assert!(red_entities > 0);

    // Back to Auto: the files as before.
    color_selection(&mut doc, &[1, 4], Value::Null);
    let svg = std::fs::read_to_string(export(&mut doc, &dir, "auto.svg")).unwrap();
    assert_eq!(svg, plain_svg);
    let dxf = mitcad_dxf::read_file(export(&mut doc, &dir, "auto.dxf")).unwrap();
    assert_eq!(dxf.layers, plain_dxf.layers);
    assert_eq!(dxf.entities, plain_dxf.entities);
    std::fs::remove_dir_all(&dir).ok();
}

/// A 20 x 20 x 20 block (F2.b0) with a counterbored 6.6 mm hole through it
/// at (10, 10) (F3); a drawing with the top view at 1:1 and on it a hole
/// callout on the hole (1), as hole_callout_export_tests makes it.
pub(super) fn called_out() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "hole",
              "placement": {"type": "face", "body": "F2.b0", "face": format!("F2:end({R})"),
                            "points": [[10, 10, 20]]},
              "diameter": 6.6, "extent": {"type": "through_all"},
              "kind": {"type": "counterbore", "diameter": 11, "depth": 6.8}}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    doc.kernel().surfaces.borrow_mut().insert(
        "F3:hole0.wall".to_owned(),
        SurfaceGeometry::Cylinder {
            origin: [10.0, 10.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: 3.3,
        },
    );
    let body: BodyUid = "F2.b0".parse().unwrap();
    let rim = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .find(|n| n.contains("F3:hole0.wall"))
        .expect("an edge of the hole's wall");
    doc.kernel().edge_curves.borrow_mut().insert(
        rim,
        CurveGeometry::Circle {
            center: [10.0, 10.0, 20.0],
            normal: [0.0, 0.0, 1.0],
            radius: 3.3,
            start: [13.3, 10.0, 20.0],
            end: [13.3, 10.0, 20.0],
        },
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "hole_callout",
               "picks": [{"body": "F2.b0", "face": "F3:hole0.wall"}], "at": [185, 185]}),
    );
    assert_eq!(annotation(&doc, 1)["broken"], false);
    doc
}

#[test]
fn a_hole_callout_is_colored_whole() {
    let mut doc = called_out();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "color": "magenta"}),
    );
    assert_eq!(undo_label(&doc), "Color hole callout 1 of Drawing1");
    assert_eq!(drawn_color(&doc, 1).as_deref(), Some("#ff00ff"));
    // Its leader, arrow and lines of text are in its group.
    let groups = sheet(&doc)["groups"].clone();
    let group = groups
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == "A1")
        .cloned()
        .unwrap();
    let items = group["items"].as_array().unwrap();
    assert!(items.iter().any(|i| i.get("fill").is_some()), "{group}");
    assert!(items.iter().any(|i| i.get("text").is_some()), "{group}");
    assert!(items.iter().any(|i| i.get("line").is_some()), "{group}");
    // The automatic center mark of the view stays in Auto.
    let marks: Vec<&Value> = groups
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "center-mark")
        .collect();
    assert!(marks.iter().all(|g| g.get("color").is_none()), "{marks:?}");

    let dir = own_folder("hole-callout-color");
    let dxf = mitcad_dxf::read_file(export(&mut doc, &dir, "sheet.dxf")).unwrap();
    let layer = dxf
        .layer("HOLE_CALLOUT_MAGENTA_TEXT")
        .expect("the callout's text layer");
    assert_eq!(layer.color, 6);
    assert!(
        dxf.entities
            .iter()
            .any(|e| e.layer == "HOLE_CALLOUT_MAGENTA_TEXT"
                && matches!(&e.geometry, Geometry::Text(t) if t.content.contains("THRU")))
    );
    assert!(
        dxf.entities
            .iter()
            .any(|e| e.layer == "HOLE_CALLOUT_MAGENTA_THIN")
    );
    assert!(
        !dxf.entities.iter().any(|e| e.layer == "TEXT"
            && matches!(&e.geometry, Geometry::Text(t) if t.content.contains("THRU"))),
        "no text of it left on TEXT"
    );
    std::fs::remove_dir_all(&dir).ok();
}

// --- Texts, symbols, balloons and tables, texts apart from lines ---------
// (mitcad#5680, GitHub #1773)

/// The edit of annotation `id`'s `field` (`color` or `text_color`) to
/// `value`, checked to be one undo step labelled `label`.
fn set(doc: &mut Document<MockKernel>, id: u64, field: &str, value: Value, label: &str) {
    let depth = undo_depth(doc);
    let mut edit = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id});
    edit[field] = value;
    command(doc, edit);
    assert_eq!(undo_depth(doc), depth + 1, "{id} {field}: one step");
    assert_eq!(undo_label(doc), label, "{id} {field}");
}

/// The group annotation `id` is drawn in.
pub(super) fn group_of(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}"))
        .cloned()
        .unwrap_or_else(|| panic!("no group of annotation {id}"))
}

/// The ink annotation `id`'s texts are drawn in apart from its lines
/// (`#rrggbb`), None while they are in its color.
pub(super) fn drawn_text_color(doc: &Document<MockKernel>, id: u64) -> Option<String> {
    group_of(doc, id)["text_color"].as_str().map(str::to_owned)
}

/// Annotation `id` set to red and back to Auto from its panel, each one
/// undo step labelled `Color <what> <id> of Drawing1`; undo and redo
/// between; its texts in its color throughout (Same as Color).
fn colored_and_back(doc: &mut Document<MockKernel>, id: u64, what: &str) {
    let entry = annotation(doc, id);
    assert_eq!(entry["broken"], false, "{entry}");
    assert_eq!(entry["takes_color"], true, "{entry}");
    assert!(entry.get("color").is_none(), "Auto by default: {entry}");
    assert_eq!(drawn_color(doc, id), None, "{what}");
    let label = format!("Color {what} {id} of Drawing1");
    set(doc, id, "color", json!("red"), &label);
    assert_eq!(annotation(doc, id)["color"], "red", "{what}");
    assert_eq!(drawn_color(doc, id).as_deref(), Some("#ff0000"), "{what}");
    assert_eq!(drawn_text_color(doc, id), None, "{what}: Same as Color");
    set(doc, id, "color", Value::Null, &label);
    assert!(annotation(doc, id).get("color").is_none(), "{what}");
    assert_eq!(drawn_color(doc, id), None, "{what}");
    command(doc, json!({"cmd": "undo"}));
    assert_eq!(drawn_color(doc, id).as_deref(), Some("#ff0000"), "{what}");
    command(doc, json!({"cmd": "redo"}));
    assert_eq!(drawn_color(doc, id), None, "{what}");
}

/// The id an add answered.
pub(super) fn added(answer: &Value) -> u64 {
    answer["annotation"].as_u64().unwrap()
}

/// The plate with a leader note on its front view's left side (5).
fn noted() -> (Document<MockKernel>, Vec<String>) {
    let (mut doc, names) = plate();
    let note = added(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "note",
               "picks": [{"body": "F2.b0", "edge": names[0]}], "text": "DEBURR"}),
    ));
    assert_eq!(note, 5);
    (doc, names)
}

#[test]
fn notes_symbols_and_what_is_placed_on_the_sheet_take_a_color() {
    let (mut doc, names) = noted();
    let pick = |edge: &str| json!({"body": "F2.b0", "edge": edge});
    let add = |doc: &mut Document<MockKernel>, what: Value| -> u64 {
        let mut c = json!({"cmd": "add_drawing_annotation", "drawing": "D1"});
        for (key, value) in what.as_object().unwrap() {
            c[key] = value.clone();
        }
        added(&command(doc, c))
    };
    let datum = add(
        &mut doc,
        json!({"view": 1, "type": "datum", "picks": [pick(&names[1])]}),
    );
    let frame = add(
        &mut doc,
        json!({"view": 1, "type": "frame", "picks": [pick(&names[1])],
               "frame": {"characteristic": "perpendicularity", "value": 0.05, "datums": ["A"]}}),
    );
    let finish = add(
        &mut doc,
        json!({"view": 1, "type": "finish", "picks": [pick(&names[0])],
               "finish": {"process": "removal", "text": "Ra 1.6"}}),
    );
    let weld = add(
        &mut doc,
        json!({"view": 1, "type": "weld", "picks": [pick(&names[1])], "at": [160, 100],
               "weld": {"arrow_side": {"symbol": "v", "size": 10}}}),
    );
    let edge_break = add(
        &mut doc,
        json!({"view": 1, "type": "edge_break", "at": [80, 150],
               "picks": [{"body": "F2.b0", "edge": names[0], "point": "start"}],
               "edge_break": {"deviation": "either", "upper": 0.05, "lower": -0.05}}),
    );
    let text = add(
        &mut doc,
        json!({"sheet": 0, "type": "text", "at": [20, 30], "text": "Break sharp edges"}),
    );
    let sheet_finish = add(
        &mut doc,
        json!({"sheet": 0, "type": "finish", "at": [30, 250],
               "finish": {"process": "removal", "text": "Ra 6.3"}}),
    );
    let table = add(
        &mut doc,
        json!({"sheet": 0, "type": "custom_table", "at": [250, 100]}),
    );
    for (id, what) in [
        (5, "note"),
        (datum, "datum label"),
        (frame, "feature control frame"),
        (finish, "surface finish symbol"),
        (weld, "weld symbol"),
        (edge_break, "edge break symbol"),
        // On the sheet: a text is a note, a custom table a table.
        (text, "note"),
        (sheet_finish, "surface finish symbol"),
        (table, "table"),
    ] {
        colored_and_back(&mut doc, id, what);
        assert_eq!(annotation(&doc, id)["takes_text_color"], true, "{what}");
    }
    // A center mark writes no text: Color, no Text Color, refused in words.
    let mark = annotation(&doc, 4);
    assert_eq!(mark["takes_color"], true);
    assert_eq!(mark["takes_text_color"], false);
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 4,
               "text_color": "auto"}),
    );
    assert!(error.contains("no text color"), "{error}");

    // All of them red with blue texts, saved and opened again.
    let ids = [
        5,
        datum,
        frame,
        finish,
        weld,
        edge_break,
        text,
        sheet_finish,
        table,
    ];
    for id in ids {
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                   "color": "red", "text_color": "blue"}),
        );
        assert_eq!(drawn_color(&doc, id).as_deref(), Some("#ff0000"), "{id}");
        assert_eq!(
            drawn_text_color(&doc, id).as_deref(),
            Some("#0000ff"),
            "{id}"
        );
    }
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let notes = file["drawings"][0]["sheets"][0]["notes"]
        .as_array()
        .unwrap();
    for id in [text, sheet_finish, table] {
        let note = notes.iter().find(|n| n["id"] == id).unwrap();
        assert_eq!(note["color"], "red", "{note}");
        assert_eq!(note["text_color"], "blue", "{note}");
    }
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    for id in ids {
        assert_eq!(annotation(&loaded, id)["color"], "red", "{id}");
        assert_eq!(annotation(&loaded, id)["text_color"], "blue", "{id}");
    }
    // A text on the sheet edited otherwise keeps its colors.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": text,
               "text": "Break all sharp edges"}),
    );
    assert_eq!(drawn_color(&doc, text).as_deref(), Some("#ff0000"));
    assert_eq!(drawn_text_color(&doc, text).as_deref(), Some("#0000ff"));
}

#[test]
fn a_dimension_and_a_note_have_red_lines_and_a_black_text() {
    let (mut doc, _) = noted();
    let dir = own_folder("annotation-text-colors");
    for (id, what) in [(1, "dimension"), (5, "note")] {
        let label = format!("Color {what} {id} of Drawing1");
        set(&mut doc, id, "color", json!("red"), &label);
    }
    // Red throughout (Same as Color): the files as mitcad#3188 wrote them.
    let same_svg = std::fs::read_to_string(export(&mut doc, &dir, "same.svg")).unwrap();
    let same_dxf = mitcad_dxf::read_file(export(&mut doc, &dir, "same.dxf")).unwrap();
    assert!(same_dxf.layer("DIMENSION_RED_TEXT").is_some());
    assert!(same_dxf.layer("NOTE_RED_TEXT").is_some());

    // Text Color Auto: the commenter's red lines and arrows, black texts.
    for (id, what) in [(1, "dimension"), (5, "note")] {
        let label = format!("Color {what} {id} of Drawing1");
        set(&mut doc, id, "text_color", json!("auto"), &label);
        assert_eq!(annotation(&doc, id)["text_color"], "auto");
        assert_eq!(drawn_color(&doc, id).as_deref(), Some("#ff0000"));
        assert_eq!(drawn_text_color(&doc, id).as_deref(), Some("#000000"));
    }
    // SVG: the lines and arrows red, the texts without a paint (black).
    let svg = std::fs::read_to_string(export(&mut doc, &dir, "sheet.svg")).unwrap();
    for (id, text) in [("A1", ">40</text>"), ("A5", ">DEBURR</text>")] {
        let start = svg.find(&format!(r#"id="{id}">"#)).expect("its group");
        let group = &svg[start..start + svg[start..].find("</g>").unwrap()];
        assert!(group.contains(r##"stroke="#ff0000""##), "{group}");
        assert!(
            group.contains(r##"fill="#ff0000" stroke="none""##),
            "{group}"
        );
        let line = group.lines().find(|l| l.contains(text)).expect("its text");
        assert!(!line.contains("fill="), "{line}");
    }
    // PDF: each text in black in a state of its own inside the red.
    let pdf = std::fs::read(export(&mut doc, &dir, "sheet.pdf")).unwrap();
    let pdf = String::from_utf8_lossy(&pdf);
    let red = pdf.find("1 0 0 RG 1 0 0 rg").expect("the red ink");
    for text in ["(40) Tj", "(DEBURR) Tj"] {
        let at = pdf[red..].find(text).expect(text) + red;
        let state = pdf[..at].rfind("q 0 G 0 g BT").expect("its black");
        assert!(state > red, "{text}");
    }
    // DXF read back: the lines on the red layers, the texts on TEXT.
    let dxf = mitcad_dxf::read_file(export(&mut doc, &dir, "sheet.dxf")).unwrap();
    assert_eq!(dxf.layer("DIMENSION_RED_THIN").map(|l| l.color), Some(1));
    assert_eq!(dxf.layer("NOTE_RED_THIN").map(|l| l.color), Some(1));
    assert!(dxf.layer("DIMENSION_RED_TEXT").is_none());
    assert!(dxf.layer("NOTE_RED_TEXT").is_none());
    for text in ["40", "DEBURR"] {
        assert!(
            dxf.entities.iter().any(|e| e.layer == "TEXT"
                && matches!(&e.geometry, Geometry::Text(t) if t.content == text)),
            "{text} on TEXT"
        );
    }
    assert_eq!(dxf.entities.len(), same_dxf.entities.len());
    // DWG read back: the same layers.
    let bytes = std::fs::read(export(&mut doc, &dir, "sheet.dwg")).unwrap();
    let file = mitcad_dwg::read(&bytes).unwrap();
    assert!(file.failed.is_empty(), "{:?}", file.failed);
    let back = mitcad_dwg::flat::drawing(&file);
    assert_eq!(back.layer("NOTE_RED_THIN").map(|l| l.color), Some(1));
    assert!(back.layer("NOTE_RED_TEXT").is_none());

    // A text in another color than its lines: green on red.
    set(
        &mut doc,
        5,
        "text_color",
        json!("green"),
        "Color note 5 of Drawing1",
    );
    assert_eq!(drawn_text_color(&doc, 5).as_deref(), Some("#00ff00"));
    let dxf = mitcad_dxf::read_file(export(&mut doc, &dir, "green.dxf")).unwrap();
    assert_eq!(dxf.layer("NOTE_GREEN_TEXT").map(|l| l.color), Some(3));
    assert!(dxf.entities.iter().any(|e| e.layer == "NOTE_GREEN_TEXT"
        && matches!(&e.geometry, Geometry::Text(t) if t.content == "DEBURR")));
    let svg = std::fs::read_to_string(export(&mut doc, &dir, "green.svg")).unwrap();
    assert!(svg.contains(r##" fill="#00ff00">DEBURR</text>"##));

    // Several selected: Same as Color for both as one step; one undo.
    let depth = undo_depth(&doc);
    for id in [1, 5] {
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                   "text_color": null}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "merge_undo", "depth": depth,
               "label": "Set the text color of the selected annotations of Drawing1"}),
    );
    assert_eq!(undo_depth(&doc), depth + 1);
    for id in [1, 5] {
        assert!(annotation(&doc, id).get("text_color").is_none(), "{id}");
        assert_eq!(drawn_text_color(&doc, id), None, "{id}");
    }
    // Same as Color writes the files as before the text color.
    let svg = std::fs::read_to_string(export(&mut doc, &dir, "again.svg")).unwrap();
    assert_eq!(svg, same_svg);
    let dxf = mitcad_dxf::read_file(export(&mut doc, &dir, "again.dxf")).unwrap();
    assert_eq!(dxf.layers, same_dxf.layers);
    assert_eq!(dxf.entities, same_dxf.entities);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(drawn_text_color(&doc, 1).as_deref(), Some("#000000"));
    assert_eq!(drawn_text_color(&doc, 5).as_deref(), Some("#00ff00"));
    std::fs::remove_dir_all(&dir).ok();
}

/// A component Block of one block 12 x 8 x 5, placed once, seen from the
/// top at 1:1 on D1 with a parts list (1) and a balloon on the block (2).
pub(super) fn ballooned() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let occurrence = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Block"}),
    )["occurrence"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 12, "height": 8},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let body: BodyUid = "F2.b0".parse().unwrap();
    let edge = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .find_map(|e| e.name)
        .unwrap();
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    let list = added(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [330, 280]}),
    ));
    let balloon = added(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "balloon",
               "picks": [{"body": "F2.b0", "occurrence": occurrence, "edge": edge}]}),
    ));
    assert_eq!((list, balloon), (1, 2));
    doc
}

/// A table's grid blue and its cells' texts green, in the query's group
/// and on the DXF's layers of its category; then both set back.
fn table_in_two_colors(doc: &mut Document<MockKernel>, id: u64, what: &str, category: &str) {
    let label = format!("Color {what} {id} of Drawing1");
    set(doc, id, "color", json!("blue"), &label);
    set(doc, id, "text_color", json!("green"), &label);
    assert_eq!(drawn_color(doc, id).as_deref(), Some("#0000ff"), "{what}");
    assert_eq!(
        drawn_text_color(doc, id).as_deref(),
        Some("#00ff00"),
        "{what}"
    );
    let dir = own_folder(&format!("table-colors-{id}-{category}"));
    let dxf = mitcad_dxf::read_file(export(doc, &dir, "sheet.dxf")).unwrap();
    let green = format!("{category}_GREEN_TEXT");
    assert_eq!(dxf.layer(&green).map(|l| l.color), Some(3), "{what}");
    assert!(
        dxf.entities.iter().any(|e| e.layer == green),
        "{what}: its texts"
    );
    let blue = format!("{category}_BLUE_");
    assert!(
        dxf.entities.iter().any(|e| e.layer.starts_with(&blue)),
        "{what}: its grid, {:?}",
        dxf.layers
    );
    std::fs::remove_dir_all(&dir).ok();
    set(doc, id, "text_color", Value::Null, &label);
    set(doc, id, "color", Value::Null, &label);
    assert_eq!(drawn_color(doc, id), None, "{what}");
    assert_eq!(drawn_text_color(doc, id), None, "{what}");
}

#[test]
fn a_balloon_and_each_table_kind_take_a_color_and_their_texts_one() {
    // A parts list and a balloon.
    let mut doc = ballooned();
    colored_and_back(&mut doc, 1, "parts list");
    colored_and_back(&mut doc, 2, "balloon");
    table_in_two_colors(&mut doc, 1, "parts list", "PARTS_LIST");
    // A balloon's circle, leader and number in its color, its number
    // apart with a Text Color.
    set(
        &mut doc,
        2,
        "color",
        json!("red"),
        "Color balloon 2 of Drawing1",
    );
    set(
        &mut doc,
        2,
        "text_color",
        json!("auto"),
        "Color balloon 2 of Drawing1",
    );
    let group = group_of(&doc, 2);
    assert_eq!(group["color"], "#ff0000", "{group}");
    assert_eq!(group["text_color"], "#000000", "{group}");
    let items = group["items"].as_array().unwrap();
    assert!(items.iter().any(|i| i.get("text").is_some()), "{group}");
    assert!(
        items
            .iter()
            .any(|i| i.get("arc").is_some() || i.get("polyline").is_some()),
        "its circle: {group}"
    );

    // A hole table.
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_holes.set(Some(6.6));
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "add_drawing", "size": "A3"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
             "at": [100, 150], "scale": "1:1"},
        ]),
    );
    let table = added(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "hole_table",
               "at": [200, 220]}),
    ));
    colored_and_back(&mut doc, table, "hole table");
    table_in_two_colors(&mut doc, table, "hole table", "HOLE_TABLE");

    // A bend table.
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
              "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
              "bend_relief": {"type": "round", "width": 1, "depth": 3},
              "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 40, "height": 20},
            {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
              "profiles": [{"sketch": "F2", "region": R}]}},
            {"cmd": "add_drawing", "size": "A3"},
        ]),
    );
    let view = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "subject": {"type": "flat_pattern", "body": "F3.b0"}, "at": [150, 150],
               "scale": "1:1"}),
    )["view"]
        .clone();
    let table = added(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": view,
               "type": "bend_table", "at": [100, 120]}),
    ));
    colored_and_back(&mut doc, table, "bend table");
    table_in_two_colors(&mut doc, table, "bend table", "BEND_TABLE");
}
