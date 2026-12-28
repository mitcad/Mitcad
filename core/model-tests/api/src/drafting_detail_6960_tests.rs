// SPDX-License-Identifier: MIT
//! A detail view of a model space view (mitcad#6960): `add_drawing_view`'s
//! `detail` on a view made by `drafting_add_viewport` shows the model space
//! in its circle at twice the view's scale, with its letter, label and
//! circle; it follows the model space, the layers its parent freezes, the
//! parent's window and turn and the drafting's unit; it is cut to the circle in SVG,
//! PDF, DXF and DWG files, in a layout as a `VIEWPORT` a `CIRCLE` clips; the
//! other views of a model space view are refused in words, and nothing is
//! added.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::dxf::{WriteOptions, read_file};
use mitcad_model::drafting::entity::EntityKind;
use mitcad_model::drafting::{Drafting, Entity};
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

const REFUSED: &str = "A view of the drafting cannot be the parent of this view: use Plot to \
                       Sheet for another area or scale.";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(error) => error.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn id(v: &Value) -> u32 {
    u32::try_from(v["view"].as_u64().unwrap_or_else(|| panic!("{v}"))).unwrap()
}

fn numbers(v: &Value) -> Vec<f64> {
    match v {
        Value::Array(items) => items.iter().flat_map(numbers).collect(),
        other => vec![other.as_f64().unwrap_or_else(|| panic!("{other}"))],
    }
}

fn close(got: &Value, want: &[f64]) -> bool {
    let got = numbers(got);
    got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6)
}

/// D1 with one A3 sheet, a rectangle 200 by 100 in its model space and a
/// circle on the layer Holes about its upper right corner; a model space
/// view of it at 1:2 about (100, 200), so that the corner lies at (150,
/// 225); and a detail of that corner, 10 mm round on the sheet, at (300,
/// 150). The view's and the detail's ids.
fn detailed() -> (Document<MockKernel>, u32, u32) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Holes"}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [200, 0]},
            {"type": "LINE", "start": [200, 0], "end": [200, 100]},
            {"type": "LINE", "start": [200, 100], "end": [0, 100]},
            {"type": "LINE", "start": [0, 100], "end": [0, 0]},
            {"type": "CIRCLE", "layer": "Holes", "center": [200, 100], "radius": 5}
        ]}),
    );
    let parent = id(&command(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [200, 100]], "place": [100, 200], "scale": 0.5}),
    ));
    let detail = id(&command(&mut doc, detail_of(parent)));
    (doc, parent, detail)
}

fn detail_of(parent: u32) -> Value {
    json!({"cmd": "add_drawing_view", "drawing": "D1", "sheet": 0, "type": "detail",
           "parent": parent, "center": [150, 225], "radius": 10, "at": [300, 150]})
}

/// A view as the `drawing` query gives it.
fn view(doc: &Document<MockKernel>, view: u32) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == view)
        .unwrap_or_else(|| panic!("no view {view}"))
        .clone()
}

/// What `drafting_view` draws of a view.
fn drawn(doc: &Document<MockKernel>, view: u32) -> Value {
    query(
        doc,
        json!({"query": "drafting_view", "drawing": "D1", "sheet": 0, "view": view, "pixel": 0.05}),
    )
}

