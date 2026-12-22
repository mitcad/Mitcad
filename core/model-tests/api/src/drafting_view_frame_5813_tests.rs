// SPDX-License-Identifier: MIT
//! A model space view's Show Frame (mitcad#5813): `drafting_edit_viewport`'s
//! `show_frame` false leaves the frame's `VIEWPORT` out of what the sheet
//! draws (`drafting_view`) and of an SVG export, as its layer turned off
//! would, the other view's frame staying; one undo step; saved and opened
//! again; the frame still resized while hidden; a DXF file has the hidden
//! frame on `Defpoints` and the shown one on its own layer, and reading it
//! back shows both.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::MemoryStore;
use mitcad_model::drafting::dxf::read_file;
use mitcad_model::drafting::entity::EntityKind;
use mitcad_model::drawing::def::Subject;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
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

fn undo_label(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "document"}))["undo"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// A design with drawing D1 of one A3 sheet, a rectangle 200 by 100 in its
/// model space, and two model space views of it on the sheet, their frames
/// on the layer Frames: the first at 1:10 about (100, 80), the second at
/// 1:1 about (300, 200). The two views' ids.
fn two_views() -> (Document<MockKernel>, u32, u32) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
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
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Frames"}),
    );
    let first = command(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [200, 100]], "place": [100, 80], "scale": 0.1,
               "layer": "Frames"}),
    );
    let second = command(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [50, 50]], "place": [300, 200], "scale": 1,
               "layer": "Frames"}),
    );
    assert_eq!(first["show_frame"], true, "{first}");
    assert_eq!(second["show_frame"], true, "{second}");
    let id = |v: &Value| u32::try_from(v["view"].as_u64().unwrap()).unwrap();
    (doc, id(&first), id(&second))
}

fn show_frame(doc: &mut Document<MockKernel>, view: u32, shown: bool) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": view,
               "show_frame": shown}),
    )
}

/// What the sheet's paper space draws: how many entities, and its style.
fn sheet_drawn(doc: &Document<MockKernel>) -> (u64, String) {
    let view = query(
        doc,
        json!({"query": "drafting_view", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [420, 297]], "pixel": 0.25}),
    );
    let drawn = view["tiles"]
        .as_array()
        .unwrap_or_else(|| panic!("{view}"))
        .iter()
        .map(|t| t["entities"].as_u64().unwrap())
        .sum();
    (drawn, view["style"].as_str().unwrap().to_owned())
}

/// Whether a view of D1's sheet hides its frame, as the drawing keeps it.
fn hides(doc: &Document<MockKernel>, view: u32) -> bool {
    let drawing = doc.find_drawing("D1").unwrap();
    drawing.sheets[0]
        .view(view)
        .and_then(|v| v.subject.as_ref())
        .is_some_and(Subject::frame_hidden)
}

/// The paper space's frames (VIEWPORTs but its own) with their layers' names.
fn frame_layers(doc: &Document<MockKernel>) -> Vec<String> {
    let drawing = doc.find_drawing("D1").unwrap();
    let tables = &drawing.drafting.get().unwrap().tables;
    drawing.paper(0).map_or_else(Vec::new, |paper| {
        paper
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKind::Viewport(vp) if vp.id != 1 => Some(
                    tables
                        .layers
                        .get(e.common.layer)
                        .map_or_else(String::new, |l| l.name.clone()),
                ),
                _ => None,
            })
            .collect()
    })
}

#[test]
fn show_frame_off_leaves_one_frame_out_of_the_sheet_in_one_undo_step() {
    let (mut doc, first, second) = two_views();
    let (drawn, style) = sheet_drawn(&doc);
    assert!(drawn >= 2, "both frames drawn: {drawn}");

    let hidden = show_frame(&mut doc, first, false);
    assert_eq!(hidden["show_frame"], false, "{hidden}");
    assert_eq!(undo_label(&doc), "Hide Model Space View Frame");
    assert!(hides(&doc, first));
    assert!(!hides(&doc, second), "the other view's frame stays");

    // The sheet draws one entity less, the hidden frame; its style changes
    // so that a view holding the sheet's tiles asks again.
    let (now, now_style) = sheet_drawn(&doc);
    assert_eq!(now, drawn - 1);
    assert_ne!(now_style, style);
    let handle = hidden["handle"].as_str().unwrap();
    assert!(now_style.contains(handle), "{now_style} names {handle}");

    // The frames themselves stay, each on its layer.
    assert_eq!(frame_layers(&doc), ["Frames", "Frames"]);

    // The drawing's answer says so in the view's subject.
    let drawing = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    let subject = |id: u32| {
        drawing["sheets"][0]["views"]
            .as_array()
            .unwrap_or_else(|| panic!("{drawing}"))
            .iter()
            .find(|v| v["id"] == id)
            .map(|v| v["subject"].clone())
            .unwrap_or_else(|| panic!("view {id}: {drawing}"))
    };
    assert_eq!(subject(first)["hide_frame"], true, "{drawing}");
    assert!(subject(second).get("hide_frame").is_none(), "{drawing}");

    // The same again changes nothing: no undo step of its own.
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": second,
               "place": [310, 200]}),
    );
    let again = show_frame(&mut doc, first, false);
    assert_eq!(again["show_frame"], false);
    assert_eq!(undo_label(&doc), "Edit Model Space View");
    command(&mut doc, json!({"cmd": "undo"}));

    // Undo brings the frame back; redo hides it again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(!hides(&doc, first));
    assert_eq!(sheet_drawn(&doc), (drawn, style.clone()));
    command(&mut doc, json!({"cmd": "redo"}));
    assert!(hides(&doc, first));
    assert_eq!(sheet_drawn(&doc).0, drawn - 1);

    // Shown again: as before.
    let shown = show_frame(&mut doc, first, true);
    assert_eq!(shown["show_frame"], true);
    assert_eq!(undo_label(&doc), "Show Model Space View Frame");
    assert_eq!(sheet_drawn(&doc), (drawn, style));
}

