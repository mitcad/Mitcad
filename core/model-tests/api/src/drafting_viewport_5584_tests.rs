// SPDX-License-Identifier: MIT
//! The model space put on a sheet (mitcad#5584): `drafting_add_viewport`
//! makes a model space viewport of a window at a scale or fitted into a
//! frame, with its frame as a paper space `VIEWPORT`; `drafting_edit_viewport`
//! changes its scale, frame, window and place, pans and zooms it, refused
//! while its display is locked; each one undo step; the queries
//! `drafting_viewport_fit` and `drafting_extents`; a made viewport saved and
//! opened again, and written to DXF and read back as the file's own.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::MemoryStore;
use mitcad_model::drafting::dxf::read_file;
use mitcad_model::drafting::entity::EntityKind;
use mitcad_model::drafting::kinds::Viewport;
use mitcad_model::drawing::def::Subject;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::{DocumentApi, ScriptApi};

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

fn undo_label(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "document"}))["undo"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// A design with one drawing, D1, of one A3 sheet, a rectangle 200 by 100
/// drawn in its model space from the origin.
fn drawing() -> Document<MockKernel> {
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
    doc
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn xy(v: &Value) -> [f64; 2] {
    let p = v.as_array().unwrap_or_else(|| panic!("{v}"));
    [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
}

/// Two corners of an answer as numbers.
fn corners(v: &Value) -> [[f64; 2]; 2] {
    let c = v.as_array().unwrap_or_else(|| panic!("{v}"));
    [xy(&c[0]), xy(&c[1])]
}

fn same(got: [[f64; 2]; 2], want: [[f64; 2]; 2]) -> bool {
    (0..2).all(|i| (0..2).all(|k| near(got[i][k], want[i][k])))
}

/// The paper space VIEWPORTs of D1's sheet other than its own, in draw
/// order.
fn frames(doc: &Document<MockKernel>, sheet: usize) -> Vec<Viewport> {
    let drawing = doc.find_drawing("D1").unwrap();
    drawing.paper(sheet).map_or_else(Vec::new, |paper| {
        paper
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKind::Viewport(vp) if vp.id != 1 => Some((**vp).clone()),
                _ => None,
            })
            .collect()
    })
}

/// A model space view: id, place, window, scale.
type Shown = (u32, [f64; 2], [[f64; 2]; 2], f64);

/// D1's model space views of a sheet.
fn views(doc: &Document<MockKernel>, sheet: usize) -> Vec<Shown> {
    let drawing = doc.find_drawing("D1").unwrap();
    drawing.sheets[sheet]
        .views
        .iter()
        .filter_map(|v| {
            let (w, s, _) = v.subject.as_ref()?.model_space()?;
            Some((v.id, v.place, [w.min, w.max], s))
        })
        .collect()
}

fn add_at_tenth(doc: &mut Document<MockKernel>) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[200, 100], [0, 0]], "place": [100, 80], "scale": 0.1}),
    )
}

#[test]
fn a_window_at_a_tenth_is_a_frame_a_tenth_its_size_about_its_place() {
    let mut doc = drawing();
    let added = add_at_tenth(&mut doc);
    assert!(
        undo_label(&doc).starts_with("Add Model Space View"),
        "{}",
        undo_label(&doc)
    );
    assert!(near(added["scale"].as_f64().unwrap(), 0.1), "{added}");
    assert_eq!(added["sheet"], 0);
    assert_eq!(added["locked"], false);
    assert!(
        same(corners(&added["window"]), [[0.0, 0.0], [200.0, 100.0]]),
        "{added}"
    );
    assert!(
        same(corners(&added["frame"]), [[90.0, 75.0], [110.0, 85.0]]),
        "{added}"
    );
    assert_eq!(xy(&added["place"]), [100.0, 80.0]);
    let id = added["view"].as_u64().unwrap() as u32;

    // The view keeps the window and the ratio; drafting_view maps it so.
    let shown = views(&doc, 0);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].0, id);
    let view = query(
        &doc,
        json!({"query": "drafting_view", "drawing": "D1", "sheet": 0, "view": id,
               "pixel": 1}),
    );
    assert!(
        near(view["viewport"]["scale"].as_f64().unwrap(), 0.1),
        "{view}"
    );
    assert_eq!(xy(&view["viewport"]["middle"]), [100.0, 50.0]);

    // Its frame: a VIEWPORT 20 by 10 about the place, showing the window.
    let made = frames(&doc, 0);
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].center, [100.0, 80.0]);
    assert!(near(made[0].width, 20.0) && near(made[0].height, 10.0));
    assert_eq!(made[0].view_center, [100.0, 50.0]);
    assert!(near(made[0].view_height, 100.0));
    assert!(added["handle"].is_string(), "{added}");

    // A second one keeps its own frame; the first's stays as it was.
    let second = command(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [50, 50]], "place": [300, 200], "scale": 1}),
    );
    assert_ne!(second["handle"], added["handle"]);
    let made = frames(&doc, 0);
    assert_eq!(made.len(), 2);
    assert_eq!(made[0].center, [100.0, 80.0]);
    assert_eq!(made[1].center, [300.0, 200.0]);
    assert!(near(made[1].width, 50.0));
}