/// How many lines and circles a `drafting_view` answer draws: each is one
/// polyline of its pen. (A tile's `entities` counts those on a frozen layer
/// too, which are not drawn.)
fn strokes(answer: &Value) -> usize {
    answer["tiles"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .flat_map(|t| t["groups"].as_array().unwrap())
        .filter_map(|g| g["lines"].as_array())
        .map(Vec::len)
        .sum()
}

#[test]
fn a_detail_of_a_model_space_view_has_its_circle_letter_label_and_scale() {
    let (mut doc, parent, detail) = detailed();
    let shown = view(&doc, detail);
    assert_eq!(shown["type"], "detail", "{shown}");
    assert_eq!(shown["parent"], parent);
    assert_eq!(shown["letter"], "A");
    assert_eq!(shown["label"], "DETAIL A (1:1)");
    assert_eq!(shown["scale"], 1.0);
    assert_eq!(shown["model_space"], true);
    assert_eq!(shown["center_marks"], false);
    assert!(
        close(&shown["circle"]["center"], &[150.0, 225.0]),
        "{shown}"
    );
    assert!(close(&shown["circle"]["radius"], &[10.0]), "{shown}");
    // Its box is its circle's, so that it is picked and labelled there.
    assert!(
        close(&shown["box"], &[280.0, 130.0, 320.0, 170.0]),
        "{shown}"
    );

    // The model space in its circle: 20 of it round the corner.
    let answer = drawn(&doc, detail);
    let viewport = &answer["viewport"];
    assert!(
        close(&viewport["window"], &[180.0, 80.0, 220.0, 120.0]),
        "{viewport}"
    );
    assert!(
        close(&viewport["circle"]["center"], &[200.0, 100.0]),
        "{viewport}"
    );
    assert!(close(&viewport["circle"]["radius"], &[20.0]), "{viewport}");
    assert!(close(&viewport["place"], &[300.0, 150.0]), "{viewport}");
    assert_eq!(viewport["scale"], 1.0);
    assert!(drawn(&doc, parent)["viewport"].get("circle").is_none());

    // A scale of its own, another letter, moved, and a detail of the detail.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": detail,
               "scale": 5, "letter": "K", "move": [10, 0]}),
    );
    assert_eq!(view(&doc, detail)["label"], "DETAIL K (5:1)");
    assert!(close(
        &drawn(&doc, detail)["viewport"]["place"],
        &[310.0, 150.0]
    ));
    let second = id(&command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "sheet": 0, "type": "detail",
               "parent": detail, "center": [310, 150], "radius": 25, "at": [100, 60]}),
    ));
    assert!(close(
        &drawn(&doc, second)["viewport"]["window"],
        &[195.0, 95.0, 205.0, 105.0]
    ));
    assert_eq!(view(&doc, second)["scale"], 10.0);

    // Saved and opened again as it was; its parent deleted, it goes too.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(view(&loaded, detail), view(&doc, detail));
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": parent}),
    );
    assert!(doc.find_drawing("D1").unwrap().sheets[0].views.is_empty());
}

#[test]
fn a_detail_follows_the_model_space_and_its_parents_layers() {
    let (mut doc, parent, detail) = detailed();
    // Two sides of the rectangle and the circle on Holes.
    assert_eq!(strokes(&drawn(&doc, detail)), 3);
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "CIRCLE", "center": [200, 100], "radius": 12}
        ]}),
    );
    assert_eq!(strokes(&drawn(&doc, detail)), 4);
    command(
        &mut doc,
        json!({"cmd": "drafting_viewport_layers", "drawing": "D1", "view": parent,
               "freeze": ["Holes"]}),
    );
    // The circle on Holes is drawn no more.
    assert_eq!(strokes(&drawn(&doc, detail)), 3);
    // It freezes none of its own.
    refusal(
        &mut doc,
        json!({"cmd": "drafting_viewport_layers", "drawing": "D1", "view": detail,
               "freeze": ["Holes"]}),
    );
}

#[test]
fn a_detail_stays_on_what_it_enlarges_when_its_parent_or_the_unit_changes() {
    let (mut doc, parent, detail) = detailed();
    let window = [180.0, 80.0, 220.0, 120.0];
    let edit = |doc: &mut Document<MockKernel>, fields: Value, circle: [f64; 2]| {
        let mut c = json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": parent});
        for (key, value) in fields.as_object().unwrap() {
            c[key] = value.clone();
        }
        command(doc, c);
        assert!(
            close(&drawn(doc, detail)["viewport"]["window"], &window),
            "{fields}"
        );
        let shown = view(doc, detail);
        assert!(
            close(&shown["circle"]["center"], &circle),
            "{fields}: {shown}"
        );
        command(doc, json!({"cmd": "undo"}));
        assert!(close(
            &view(doc, detail)["circle"]["center"],
            &[150.0, 225.0]
        ));
    };
    // Panned, the corner goes the other way on the sheet, the circle with it.
    edit(&mut doc, json!({"pan": [20, 0]}), [140.0, 225.0]);
    // Resized by a handle: the model stays where it is on the sheet.
    edit(
        &mut doc,
        json!({"frame": [[80, 175], [160, 235]]}),
        [150.0, 225.0],
    );
    // Another scale, and zoomed inside.
    edit(&mut doc, json!({"scale": 1}), [200.0, 250.0]);
    edit(&mut doc, json!({"zoom": 2}), [200.0, 250.0]);

    // The drafting in inches: the same corner, 25.4 times larger.
    command(
        &mut doc,
        json!({"cmd": "drafting_units", "drawing": "D1", "unit": "inches"}),
    );
    assert!(close(&drawn(&doc, detail)["viewport"]["window"], &window));
}

