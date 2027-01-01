// SPDX-License-Identifier: MIT
//! Views at the sheet's scale and the scale written under a view at another
//! (mitcad#6965, GitHub mitcad/Mitcad#1975) on the mock kernel: a second
//! base view, a Flat Pattern view and a model space view that follow the
//! first base view's scale, their label at a scale of their own on the
//! sheet and in every kind of file, a section and an auxiliary view of a
//! base view that follows, the first base view deleted, the design file,
//! refusals.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::entity::EntityKind;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::DecimalSeparator;
use mitcad_model_drawing::def::{DrawingSheet, ViewKind};

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap_or(Value::Null)
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

/// D1's sheet as the `drawing` query draws it.
fn sheet(doc: &Document<MockKernel>) -> Value {
    let answer = doc
        .query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
        .unwrap();
    serde_json::from_str::<Value>(&answer).unwrap()["sheets"][0].clone()
}

fn view(sheet: &Value, id: u32) -> &Value {
    sheet["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// The texts under the sheet's views.
fn labels(sheet: &Value) -> Vec<String> {
    sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "view-label")
        .flat_map(|g| g["items"].as_array().unwrap())
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect()
}

fn rescale(doc: &mut Document<MockKernel>, id: u32, scale: &str) {
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "scale": scale}),
    );
}

fn near(a: &Value, b: f64) -> bool {
    a.as_f64().is_some_and(|a| (a - b).abs() < 1e-9)
}

/// The definition of D1's sheet.
fn def(doc: &Document<MockKernel>) -> DrawingSheet {
    DrawingSheet::clone(&doc.find_drawing("D1").unwrap().sheets[0])
}

/// The sizes on the sheet of its model space views' frames.
fn frames(doc: &Document<MockKernel>) -> Vec<[f64; 2]> {
    let drawing = doc.find_drawing("D1").unwrap();
    drawing.paper(0).map_or_else(Vec::new, |paper| {
        paper
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKind::Viewport(vp) if vp.id != 1 => Some([vp.width, vp.height]),
                _ => None,
            })
            .collect()
    })
}

/// A 40 x 20 sheet-metal plate (F3.b0) and an A3 drawing D1 whose model
/// space holds a 200 x 100 rectangle; its first base view, view 1, from
/// above at 1:1.
fn plate() -> Document<MockKernel> {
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
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [200, 0]},
            {"type": "LINE", "start": [200, 0], "end": [200, 100]},
            {"type": "LINE", "start": [200, 100], "end": [0, 100]},
            {"type": "LINE", "start": [0, 100], "end": [0, 0]}
        ]}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [80, 230], "scale": "1:1"}),
    );
    doc
}

/// [`plate`] with a second base view (2), a Flat Pattern view (3) and a
/// model space view (4), all at the sheet's scale.
fn followers() -> Document<MockKernel> {
    let mut doc = plate();
    let base = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [180, 230], "scale": "sheet"}),
    );
    let flat = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "subject": {"type": "flat_pattern", "body": "F3.b0"}, "at": [300, 230],
               "scale": "sheet"}),
    );
    let model = command(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [200, 100]], "place": [150, 110], "scale": "sheet"}),
    );
    assert_eq!(
        [&base["view"], &flat["view"], &model["view"]],
        [&json!(2), &json!(3), &json!(4)]
    );
    assert_eq!(model["sheet_scale"], true, "{model}");
    assert!(near(&model["scale"], 1.0), "{model}");
    doc
}