#[test]
fn a_window_fitted_into_a_frame_takes_the_largest_scale_in_its_middle() {
    let mut doc = drawing();
    let window = json!([[0, 0], [200, 100]]);
    let frame = json!([[0, 0], [100, 100]]);
    let fit = query(
        &doc,
        json!({"query": "drafting_viewport_fit", "drawing": "D1",
               "window": window, "frame": frame}),
    );
    assert!(near(fit["scale"].as_f64().unwrap(), 0.5), "{fit}");
    assert_eq!(xy(&fit["place"]), [50.0, 50.0]);
    assert!(
        same(corners(&fit["frame"]), [[0.0, 25.0], [100.0, 75.0]]),
        "{fit}"
    );
    assert!(views(&doc, 0).is_empty(), "the query changes nothing");

    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": window, "fit": frame}),
    );
    assert!(near(added["scale"].as_f64().unwrap(), 0.5), "{added}");
    assert_eq!(xy(&added["place"]), [50.0, 50.0]);
    assert!(same(corners(&added["frame"]), [[0.0, 25.0], [100.0, 75.0]]));

    // The model space's extents, for Extents; an empty sheet has none.
    let extents = query(&doc, json!({"query": "drafting_extents", "drawing": "D1"}));
    assert!(
        same(corners(&extents["extents"]), [[0.0, 0.0], [200.0, 100.0]]),
        "{extents}"
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
    );
    let empty = query(
        &doc,
        json!({"query": "drafting_extents", "drawing": "D1", "sheet": 1}),
    );
    assert!(empty["extents"].is_null(), "{empty}");
}

#[test]
fn what_cannot_be_a_viewport_is_refused_in_words() {
    let mut doc = drawing();
    let base = json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
                      "window": [[0, 0], [200, 100]], "scale": 0.1});
    let with = |changes: Value| {
        let mut c = base.clone();
        for (k, v) in changes.as_object().unwrap() {
            if v.is_null() {
                c.as_object_mut().unwrap().remove(k);
            } else {
                c[k] = v.clone();
            }
        }
        c
    };
    for (changes, words) in [
        (
            json!({"window": [[0, 0], [200, 0]]}),
            "no width or no height",
        ),
        (json!({"window": [[5, 5], [5, 5]]}), "no width or no height"),
        (json!({"scale": 0}), "positive number"),
        (json!({"scale": -0.1}), "positive number"),
        (json!({"fit": [[0, 0], [100, 100]]}), "not both"),
        (json!({"scale": null}), "scale (with its place) or fit"),
        (
            json!({"scale": null, "fit": [[0, 0], [100, 100]], "place": [1, 1]}),
            "leave place out",
        ),
        (
            json!({"scale": null, "fit": [[0, 0], [100, 0]]}),
            "no width or no height",
        ),
        (json!({"sheet": 3}), "has no sheet 3"),
        (json!({"layer": "Nowhere"}), "no layer Nowhere"),
    ] {
        let error = refusal(&mut doc, with(changes.clone()));
        assert!(error.contains(words), "{changes}: {error}");
    }
    assert!(views(&doc, 0).is_empty());

    // A drawing without 2D drafting.
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let mut other = base.clone();
    other["drawing"] = json!("D2");
    let error = refusal(&mut doc, other);
    assert!(error.contains("no 2D drafting"), "{error}");

    // An edit of no model space viewport, of nothing, of a frame and a place.
    let id = add_at_tenth(&mut doc)["view"].clone();
    for (edit, words) in [
        (json!({"view": 99, "scale": 1}), "no view 99"),
        (json!({"view": id}), "needs something to change"),
        (
            json!({"view": id, "frame": [[0, 0], [10, 10]], "place": [5, 5]}),
            "without window and place",
        ),
        (json!({"view": id, "zoom": 0}), "positive number"),
        (
            json!({"view": id, "sheet": 1, "scale": 1}),
            "not on sheet 1",
        ),
    ] {
        let mut c = json!({"cmd": "drafting_edit_viewport", "drawing": "D1"});
        for (k, v) in edit.as_object().unwrap() {
            c[k] = v.clone();
        }
        let error = refusal(&mut doc, c);
        assert!(error.contains(words), "{edit}: {error}");
    }
}