#[test]
fn the_other_views_of_a_model_space_view_are_refused_and_add_nothing() {
    let (mut doc, parent, detail) = detailed();
    let before = doc.to_json();
    for from in [parent, detail] {
        for fields in [
            json!({"type": "projected", "side": "right", "at": [250, 200]}),
            json!({"type": "section", "line": [[60, 200], [140, 200]], "at": [250, 200]}),
            json!({"type": "auxiliary", "at": [250, 200]}),
        ] {
            let mut c = fields.clone();
            c["cmd"] = json!("add_drawing_view");
            c["drawing"] = json!("D1");
            c["sheet"] = json!(0);
            c["parent"] = json!(from);
            let said = refusal(&mut doc, c);
            assert!(said.contains(REFUSED), "{fields}: {said}");
        }
    }
    assert_eq!(doc.to_json(), before);

    // A design file with such a view is refused as before.
    let mut file: Value = serde_json::from_str(&before).unwrap();
    let broken = with_projected(&mut file, parent);
    assert!(broken, "the file has the sheet's views");
    let error = Document::from_json(&file.to_string(), MockKernel::default())
        .err()
        .expect("refused")
        .to_string();
    assert!(error.contains(REFUSED), "{error}");
}

/// The first detail view of a saved design made a projected view of
/// `parent`; whether there was one.
fn with_projected(value: &mut Value, parent: u32) -> bool {
    if value["kind"]["type"] == "detail" {
        value["kind"] = json!({"type": "projected", "parent": parent, "side": "right"});
        return true;
    }
    match value {
        Value::Array(items) => items.iter_mut().any(|v| with_projected(v, parent)),
        Value::Object(fields) => fields.values_mut().any(|v| with_projected(v, parent)),
        _ => false,
    }
}