#[test]
fn views_at_the_sheets_scale_follow_the_first_base_view() {
    let mut doc = followers();
    let before = sheet(&doc);
    assert_eq!(view(&before, 1)["sheet_scale"], false);
    assert_eq!(view(&before, 1)["sheet_scale_text"], Value::Null);
    for id in [2, 3, 4] {
        let shown = view(&before, id);
        assert_eq!(shown["sheet_scale"], true, "{shown}");
        assert_eq!(shown["own_scale"], false, "{shown}");
        assert_eq!(shown["sheet_scale_text"], "1:1", "{shown}");
        assert!(near(&shown["scale"], 1.0), "{shown}");
        assert_eq!(shown["label"], Value::Null, "{shown}");
    }
    assert!(labels(&before).is_empty(), "{:?}", labels(&before));
    assert_eq!(frames(&doc), [[200.0, 100.0]]);

    // The first base view at 1:2: the others with it, in one undo step.
    rescale(&mut doc, 1, "1:2");
    let half = sheet(&doc);
    assert_eq!(half["scale"], "1:2");
    for id in [1, 2, 3, 4] {
        let shown = view(&half, id);
        assert!(near(&shown["scale"], 0.5), "{shown}");
        assert_eq!(shown["scale_text"], "1:2", "{shown}");
        // Drawn half as large.
        let width = |s: &Value| {
            let b = &view(s, id)["box"];
            b[1][0].as_f64().unwrap() - b[0][0].as_f64().unwrap()
        };
        assert!(
            (width(&half) - width(&before) / 2.0).abs() < 1e-6,
            "view {id}: {} from {}",
            width(&half),
            width(&before)
        );
    }
    assert!(labels(&half).is_empty(), "{:?}", labels(&half));
    // The model space view's frame with it, about its middle.
    assert_eq!(frames(&doc), [[100.0, 50.0]]);
    assert_eq!(view(&half, 4)["place"], json!([150.0, 110.0]));

    command(&mut doc, json!({"cmd": "undo"}));
    assert!(near(&view(&sheet(&doc), 3)["scale"], 1.0));
    assert_eq!(frames(&doc), [[200.0, 100.0]]);

    // An architectural scale in its notation.
    rescale(&mut doc, 1, "3\" = 1'");
    let quarter = sheet(&doc);
    assert_eq!(view(&quarter, 2)["scale_text"], "3\" = 1'-0\"");
    assert!(labels(&quarter).is_empty());
}

/// Exports D1's sheet as PDF, SVG, DXF and DWG and says for each whether
/// it writes `text`.
fn written(doc: &mut Document<MockKernel>, name: &str, text: &str) -> [bool; 4] {
    let dir = unique_temp_dir("sheet-scale-6965");
    let found = ["pdf", "svg", "dxf", "dwg"].map(|kind| {
        let path = dir.join(format!("{name}.{kind}"));
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
        );
        let bytes = std::fs::read(&path).unwrap();
        let in_entities = |entities: &[mitcad_dxf::Entity]| {
            entities
                .iter()
                .any(|e| matches!(&e.geometry, mitcad_dxf::Geometry::Text(t) if t.content == text))
        };
        match kind {
            "pdf" => String::from_utf8_lossy(&bytes).contains(&format!("({text})")),
            "svg" => String::from_utf8_lossy(&bytes).contains(&format!(">{text}<")),
            "dxf" => in_entities(&mitcad_dxf::read_file(&path).unwrap().entities),
            _ => {
                let file = mitcad_dwg::read(&bytes).unwrap();
                in_entities(&mitcad_dwg::flat::drawing(&file).entities)
            }
        }
    });
    mitcad_model::testing::remove_temp(&dir);
    found
}

#[test]
fn a_view_at_another_scale_says_it_on_the_sheet_and_in_every_file() {
    let mut doc = followers();
    assert_eq!(written(&mut doc, "same", "SCALE 1:2"), [false; 4]);
    for id in [2, 3, 4] {
        if id == 4 {
            // As its panel sets it.
            command(
                &mut doc,
                json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": 4, "scale": 0.5}),
            );
        } else {
            rescale(&mut doc, id, "1:2");
        }
        let shown = sheet(&doc);
        assert_eq!(view(&shown, id)["sheet_scale"], false, "view {id}");
        assert_eq!(view(&shown, id)["label"], "SCALE 1:2", "view {id}");
        assert_eq!(labels(&shown), ["SCALE 1:2"], "view {id}");
        // Under the view.
        let label = &view(&shown, id)["label_box"];
        assert!(
            label[1][1].as_f64() < view(&shown, id)["box"][0][1].as_f64(),
            "{label}"
        );
        assert_eq!(written(&mut doc, "half", "SCALE 1:2"), [true; 4], "{id}");

        // Back at the sheet's: gone.
        if id == 4 {
            let back = command(
                &mut doc,
                json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": 4,
                       "scale": "sheet"}),
            );
            assert_eq!(back["sheet_scale"], true, "{back}");
        } else {
            rescale(&mut doc, id, "sheet");
        }
        assert!(labels(&sheet(&doc)).is_empty(), "view {id}");
    }
    assert_eq!(written(&mut doc, "back", "SCALE 1:2"), [false; 4]);

    // The sheet's scale become the view's own: gone too, and the title
    // block says the first base view's.
    rescale(&mut doc, 2, "1:2");
    rescale(&mut doc, 1, "1:2");
    let shown = sheet(&doc);
    assert_eq!(view(&shown, 2)["sheet_scale"], false);
    assert!(labels(&shown).is_empty(), "{:?}", labels(&shown));
    assert_eq!(shown["scale"], "1:2");
    // Changed again, the one with its own scale stays and says it.
    rescale(&mut doc, 1, "1:1");
    assert_eq!(labels(&sheet(&doc)), ["SCALE 1:2"]);
    // A label typed is kept as typed.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "label": "PLATE"}),
    );
    assert_eq!(labels(&sheet(&doc)), ["PLATE"]);
}