#[test]
fn an_edit_changes_the_scale_frame_window_and_place_one_step_each() {
    let mut doc = drawing();
    let id = add_at_tenth(&mut doc)["view"].clone();
    let edit = |doc: &mut Document<MockKernel>, changes: Value| {
        let mut c = json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": id});
        for (k, v) in changes.as_object().unwrap() {
            c[k] = v.clone();
        }
        let answer = command(doc, c);
        assert!(undo_label(doc).starts_with("Edit Model Space View"));
        answer
    };

    // 1:5: the window kept, the frame twice as large about the place.
    let a = edit(&mut doc, json!({"scale": 0.2}));
    assert!(
        same(corners(&a["window"]), [[0.0, 0.0], [200.0, 100.0]]),
        "{a}"
    );
    assert!(
        same(corners(&a["frame"]), [[80.0, 70.0], [120.0, 90.0]]),
        "{a}"
    );

    // A frame of its left half: the window what it covers, the model where
    // it was on the sheet.
    let a = edit(&mut doc, json!({"frame": [[100, 90], [80, 70]]}));
    assert!(
        same(corners(&a["window"]), [[0.0, 0.0], [100.0, 100.0]]),
        "{a}"
    );
    assert_eq!(xy(&a["place"]), [90.0, 80.0]);
    assert!(near(a["scale"].as_f64().unwrap(), 0.2));

    // Panned 10 to the right, then zoomed twice about the window's middle:
    // the frame kept.
    let a = edit(&mut doc, json!({"pan": [10, 0]}));
    assert!(
        same(corners(&a["window"]), [[10.0, 0.0], [110.0, 100.0]]),
        "{a}"
    );
    let a = edit(&mut doc, json!({"zoom": 2}));
    assert!(
        same(corners(&a["window"]), [[35.0, 25.0], [85.0, 75.0]]),
        "{a}"
    );
    assert!(near(a["scale"].as_f64().unwrap(), 0.4));
    assert!(
        same(corners(&a["frame"]), [[80.0, 70.0], [100.0, 90.0]]),
        "{a}"
    );

    // A new window, the scale kept; moved.
    let a = edit(&mut doc, json!({"window": [[0, 0], [50, 25]]}));
    assert!(
        same(corners(&a["frame"]), [[80.0, 75.0], [100.0, 85.0]]),
        "{a}"
    );
    let a = edit(&mut doc, json!({"place": [200, 150]}));
    assert!(
        same(corners(&a["frame"]), [[190.0, 145.0], [210.0, 155.0]]),
        "{a}"
    );

    // The frame's VIEWPORT followed every change.
    let made = frames(&doc, 0);
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].center, [200.0, 150.0]);
    assert!(near(made[0].width, 20.0) && near(made[0].height, 10.0));
    assert_eq!(made[0].view_center, [25.0, 12.5]);
    assert!(near(made[0].view_height, 25.0));

    // One undo takes the move back, a redo makes it again.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(views(&doc, 0)[0].1, [90.0, 80.0]);
    assert_eq!(frames(&doc, 0)[0].center, [90.0, 80.0]);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(views(&doc, 0)[0].1, [200.0, 150.0]);
}

#[test]
fn a_locked_display_keeps_the_window_and_scale_but_moves() {
    let mut doc = drawing();
    let added = add_at_tenth(&mut doc);
    let id = added["view"].clone();
    command(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "sheet": 0,
               "handles": [added["handle"]], "geometry": {"display_locked": "Yes"}}),
    );
    for changes in [
        json!({"scale": 0.2}),
        json!({"window": [[0, 0], [10, 10]]}),
        json!({"pan": [1, 0]}),
        json!({"zoom": 2}),
        json!({"frame": [[0, 0], [10, 10]]}),
    ] {
        let mut c = json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": id});
        for (k, v) in changes.as_object().unwrap() {
            c[k] = v.clone();
        }
        let error = refusal(&mut doc, c);
        assert!(error.contains("display is locked"), "{changes}: {error}");
    }
    let moved = command(
        &mut doc,
        json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": id,
               "place": [150, 100]}),
    );
    assert_eq!(moved["locked"], true, "{moved}");
    assert!(same(
        corners(&moved["frame"]),
        [[140.0, 95.0], [160.0, 105.0]]
    ));
    assert!(near(moved["scale"].as_f64().unwrap(), 0.1));
}