#[test]
fn a_hidden_frame_is_still_resized_and_stays_hidden() {
    let (mut doc, first, _) = two_views();
    show_frame(&mut doc, first, false);
    let resized = command(
        &mut doc,
        json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": first,
               "frame": [[80, 70], [120, 90]]}),
    );
    assert_eq!(resized["show_frame"], false, "{resized}");
    assert_eq!(undo_label(&doc), "Edit Model Space View");
    assert!(hides(&doc, first));
    let frame = resized["frame"].as_array().unwrap();
    assert_eq!(frame[0], json!([80.0, 70.0]), "{resized}");
    assert_eq!(frame[1], json!([120.0, 90.0]), "{resized}");
}

#[test]
fn a_hidden_frame_is_saved_and_opened_again() {
    let (mut doc, first, second) = two_views();
    show_frame(&mut doc, first, false);
    let drawn = query(&doc, json!({"query": "drawing", "drawing": "D1"}));

    // A design of one file.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert!(hides(&loaded, first) && !hides(&loaded, second));
    assert_eq!(
        query(&loaded, json!({"query": "drawing", "drawing": "D1"})),
        drawn
    );
    assert_eq!(sheet_drawn(&loaded).0, sheet_drawn(&doc).0);

    // A project: the paper space in its chunk files.
    let store = MemoryStore::default();
    let project = doc.to_project_json(&store).unwrap();
    let opened = Document::from_json_in(&project, &store, MockKernel::default()).unwrap();
    assert!(hides(&opened, first) && !hides(&opened, second));
    assert_eq!(sheet_drawn(&opened).0, sheet_drawn(&doc).0);
}

/// The sheet exported as an SVG file, its text.
fn svg(doc: &mut Document<MockKernel>, dir: &std::path::Path, name: &str) -> String {
    let path = dir.join(name);
    command(
        doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    std::fs::read_to_string(&path).unwrap()
}

#[test]
fn an_svg_has_no_hidden_frame_and_the_same_drafting() {
    let dir = unique_temp_dir("drafting-view-frame-5813-svg");
    // Both frames shown; the first hidden; both hidden.
    let (mut doc, first, second) = two_views();
    let both = svg(&mut doc, &dir, "both.svg");
    show_frame(&mut doc, first, false);
    let one = svg(&mut doc, &dir, "one.svg");
    assert_ne!(one, both, "the hidden frame is not in the file");
    show_frame(&mut doc, second, false);
    let none = svg(&mut doc, &dir, "none.svg");
    assert_ne!(none, one, "the other frame was in the file");

    // Both hidden: the same file as with their layer off, the drafting as
    // it was but the frames.
    let (mut other, _, _) = two_views();
    command(
        &mut other,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Frames",
               "on": false}),
    );
    let off = svg(&mut other, &dir, "off.svg");
    assert_eq!(none, off);

    // A frame's layer off while it is hidden: as now, nothing more left out.
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Frames",
               "on": false}),
    );
    assert_eq!(svg(&mut doc, &dir, "none-off.svg"), off);
}

#[test]
fn a_dxf_has_the_hidden_frame_on_defpoints_and_reads_back_shown() {
    let (mut doc, first, _) = two_views();
    show_frame(&mut doc, first, false);
    let dir = unique_temp_dir("drafting-view-frame-5813-dxf");
    let path = dir.join("frames.dxf");
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    // The drawing itself gets no layer.
    let tables = &doc
        .find_drawing("D1")
        .unwrap()
        .drafting
        .get()
        .unwrap()
        .tables;
    assert!(tables.layers.by_name("Defpoints").is_none());
    assert_eq!(frame_layers(&doc), ["Frames", "Frames"]);

    // The hidden frame's VIEWPORT on Defpoints, not plotted; the shown
    // one's on its own layer.
    let back = read_file(&path).unwrap();
    assert!(back.defects.is_empty(), "{:?}", back.defects);
    let paper = &back.drafting.papers[&back.layouts[0].key];
    let written: Vec<(String, bool)> = paper
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Viewport(vp) if vp.id != 1 => {
                let layer = back.drafting.tables.layers.get(e.common.layer)?;
                Some((layer.name.clone(), layer.plot))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        written,
        [("Defpoints".to_owned(), false), ("Frames".to_owned(), true)]
    );

    // Read back: both views, their frames shown on the layers written.
    let imported = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    let uid = imported["drawing"].as_str().unwrap().to_owned();
    let read = doc.find_drawing(&uid).unwrap();
    let shown: Vec<bool> = read.sheets[0]
        .views
        .iter()
        .filter_map(|v| v.subject.as_ref())
        .filter(|s| s.model_space().is_some())
        .map(|s| !s.frame_hidden())
        .collect();
    assert_eq!(shown, [true, true]);
}