#[test]
fn a_ratio_and_the_number_it_rounds_to_are_one_scale() {
    let mut doc = plate();
    rescale(&mut doc, 1, "1:3");
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [180, 230], "scale": 0.33333}),
    );
    assert!(labels(&sheet(&doc)).is_empty());
    rescale(&mut doc, 2, "1:4");
    assert_eq!(labels(&sheet(&doc)), ["SCALE 1:4"]);
}

#[test]
fn a_section_and_an_auxiliary_view_say_a_scale_of_their_own() {
    let mut doc = followers();
    // Drawn across the second base view, and at its scale: the sheet's.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 2,
               "line": [[180, 200], [180, 260]], "at": [180, 190]}),
    );
    let section = 5;
    assert_eq!(view(&sheet(&doc), section)["label"], "SECTION A-A");
    rescale(&mut doc, 1, "1:2");
    let shown = sheet(&doc);
    assert!(near(&view(&shown, section)["scale"], 0.5));
    assert_eq!(view(&shown, section)["label"], "SECTION A-A");
    // At its own, with the drawing's decimal separator; the Drawings card
    // names it as before.
    rescale(&mut doc, section, "1:2.5");
    assert_eq!(view(&sheet(&doc), section)["label"], "SECTION A-A (1:2.5)");
    let of = def(&doc);
    assert_eq!(
        of.label_in(section, DecimalSeparator::Comma).as_deref(),
        Some("SECTION A-A (1:2,5)")
    );
    assert_eq!(of.named_label(section).as_deref(), Some("SECTION A-A"));
    // Its parent at its own scale, and the section after it.
    rescale(&mut doc, section, "parent");
    rescale(&mut doc, 2, "1:5");
    let shown = sheet(&doc);
    assert_eq!(view(&shown, 2)["label"], "SCALE 1:5");
    assert_eq!(view(&shown, section)["label"], "SECTION A-A (1:5)");
    // At the sheet's beside a parent that is not.
    rescale(&mut doc, section, "sheet");
    assert_eq!(view(&sheet(&doc), section)["label"], "SECTION A-A");

    // An auxiliary view's as a section's; a detail says its own always.
    let mut of = def(&doc);
    let mut added = of.view(section).unwrap().clone();
    added.sheet_scale = false;
    added.scale = Some(0.1);
    added.kind = ViewKind::Auxiliary {
        parent: 2,
        origin: [0.0; 3],
        toward_eye: [1.0, 0.0, 0.0],
        letter: "B".to_owned(),
    };
    added.id = 20;
    of.views.push(added.clone());
    assert_eq!(of.label(20).as_deref(), Some("VIEW B (1:10)"));
    of.views.last_mut().unwrap().sheet_scale = true;
    assert_eq!(of.label(20).as_deref(), Some("VIEW B"));
    added.id = 21;
    added.sheet_scale = true;
    added.kind = ViewKind::Detail {
        parent: 2,
        center: [0.0, 0.0],
        radius: 5.0,
        letter: "C".to_owned(),
    };
    of.views.push(added);
    assert_eq!(of.label(21).as_deref(), Some("DETAIL C (1:2)"));
}