fn export(doc: &mut Document<MockKernel>, dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    command(
        doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    path
}

#[test]
fn svg_and_pdf_files_cut_the_detail_to_its_circle() {
    let (mut doc, _, _) = detailed();
    let dir = unique_temp_dir("drafting-detail-6960-print");
    let path = export(&mut doc, &dir, "sheet.svg");
    let svg = std::fs::read_to_string(path).unwrap();
    // About (300, 150) of a sheet 297 high, y down.
    assert!(
        svg.contains(r#"<circle cx="300" cy="147" r="20"/></clipPath>"#),
        "{svg}"
    );
    assert!(svg.contains("DETAIL A (1:1)"), "{svg}");

    let path = export(&mut doc, &dir, "sheet.pdf");
    let bytes = std::fs::read(path).unwrap();
    let pdf = String::from_utf8_lossy(&bytes);
    // A path from (320, 150) round to itself, then the clip.
    let clip = pdf
        .split("\nq\n")
        .find(|part| part.starts_with("320 150 m\n"))
        .expect("the detail's circle");
    let lines: Vec<&str> = clip.lines().take(6).collect();
    assert!(lines[1..5].iter().all(|l| l.ends_with(" c")), "{lines:?}");
    assert_eq!(lines[5], "W n", "{lines:?}");
}

/// The entities of a file's first layout.
fn layout(d: &Drafting, key: &str) -> Vec<Entity> {
    d.papers[key].iter().map(|e| (**e).clone()).collect()
}

/// A layout with the detail as `drafting_export_dxf` writes it: its
/// `VIEWPORT` clipped by a `CIRCLE` on Defpoints, the circle and its letter
/// on the parent, and the label.
fn has_the_detail(d: &Drafting, key: &str, what: &str) {
    let all = layout(d, key);
    let layer = |e: &Entity| {
        d.tables
            .layers
            .get(e.common.layer)
            .map_or_else(String::new, |l| l.name.clone())
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let at = |p: [f64; 2], q: [f64; 2]| near(p[0], q[0]) && near(p[1], q[1]);
    let clipped: Vec<_> = all
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Viewport(vp) if vp.clip.is_some_and(|h| !h.is_none()) => Some((e, vp)),
            _ => None,
        })
        .collect();
    assert_eq!(clipped.len(), 1, "{what}");
    let (entity, vp) = clipped[0];
    assert!(at(vp.center, [300.0, 150.0]), "{what}: {vp:?}");
    assert!(
        near(vp.width, 40.0) && near(vp.height, 40.0),
        "{what}: {vp:?}"
    );
    assert!(at(vp.view_center, [200.0, 100.0]), "{what}: {vp:?}");
    assert!(near(vp.view_height, 40.0), "{what}: {vp:?}");
    assert_ne!(vp.flags & 0x1_0000, 0, "{what}: {vp:?}");
    assert_eq!(layer(entity), "Defpoints", "{what}");
    let circles: Vec<_> = all
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Circle(c) => Some((e, c)),
            _ => None,
        })
        .collect();
    let (boundary, c) = circles
        .iter()
        .find(|(e, _)| Some(e.handle) == vp.clip)
        .unwrap_or_else(|| panic!("{what}: no boundary in {circles:?}"));
    assert!(
        at(c.center, [300.0, 150.0]) && near(c.radius, 20.0),
        "{what}: {c:?}"
    );
    assert_eq!(layer(boundary), "Defpoints", "{what}");
    assert!(
        circles
            .iter()
            .any(|(e, c)| at(c.center, [150.0, 225.0]) && near(c.radius, 10.0) && layer(e) == "0"),
        "{what}: {circles:?}"
    );
    for text in ["A", "DETAIL A (1:1)"] {
        assert!(
            all.iter()
                .any(|e| matches!(&e.kind, EntityKind::Text(t) if t.text == text)),
            "{what}: {text}"
        );
    }
    // The parent's own frame, not clipped.
    assert!(
        all.iter()
            .any(|e| matches!(&e.kind, EntityKind::Viewport(vp) if vp.clip.is_none_or(|h| h.is_none()) && at(vp.center, [100.0, 200.0]))),
        "{what}"
    );
}

#[test]
fn dxf_and_dwg_layouts_clip_the_details_viewport_to_a_circle() {
    let (mut doc, parent, detail) = detailed();
    let before = doc.to_json();
    let dir = unique_temp_dir("drafting-detail-6960-layouts");
    let path = dir.join("layouts.dxf");
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    // The drawing itself keeps its layers and its paper space.
    assert_eq!(doc.to_json(), before);
    let back = read_file(&path).unwrap();
    assert!(back.defects.is_empty(), "{:?}", back.defects);
    let key = back.layouts[0].key.clone();
    has_the_detail(&back.drafting, &key, "DXF");

    // The same as a DWG drawing.
    let written = mitcad_model::drafting::dwg::write_file(
        &back.drafting,
        &WriteOptions::default(),
        None,
        dir.join("layouts.dwg"),
    )
    .unwrap();
    assert!(
        !written.left_out.contains_key("VIEWPORT"),
        "{:?}",
        written.left_out
    );
    let read = mitcad_model::drafting::dwg::read_file(dir.join("layouts.dwg")).unwrap();
    let key = read.dxf.layouts[0].key.clone();
    has_the_detail(&read.dxf.drafting, &key, "DWG");

    // The parent hidden: no circle nor letter on it, the detail still there.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": parent, "hidden": true}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    let back = read_file(&path).unwrap();
    let all = layout(&back.drafting, &back.layouts[0].key);
    let count = |of: fn(&EntityKind) -> bool| all.iter().filter(|e| of(&e.kind)).count();
    assert_eq!(count(|k| matches!(k, EntityKind::Circle(_))), 1);
    assert_eq!(count(|k| matches!(k, EntityKind::Text(_))), 1);

    // The detail deleted: no clipped viewport and no Defpoints.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": detail}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    let back = read_file(&path).unwrap();
    assert!(back.drafting.tables.layers.by_name("Defpoints").is_none());
}