#[test]
fn an_added_viewport_is_one_undo_step() {
    let mut doc = drawing();
    add_at_tenth(&mut doc);
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(views(&doc, 0).is_empty());
    assert!(frames(&doc, 0).is_empty());
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(views(&doc, 0).len(), 1);
    assert_eq!(frames(&doc, 0).len(), 1);
}

#[test]
fn a_made_viewport_is_saved_and_opened_again() {
    let mut doc = drawing();
    add_at_tenth(&mut doc);
    let drawn = query(&doc, json!({"query": "drawing", "drawing": "D1"}));

    // A design of one file.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(
        query(&loaded, json!({"query": "drawing", "drawing": "D1"})),
        drawn
    );
    assert_eq!(views(&loaded, 0), views(&doc, 0));
    assert_eq!(frames(&loaded, 0), frames(&doc, 0));

    // A project: the paper space in its chunk files.
    let store = MemoryStore::default();
    let project = doc.to_project_json(&store).unwrap();
    let opened = Document::from_json_in(&project, &store, MockKernel::default()).unwrap();
    assert_eq!(
        query(&opened, json!({"query": "drawing", "drawing": "D1"})),
        drawn
    );
    assert_eq!(views(&opened, 0), views(&doc, 0));
    assert_eq!(frames(&opened, 0), frames(&doc, 0));
}

#[test]
fn a_made_viewport_is_written_to_dxf_and_read_back_as_the_file_s_own() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Frames"}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[0, 0], [200, 100]], "place": [100, 80], "scale": 0.1,
               "layer": "Frames"}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": added["view"],
               "scale": 0.2}),
    );
    let dir = unique_temp_dir("drafting-viewport-5584");
    let path = dir.join("made.dxf");
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": path.to_str().unwrap()}),
    );

    // One VIEWPORT for the view, on its layer, of its size.
    let back = read_file(&path).unwrap();
    assert!(back.defects.is_empty(), "{:?}", back.defects);
    assert_eq!(back.layouts.len(), 1);
    let paper = &back.drafting.papers[&back.layouts[0].key];
    let written: Vec<_> = paper
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Viewport(vp) if vp.id != 1 => Some((e.common.layer, (**vp).clone())),
            _ => None,
        })
        .collect();
    assert_eq!(written.len(), 1, "{written:?}");
    let (layer, vp) = &written[0];
    assert_eq!(
        back.drafting
            .tables
            .layers
            .get(*layer)
            .map(|l| l.name.as_str()),
        Some("Frames")
    );
    assert_eq!(vp.center, [100.0, 80.0]);
    assert!(near(vp.width, 40.0) && near(vp.height, 20.0), "{vp:?}");

    // Read back: the same view.
    let imported = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    let uid = imported["drawing"].as_str().unwrap().to_owned();
    let read = doc.find_drawing(&uid).unwrap();
    let got: Vec<_> = read.sheets[0]
        .views
        .iter()
        .filter_map(|v| match &v.subject {
            Some(Subject::ModelSpace { window, scale, .. }) => Some((v.place, *window, *scale)),
            _ => None,
        })
        .collect();
    assert_eq!(got.len(), 1, "{got:?}");
    let (place, window, scale) = got[0];
    assert_eq!(place, [100.0, 80.0]);
    assert!(near(scale, 0.2), "{scale}");
    assert!(
        same([window.min, window.max], [[0.0, 0.0], [200.0, 100.0]]),
        "{window:?}"
    );
}

/// The CLI's script of a made viewport (`tools/cli/tests`) runs with its
/// expectations met on the mock kernel too.
#[test]
fn the_cli_script_runs_with_its_expectations() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tools/cli/tests/drafting_viewport_5584.json");
    let script = std::fs::read_to_string(&path).unwrap();
    let mut doc = Document::new(MockKernel::default());
    doc.run_script(&script)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}