#[test]
fn a_follower_that_becomes_the_first_base_view_keeps_its_scale() {
    let mut doc = followers();
    rescale(&mut doc, 1, "1:2");
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": 1}),
    );
    let shown = sheet(&doc);
    assert_eq!(shown["scale"], "1:2");
    assert_eq!(view(&shown, 2)["sheet_scale"], false);
    assert_eq!(view(&shown, 2)["own_scale"], true);
    assert!(near(&view(&shown, 2)["scale"], 0.5));
    for id in [3, 4] {
        assert_eq!(view(&shown, id)["sheet_scale"], true);
        assert!(near(&view(&shown, id)["scale"], 0.5));
    }
    assert!(labels(&shown).is_empty());
    // The others follow it now.
    rescale(&mut doc, 2, "1:4");
    assert!(near(&view(&sheet(&doc), 3)["scale"], 0.25));
    assert_eq!(frames(&doc), [[50.0, 25.0]]);

    // Down to the model space view, whose scale is in its subject.
    for id in [2, 3] {
        command(
            &mut doc,
            json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": id}),
        );
    }
    let shown = sheet(&doc);
    assert_eq!(view(&shown, 4)["sheet_scale"], false);
    assert!(near(&view(&shown, 4)["scale"], 0.25));
    assert_eq!(frames(&doc), [[50.0, 25.0]]);
}

#[test]
fn the_sheets_scale_is_kept_in_the_design_file() {
    let mut plain = plate();
    // Nothing of it in a file without such a view.
    assert!(!plain.to_json().contains("sheet_scale"));
    command(
        &mut plain,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "right"}),
    );
    assert!(!plain.to_json().contains("sheet_scale"));

    let doc = followers();
    let saved = doc.to_json();
    assert_eq!(saved.matches("\"sheet_scale\"").count(), 3);
    let mut again = Document::from_json(&saved, MockKernel::default()).unwrap();
    rescale(&mut again, 1, "1:2");
    let shown = sheet(&again);
    for id in [2, 3, 4] {
        assert_eq!(view(&shown, id)["sheet_scale"], true);
        assert!(near(&view(&shown, id)["scale"], 0.5), "view {id}");
    }
    assert_eq!(frames(&again), [[100.0, 50.0]]);
}

#[test]
fn the_view_whose_scale_is_the_sheets_cannot_follow_it() {
    let mut doc = plate();
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "scale": "sheet"}),
    );
    assert!(
        error.contains("the sheet's scale is this view's own"),
        "{error}"
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "sheet": 1, "type": "base",
               "direction": "top", "at": [100, 100], "scale": "sheet"}),
    );
    assert!(
        error.contains("the sheet's scale is this view's own"),
        "{error}"
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 1,
               "window": [[0, 0], [200, 100]], "scale": "sheet"}),
    );
    assert!(error.contains("no base view yet"), "{error}");
    let error = refused(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [200, 100]], "scale": "big"}),
    );
    assert!(error.contains("positive number"), "{error}");

    // A zoom gives a model space view a scale of its own.
    command(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [200, 100]], "place": [150, 110], "scale": "sheet"}),
    );
    let zoomed = command(
        &mut doc,
        json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": 2, "zoom": 2}),
    );
    assert_eq!(zoomed["sheet_scale"], false, "{zoomed}");
    assert_eq!(labels(&sheet(&doc)), ["SCALE 2:1"]);
}

/// D1's sheet `index` as the `drawing` query draws it.
fn drawn(doc: &Document<MockKernel>, index: usize) -> Value {
    let answer = doc
        .query(&json!({"query": "drawing", "drawing": "D1", "sheet": index}).to_string())
        .unwrap();
    serde_json::from_str::<Value>(&answer).unwrap()["sheets"][index].clone()
}

/// A sheet's width, height and scale.
fn paper(sheet: &Value) -> (f64, f64, &str) {
    (
        sheet["width"].as_f64().unwrap(),
        sheet["height"].as_f64().unwrap(),
        sheet["scale"].as_str().unwrap(),
    )
}