/// Every line of a file, wherever it is drawn.
fn lines(d: &Drafting) -> Vec<[[f64; 2]; 2]> {
    d.model
        .iter()
        .chain(d.papers.values().flat_map(|p| p.iter()))
        .filter_map(|e| match &e.kind {
            EntityKind::Line(l) => Some([l.start, l.end]),
            _ => None,
        })
        .collect()
}

#[test]
fn a_sheet_exported_as_line_work_cuts_the_detail_to_its_circle() {
    let (mut doc, _, _) = detailed();
    let dir = unique_temp_dir("drafting-detail-6960-lines");
    let dxf = read_file(export(&mut doc, &dir, "sheet.dxf")).unwrap();
    let dwg = mitcad_model::drafting::dwg::read_file(export(&mut doc, &dir, "sheet.dwg")).unwrap();
    for (what, all) in [
        ("DXF", lines(&dxf.drafting)),
        ("DWG", lines(&dwg.dxf.drafting)),
    ] {
        let from = |p: [f64; 2]| (p[0] - 300.0).hypot(p[1] - 150.0);
        // The corner's two sides from the middle out to the circle.
        let sides: Vec<_> = all
            .iter()
            .filter(|l| from(l[0]).min(from(l[1])) < 1e-6)
            .collect();
        assert_eq!(sides.len(), 2, "{what}: {all:?}");
        for l in sides {
            assert!(
                (from(l[0]).max(from(l[1])) - 20.0).abs() < 1e-6,
                "{what}: {l:?}"
            );
        }
    }
}

/// The view a detail is made from turned a quarter to the left: the circle
/// goes round to where the corner now is, and the detail shows the same
/// place of the drafting, turned as the view is (mitcad#6837).
#[test]
fn a_detail_turns_with_the_view_it_is_made_from() {
    let (mut doc, parent, detail) = detailed();
    // A detail of the detail, beside its middle.
    let second = id(&command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "sheet": 0, "type": "detail",
               "parent": detail, "center": [310, 150], "radius": 5, "at": [300, 60]}),
    ));
    let shows = |doc: &Document<MockKernel>, turn: f64, circle: [f64; 2]| {
        for (view, window) in [
            (detail, [180.0, 80.0, 220.0, 120.0]),
            (second, [205.0, 95.0, 215.0, 105.0]),
        ] {
            let viewport = &drawn(doc, view)["viewport"];
            assert!(
                close(&viewport["window"], &window),
                "{turn}, {view}: {viewport}"
            );
            assert!(close(&viewport["rotation"], &[turn]), "{view}: {viewport}");
        }
        let circles = [
            (view(doc, detail), circle, 10.0),
            // To the right of the detail's middle, turned to above it.
            (
                view(doc, second),
                if turn == 0.0 {
                    [310.0, 150.0]
                } else {
                    [300.0, 160.0]
                },
                5.0,
            ),
        ];
        for (shown, center, radius) in circles {
            assert!(
                close(&shown["circle"]["center"], &center)
                    && close(&shown["circle"]["radius"], &[radius]),
                "{turn}: {shown}"
            );
        }
    };
    shows(&doc, 0.0, [150.0, 225.0]);
    let turn = json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": parent,
                      "rotation": 90});
    command(&mut doc, turn.clone());
    shows(&doc, 90.0, [75.0, 250.0]);

    // As line work: the corner's sides, down and to the left before, go to
    // the right and down, out to the circle.
    let dir = unique_temp_dir("drafting-detail-6960-turned");
    let sheet = read_file(export(&mut doc, &dir, "sheet.dxf")).unwrap();
    let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6;
    for end in [[320.0, 150.0], [300.0, 130.0]] {
        assert!(
            lines(&sheet.drafting).iter().any(|l| {
                let middle = [300.0, 150.0];
                (near(l[0], middle) && near(l[1], end)) || (near(l[1], middle) && near(l[0], end))
            }),
            "no side to {end:?}"
        );
    }
    // In a layout: its clipped VIEWPORT turned, the circle where it was.
    let path = dir.join("layouts.dxf");
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    let back = read_file(&path).unwrap();
    let all = layout(&back.drafting, &back.layouts[0].key);
    let vp = all
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Viewport(vp) if near(vp.center, [300.0, 150.0]) => Some(vp),
            _ => None,
        })
        .expect("the detail's viewport");
    assert!(vp.clip.is_some_and(|h| !h.is_none()), "{vp:?}");
    assert!(
        (vp.twist - std::f64::consts::FRAC_PI_2).abs() < 1e-9,
        "{vp:?}"
    );
    // The model space's (200, 100), turned with it.
    assert!(near(vp.view_center, [-100.0, 200.0]), "{vp:?}");
    assert!(
        (vp.width - 40.0).abs() < 1e-6 && (vp.height - 40.0).abs() < 1e-6,
        "{vp:?}"
    );

    // Panned while it is turned, and turned back.
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": parent,
               "pan": [20, 0]}),
    );
    shows(&doc, 90.0, [75.0, 240.0]);
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    shows(&doc, 0.0, [150.0, 225.0]);
    // Turned and panned at once: the same.
    let mut both = turn;
    both["subject"] = json!({"type": "model_space", "scale": 0.5,
                             "window": {"min": [20, 0], "max": [220, 100]}});
    command(&mut doc, both);
    shows(&doc, 90.0, [75.0, 240.0]);
}