/// mitcad#8198, cloud report #2842: a sheet has its paper and its scale
/// before it has a view, and both are changed later.
#[test]
fn a_sheets_own_scale_is_kept_without_views_and_changed_with_its_paper() {
    let mut doc = plate();
    command(
        &mut doc,
        json!([
            {"cmd": "edit_drawing_sheet", "drawing": "D1", "size": "A4", "orientation": "landscape"},
            {"cmd": "add_drawing_sheet", "drawing": "D1", "name": "Last"},
        ]),
    );
    let first = drawn(&doc, 0);
    assert_eq!(paper(&first), (297.0, 210.0, "1:1"));
    // None chosen: the next sheet has none either.
    assert_eq!(drawn(&doc, 1)["chosen_scale"], Value::Null);
    assert!(!doc.to_json().contains("chosen_scale"));

    // After the first sheet, with a paper and a scale of its own.
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1", "sheet": 1, "size": "A3",
               "orientation": "portrait", "scale": "1:2"}),
    );
    assert_eq!(added["sheet"], 1);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.find_drawing("D1").unwrap().sheets.len(), 2);
    command(&mut doc, json!({"cmd": "redo"}));
    let mut doc = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    // A design file is read unevaluated; its bodies come with recompute.
    command(&mut doc, json!({"cmd": "recompute"}));
    let empty = drawn(&doc, 1);
    assert_eq!(empty["views"], json!([]));
    assert_eq!(paper(&empty), (297.0, 420.0, "1:2"));
    assert_eq!(drawn(&doc, 2)["name"], "Last");
    // What a note says of the scale, as the title block.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 1, "type": "text",
               "at": [30, 30], "text": "drawn at {scale}"}),
    );
    let note = |doc: &Document<MockKernel>| drawn(doc, 1)["annotations"][0]["label"].clone();
    assert_eq!(note(&doc), "drawn at 1:2");

    // Its first base view takes the scale, a second follows it, a third
    // has its own.
    for (at, scale) in [
        ([80, 300], json!(null)),
        ([200, 300], json!("sheet")),
        ([80, 200], json!("1:4")),
    ] {
        let mut add = json!({"cmd": "add_drawing_view", "drawing": "D1", "sheet": 1,
                             "type": "base", "direction": "top", "at": at});
        if !scale.is_null() {
            add["scale"] = scale;
        }
        command(&mut doc, add);
    }
    let scales = |doc: &Document<MockKernel>| {
        drawn(doc, 1)["views"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["scale_text"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(scales(&doc), ["1:2", "1:2", "1:4"]);

    // Other paper and another scale, in one step.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 1, "size": "A4",
               "orientation": "landscape", "scale": "1:5"}),
    );
    assert_eq!(paper(&drawn(&doc, 1)), (297.0, 210.0, "1:5"));
    assert_eq!(scales(&doc), ["1:5", "1:5", "1:4"]);
    assert_eq!(note(&doc), "drawn at 1:5");
    let kept = drawn(&doc, 0);
    assert_eq!(paper(&kept), paper(&first));
    assert_eq!(kept["views"], first["views"]);
    let dir = unique_temp_dir("sheet-scale-8198");
    let path = dir.join("sheet.svg");
    command(
        &mut doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "sheet": 1,
               "path": path.to_string_lossy()}),
    );
    let svg = std::fs::read_to_string(&path).unwrap();
    mitcad_model::testing::remove_temp(&dir);
    assert!(svg.contains(r#"width="297mm" height="210mm""#));
    assert!(svg.contains(">drawn at 1:5<"));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(paper(&drawn(&doc, 1)), (297.0, 420.0, "1:2"));
    assert_eq!(scales(&doc), ["1:2", "1:2", "1:4"]);
    command(&mut doc, json!({"cmd": "redo"}));

    // Fitting is for a sheet without views, which keeps its last scale
    // until then.
    let fit = json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 1, "scale": "fit"});
    let error = refused(&mut doc, fit.clone());
    assert!(error.contains("has views already"), "{error}");
    let views: Vec<Value> = drawn(&doc, 1)["views"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .map(|v| v["id"].clone())
        .collect();
    for id in views {
        command(
            &mut doc,
            json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": id}),
        );
    }
    assert_eq!(drawn(&doc, 1)["scale"], "1:5");
    command(&mut doc, fit);
    assert_eq!(drawn(&doc, 1)["scale"], "1:1");
    assert_eq!(drawn(&doc, 1)["chosen_scale"], Value::Null);
}

/// mitcad#8198: a model space view gives the sheet's scale too; its frame
/// goes with it.
#[test]
fn a_model_space_view_takes_the_sheets_own_scale_with_its_frame() {
    let mut doc = plate();
    for step in [
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": 1}),
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "scale": "1:2"}),
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [200, 100]], "place": [150, 110], "scale": "sheet"}),
    ] {
        command(&mut doc, step);
    }
    assert_eq!(frames(&doc), [[100.0, 50.0]]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "scale": "1:4"}),
    );
    assert_eq!(sheet(&doc)["scale"], "1:4");
    assert_eq!(frames(&doc), [[50.0, 25.0]]);
}