/// The detail on another sheet than its view (mitcad#6961): it goes on
/// showing its place of the drafting and following the view, whose sheet
/// keeps the circle, in a layout too, with the detail's sheet named beside
/// the letter.
#[test]
fn a_detail_on_another_sheet_keeps_its_place_and_its_circle() {
    let (mut doc, parent, detail) = detailed();
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "move_drawing_views", "drawing": "D1", "views": [detail], "sheet": 1}),
    );
    // What the detail draws on its sheet, and its circle on the view's.
    let shows = |doc: &Document<MockKernel>, circle: [f64; 2]| {
        let answer = query(
            doc,
            json!({"query": "drafting_view", "drawing": "D1", "sheet": 1, "view": detail,
                   "pixel": 0.05}),
        );
        let viewport = &answer["viewport"];
        assert!(
            close(&viewport["window"], &[180.0, 80.0, 220.0, 120.0]),
            "{viewport}"
        );
        assert!(close(&viewport["circle"]["radius"], &[20.0]), "{viewport}");
        let sheets = query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"].clone();
        for list in [&sheets[0]["callouts"], &sheets[1]["views"]] {
            let shown = &list[0];
            assert_eq!(shown["id"], detail, "{sheets}");
            assert_eq!(shown["model_space"], true, "{shown}");
            assert!(close(&shown["circle"]["center"], &circle), "{shown}");
        }
        strokes(&answer)
    };
    assert_eq!(shows(&doc, [150.0, 225.0]), 3);
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": parent,
               "pan": [20, 0]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_viewport_layers", "drawing": "D1", "view": parent,
               "freeze": ["Holes"]}),
    );
    assert_eq!(shows(&doc, [140.0, 225.0]), 2);

    let path = unique_temp_dir("drafting-detail-6960-apart").join("layouts.dxf");
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    let back = read_file(&path).unwrap();
    // Each layout's clipped viewports, circles off them and texts.
    let written = |k: usize| {
        let all = layout(&back.drafting, &back.layouts[k].key);
        let clips: Vec<_> = all
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKind::Viewport(vp) => vp.clip.filter(|h| !h.is_none()),
                _ => None,
            })
            .collect();
        let circles: Vec<[f64; 2]> = all
            .iter()
            .filter(|e| !clips.contains(&e.handle))
            .filter_map(|e| match &e.kind {
                EntityKind::Circle(c) => Some(c.center),
                _ => None,
            })
            .collect();
        let texts: Vec<String> = all
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKind::Text(t) => Some(t.text.clone()),
                _ => None,
            })
            .collect();
        (clips.len(), circles, texts)
    };
    let (clipped, circles, texts) = written(0);
    assert_eq!(clipped, 0);
    assert_eq!(circles.len(), 1, "{circles:?}");
    assert!(
        (circles[0][0] - 140.0).hypot(circles[0][1] - 225.0) < 1e-6,
        "{circles:?}"
    );
    assert!(texts.iter().any(|t| t == "A"), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("SHEET 2")), "{texts:?}");
    let (clipped, circles, texts) = written(1);
    assert_eq!(clipped, 1);
    assert!(circles.is_empty(), "{circles:?}");
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("DETAIL A (1:1)") && t.contains("SHEET 1")),
        "{texts:?}"
    );
}
