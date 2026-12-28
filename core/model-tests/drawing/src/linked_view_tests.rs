// SPDX-License-Identifier: MIT
//! Linked drawing views (mitcad#3661) on the mock kernel: an assembly
//! sheet shows a view of a linked design's own drawing with its dimension
//! and annotations, drawn from the file as it is now, at a place and a
//! scale of its own; what is saved to the source reaches it, also in an
//! export and after the assembly is opened again; moving, scaling and
//! deleting it change only the assembly; the same view placed twice and
//! equal drawing names of two designs stay apart; a renamed source drawing
//! is followed, and a source view or file that is gone keeps the placement
//! with the reason; copied with its component into another design, saved
//! as a design or pasted, it shows the design it showed (mitcad#6487).
//! Through the application:
//! `tools/ui-linked-drawing-view-test.sh`.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat, Project, SaveStamp};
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

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// A kernel that measures picks on the blocks' front uprights (the
/// names of a block's first two edges, `edges`).
fn kernel(edges: &[(String, CurveGeometry)]) -> MockKernel {
    let kernel = MockKernel::default();
    kernel.measures_selections.set(true);
    kernel.lists_geometry.set(true);
    for (name, curve) in edges {
        kernel
            .edge_curves
            .borrow_mut()
            .insert(name.clone(), curve.clone());
    }
    kernel
}

/// A 40 x 30 x 20 block with a drawing Brace: a front view (1) with a
/// 40 mm dimension across its uprights and a text BRACE, and a projected
/// view (2) right of it. Returns it with the uprights' curves.
fn brace() -> (Document<MockKernel>, Vec<(String, CurveGeometry)>) {
    let mut doc = Document::new(kernel(&[]));
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    let edges = vec![
        (
            names[0].clone(),
            CurveGeometry::Line {
                start: [0.0, 0.0, 0.0],
                end: [0.0, 0.0, 20.0],
            },
        ),
        (
            names[1].clone(),
            CurveGeometry::Line {
                start: [40.0, 0.0, 0.0],
                end: [40.0, 0.0, 20.0],
            },
        ),
    ];
    for (name, curve) in &edges {
        doc.kernel()
            .edge_curves
            .borrow_mut()
            .insert(name.clone(), curve.clone());
    }
    command(
        &mut doc,
        json!({"cmd": "add_drawing", "name": "Brace", "size": "A3"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [150, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "right"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "picks": [{"body": "F2.b0", "edge": names[0]}, {"body": "F2.b0", "edge": names[1]}]}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "text", "view": 1,
               "at": [140, 100], "text": "BRACE"}),
    );
    (doc, edges)
}

/// The folder: `brace.mitcad` and `other.mitcad` (each a brace with its
/// drawing Brace), and the assembly that links brace twice and other once,
/// with a drawing Assembly of no view.
fn project(name: &str) -> (std::path::PathBuf, Document<MockKernel>) {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let (source, edges) = brace();
    std::fs::write(dir.join("brace.mitcad"), source.to_json()).unwrap();
    std::fs::write(dir.join("other.mitcad"), source.to_json()).unwrap();
    let mut main = Document::new(kernel(&edges));
    for file in ["brace.mitcad", "brace.mitcad", "other.mitcad"] {
        command(
            &mut main,
            json!({"cmd": "insert_component", "path": file, "base": base(&dir)}),
        );
    }
    command(
        &mut main,
        json!({"cmd": "add_drawing", "name": "Assembly", "size": "A3"}),
    );
    (dir, main)
}

/// The source design read from its file, worked out, to be edited and
/// saved back.
fn open(dir: &Path, file: &str, main: &Document<MockKernel>) -> Document<MockKernel> {
    let path = dir.join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    let mut doc = Document::from_json_at(&text, &path, main.kernel().fork().unwrap()).unwrap();
    doc.recompute();
    doc
}

fn save(dir: &Path, file: &str, doc: &Document<MockKernel>) {
    std::fs::write(dir.join(file), doc.to_json()).unwrap();
}

fn place(main: &mut Document<MockKernel>, dir: &Path, file: &str, at: [f64; 2]) -> u64 {
    let added = command(
        main,
        json!({"cmd": "add_linked_drawing_view", "drawing": "D1", "source": file,
               "source_drawing": "D1", "source_view": 1, "at": at, "scale": "1:2",
               "base": base(dir)}),
    );
    added["view"].as_u64().unwrap_or_else(|| panic!("{added}"))
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    sheet_of(doc, "D1")
}

fn sheet_of(doc: &Document<MockKernel>, drawing: &str) -> Value {
    query(doc, json!({"query": "drawing", "drawing": drawing}))["sheets"][0].clone()
}

fn view_of(sheet: &Value, id: u64) -> Value {
    sheet["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}: {sheet}"))
}

/// The texts the groups of a linked view draw on the sheet.
fn texts(sheet: &Value, id: u64) -> Vec<String> {
    let group = format!("L{id}");
    sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["id"] == group.as_str())
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect()
}

fn box_of(view: &Value) -> [[f64; 2]; 2] {
    let corner = |i: usize| [0, 1].map(|k| view["box"][i][k].as_f64().unwrap());
    [corner(0), corner(1)]
}

#[test]
fn the_linked_designs_offer_their_drawings_and_views() {
    let (dir, main) = project("linked-sources");
    let offered = query(
        &main,
        json!({"query": "linked_drawing_views", "base": base(&dir)}),
    );
    let sources = offered["sources"].as_array().unwrap();
    // Each linked design once, though brace is placed twice; not the
    // assembly's own drawings.
    let designs: Vec<&str> = sources
        .iter()
        .map(|s| s["design"].as_str().unwrap())
        .collect();
    assert_eq!(designs, ["brace.mitcad", "other.mitcad"], "{offered}");
    let drawing = &sources[0]["drawings"][0];
    assert_eq!(drawing["name"], "Brace");
    assert_eq!(drawing["drawing"], "D1");
    let views: Vec<(u64, &str)> = drawing["views"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v["view"].as_u64().unwrap(), v["type"].as_str().unwrap()))
        .collect();
    assert_eq!(views, [(1, "base"), (2, "projected")], "{drawing}");
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_linked_view_shows_the_sources_view_and_follows_what_is_saved_there() {
    let (dir, mut main) = project("linked-view");
    let before = std::fs::read_to_string(dir.join("brace.mitcad")).unwrap();
    let id = place(&mut main, &dir, "brace.mitcad", [120.0, 150.0]);
    assert_eq!(
        query(&main, json!({"query": "document"}))["undo"],
        format!("Add view {id} to Assembly")
    );
    let drawn = sheet(&main);
    let view = view_of(&drawn, id);
    assert_eq!(view["type"], "linked", "{view}");
    assert_eq!(view["source"], "brace.mitcad");
    assert_eq!(view["source_drawing"], "D1");
    assert_eq!(view["source_view"], 1);
    assert_eq!(view["source_name"], "Brace");
    assert_eq!(view["source_sheet"], 0);
    assert_eq!(view["scale_text"], "1:2");
    assert_eq!(view["group"], format!("L{id}"));
    assert_ne!(view["broken"], true, "{view}");
    // Its middle where it was put, its dimension and text with it, drawn
    // in the source (the dimension measured there: 40).
    let b = box_of(&view);
    assert!(
        near((b[0][0] + b[1][0]) / 2.0, 120.0) && near((b[0][1] + b[1][1]) / 2.0, 150.0),
        "{view}"
    );
    let words = texts(&drawn, id);
    assert!(words.iter().any(|t| t == "40"), "{words:?}");
    assert!(words.iter().any(|t| t == "BRACE"), "{words:?}");
    // The `drawings` query lists it under its sheet.
    let drawings = query(&main, json!({"query": "drawings"}));
    assert_eq!(drawings[0]["sheets"][0]["contents"][0]["type"], "linked");

    // Edited and saved in the source: the next draw shows it.
    let mut source = open(&dir, "brace.mitcad", &main);
    command(
        &mut source,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 2,
               "text": "BRACE REV B"}),
    );
    save(&dir, "brace.mitcad", &source);
    let saved = std::fs::read_to_string(dir.join("brace.mitcad")).unwrap();
    let words = texts(&sheet(&main), id);
    assert!(words.iter().any(|t| t == "BRACE REV B"), "{words:?}");

    // Moved, scaled and hidden here: the source file stays as it is.
    command(
        &mut main,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "move": [20, 0]}),
    );
    let moved = box_of(&view_of(&sheet(&main), id));
    assert!(near(moved[0][0], b[0][0] + 20.0), "{moved:?} {b:?}");
    command(
        &mut main,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "scale": "parent"}),
    );
    assert_eq!(view_of(&sheet(&main), id)["scale_text"], "1:1");
    assert_eq!(view_of(&sheet(&main), id)["own_scale"], false);
    // What its own drawing defines is edited there.
    let error = refused(
        &mut main,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "direction": "top"}),
    );
    assert!(error.contains("edited in its own drawing"), "{error}");
    // Nor does it take views or annotations of its own here.
    let error = refused(
        &mut main,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": id,
               "at": [300, 150]}),
    );
    assert!(error.contains("in its own drawing"), "{error}");
    let error = refused(
        &mut main,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": id, "type": "text",
               "at": [40, 40], "text": "NOTE"}),
    );
    assert!(error.contains("in its own drawing"), "{error}");
    assert_eq!(
        std::fs::read_to_string(dir.join("brace.mitcad")).unwrap(),
        saved
    );
    assert_ne!(saved, before);

    // Printed: the export draws it as the source is now.
    let svg = dir.join("assembly.svg");
    command(
        &mut main,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": base(&svg)}),
    );
    let printed = std::fs::read_to_string(&svg).unwrap();
    assert!(printed.contains("BRACE REV B"), "{printed}");

    // Saved and opened again from the folder.
    let path = dir.join("assembly.mitcad");
    std::fs::write(&path, main.to_json()).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    let kept = &file["drawings"][0]["sheets"][0]["linked"][0];
    assert_eq!(kept["source"], "brace.mitcad", "{kept}");
    assert_eq!(kept["drawing"], "D1", "{kept}");
    assert_eq!(kept["view"], 1, "{kept}");
    let mut opened = Document::from_json_at(&text, &path, main.kernel().fork().unwrap()).unwrap();
    opened.recompute();
    let words = texts(&sheet(&opened), id);
    assert!(words.iter().any(|t| t == "BRACE REV B"), "{words:?}");

    // Deleted: it alone goes, the source stays; undo brings it back.
    let deleted = command(
        &mut opened,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": id}),
    );
    assert_eq!(deleted["deleted"], json!([id]), "{deleted}");
    assert!(
        sheet(&opened)["views"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v["id"] != id)
    );
    command(&mut opened, json!({"cmd": "undo"}));
    assert_eq!(view_of(&sheet(&opened), id)["type"], "linked");
    assert_eq!(
        std::fs::read_to_string(dir.join("brace.mitcad")).unwrap(),
        saved
    );
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn placements_stay_apart_and_a_missing_source_keeps_its_place_with_the_reason() {
    let (dir, mut main) = project("linked-apart");
    // The same view twice, and the equally named drawing of the other
    // design.
    let first = place(&mut main, &dir, "brace.mitcad", [100.0, 200.0]);
    let second = place(&mut main, &dir, "brace.mitcad", [100.0, 80.0]);
    let other = place(&mut main, &dir, "other.mitcad", [280.0, 200.0]);
    assert_ne!(first, second);
    let drawn = sheet(&main);
    for id in [first, second, other] {
        let view = view_of(&drawn, id);
        assert_ne!(view["broken"], true, "{view}");
        assert_eq!(view["source_name"], "Brace", "{view}");
    }
    assert_eq!(view_of(&drawn, other)["source"], "other.mitcad");
    assert!(
        view_of(&drawn, other)["file"]
            .as_str()
            .unwrap()
            .ends_with("other.mitcad")
    );
    // Moving one moves only it.
    let second_box = box_of(&view_of(&drawn, second));
    command(
        &mut main,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": first, "move": [0, 10]}),
    );
    let after = sheet(&main);
    let b = box_of(&view_of(&after, second));
    assert!(near(b[0][1], second_box[0][1]), "{b:?} {second_box:?}");

    // The source drawing renamed: followed by its id.
    let mut source = open(&dir, "brace.mitcad", &main);
    command(
        &mut source,
        json!({"cmd": "edit_drawing", "drawing": "D1", "name": "Brace renamed"}),
    );
    save(&dir, "brace.mitcad", &source);
    let drawn = sheet(&main);
    assert_eq!(view_of(&drawn, first)["source_name"], "Brace renamed");
    assert_eq!(view_of(&drawn, other)["source_name"], "Brace");

    // The source view deleted: both placements of it keep their place and
    // say why; the other design's is drawn as before.
    let kept_place = view_of(&drawn, first)["place"].clone();
    command(
        &mut source,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": 1}),
    );
    save(&dir, "brace.mitcad", &source);
    let drawn = sheet(&main);
    for id in [first, second] {
        let view = view_of(&drawn, id);
        assert_eq!(view["broken"], true, "{view}");
        assert!(
            view["error"].as_str().unwrap().contains("no longer in"),
            "{view}"
        );
        assert!(view["box"].is_array(), "{view}");
    }
    assert_eq!(view_of(&drawn, first)["place"], kept_place);
    assert_ne!(view_of(&drawn, other)["broken"], true);
    let warnings = drawn["warnings"].to_string();
    assert!(warnings.contains("no longer in"), "{warnings}");

    // The other design's file gone: its placement says so.
    std::fs::remove_file(dir.join("other.mitcad")).unwrap();
    let view = view_of(&sheet(&main), other);
    assert_eq!(view["broken"], true, "{view}");
    assert!(
        view["error"].as_str().unwrap().contains("is not there"),
        "{view}"
    );
    // A broken one is still moved and deleted here.
    command(
        &mut main,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": other}),
    );

    // A design that is not linked is refused, as is a view not there.
    let error = refused(
        &mut main,
        json!({"cmd": "add_linked_drawing_view", "drawing": "D1", "source": "missing.mitcad",
               "source_drawing": "D1", "source_view": 1, "base": base(&dir)}),
    );
    assert!(error.contains("is not a design linked"), "{error}");
    let error = refused(
        &mut main,
        json!({"cmd": "add_linked_drawing_view", "drawing": "D1", "source": "brace.mitcad",
               "source_drawing": "D1", "source_view": 1, "base": base(&dir)}),
    );
    assert!(error.contains("no longer in"), "{error}");
    mitcad_model::testing::remove_temp(&dir);
}

/// A linked view selected with others is copied and pasted as a view is
/// (mitcad#3893): a fresh view id, moved with the group, the source
/// placement unchanged; one undo step.
#[test]
fn a_linked_view_is_copied_and_pasted_with_a_fresh_id() {
    let (dir, mut main) = project("linked-view-copy");
    let id = place(&mut main, &dir, "brace.mitcad", [120.0, 150.0]);
    let answer = query(
        &main,
        json!({"query": "copy_drawing_items", "drawing": "D1", "sheet": 0, "views": [id]}),
    );
    let items = answer["items"].clone();
    assert_eq!(items["linked"].as_array().map(Vec::len), Some(1), "{items}");
    assert!(items.get("views").is_none(), "{items}");
    let before = main.to_json();
    let pasted = command(
        &mut main,
        json!({"cmd": "paste_drawing_items", "drawing": "D1", "sheet": 0,
               "items": items, "from": answer["drawing"], "offset": [50, 0]}),
    );
    let copy = pasted["views"][0]
        .as_u64()
        .unwrap_or_else(|| panic!("{pasted}"));
    assert_ne!(copy, id);
    assert_eq!(
        query(&main, json!({"query": "document"}))["undo"],
        "Paste 1 items into Assembly"
    );
    let drawn = sheet(&main);
    assert_eq!(view_of(&drawn, copy)["type"], "linked");
    let (a, b) = (box_of(&view_of(&drawn, id)), box_of(&view_of(&drawn, copy)));
    assert!(
        near(b[0][0], a[0][0] + 50.0) && near(b[0][1], a[0][1]),
        "{a:?} {b:?}"
    );
    command(&mut main, json!({"cmd": "undo"}));
    assert_eq!(main.to_json(), before);
    mitcad_model::testing::remove_temp(&dir);
}

/// Snap to Grid (mitcad#4137, mitcad#4276): a linked view placed with
/// `on_grid` while the drawing's Snap to Grid is on takes the sheet's grid
/// point nearest the place it was put at; left out, or with the switch
/// off, the place it was put at; dragged, its place lands on the grid too.
#[test]
fn a_linked_view_placed_on_the_grid_takes_a_grid_point() {
    let (dir, mut main) = project("linked-view-grid");
    let step = 5.0;
    let on_step = |v: f64| {
        let k = v / step;
        (k - k.round()).abs() < 1e-6
    };
    let place_of = |main: &Document<MockKernel>, id: u64| -> [f64; 2] {
        let view = view_of(&sheet(main), id);
        [0, 1].map(|k| {
            view["place"][k]
                .as_f64()
                .unwrap_or_else(|| panic!("{view}"))
        })
    };
    let add = |on_grid: bool| {
        json!({"cmd": "add_linked_drawing_view", "drawing": "D1", "source": "brace.mitcad",
               "source_drawing": "D1", "source_view": 1, "at": [121.3, 148.7], "scale": "1:2",
               "base": base(&dir), "on_grid": on_grid})
    };
    // Snap to Grid off: on_grid changes nothing.
    let off = command(&mut main, add(true))["view"].as_u64().unwrap();
    let put = place_of(&main, off);
    assert!(!(on_step(put[0]) && on_step(put[1])), "{put:?}");
    command(
        &mut main,
        json!({"cmd": "edit_drawing", "drawing": "D1", "grid": step, "snap_grid": true}),
    );
    // On, but placed freely (the application's Alt): where it was put.
    let free = command(&mut main, add(false))["view"].as_u64().unwrap();
    let place = place_of(&main, free);
    assert!(
        near(place[0], put[0]) && near(place[1], put[1]),
        "{place:?} {put:?}"
    );
    // On the grid: the grid point nearest that place.
    let gridded = command(&mut main, add(true))["view"].as_u64().unwrap();
    let place = place_of(&main, gridded);
    assert!(on_step(place[0]) && on_step(place[1]), "{place:?}");
    assert!(
        (place[0] - put[0]).abs() <= step / 2.0 + 1e-9
            && (place[1] - put[1]).abs() <= step / 2.0 + 1e-9,
        "{place:?} {put:?}"
    );
    // Dragged: the drawing_snap query puts its place on the grid, and the
    // move lands it there.
    let drag = json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": free,
                      "move": [13.1, -7.4]});
    let answer = query(
        &main,
        json!({"query": "drawing_snap", "command": drag, "free": false}),
    );
    assert_eq!(answer["snapped"], true, "{answer}");
    let to = [0, 1].map(|k| answer["move"][k].as_f64().unwrap());
    let mut moved = drag.clone();
    moved["move"] = answer["move"].clone();
    command(&mut main, moved);
    let place = place_of(&main, free);
    assert!(on_step(place[0]) && on_step(place[1]), "{place:?} {to:?}");
    mitcad_model::testing::remove_temp(&dir);
}

/// Architectural scales on linked views (mitcad#5188, after mitcad#5022's
/// on drawing views): a linked view on an inch sheet set to `5/8" = 1'`
/// is drawn at 1:19.2 and writes `5/8" = 1'-0"`, also after saving and
/// reopening; a ratio given after it writes the ratio and leaves nothing
/// in the file; a notation that no longer reads as its scale is not
/// written; at its own drawing's scale it writes that view's notation.
#[test]
fn a_linked_view_keeps_an_architectural_scales_notation() {
    let (dir, mut main) = project("linked-view-architectural");
    command(
        &mut main,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 0, "units": "in"}),
    );
    let id = command(
        &mut main,
        json!({"cmd": "add_linked_drawing_view", "drawing": "D1", "source": "brace.mitcad",
               "source_drawing": "D1", "source_view": 1, "at": [200, 150],
               "scale": "5/8\" = 1'", "base": base(&dir)}),
    )["view"]
        .as_u64()
        .unwrap();
    let view = view_of(&sheet(&main), id);
    assert!(near(view["scale"].as_f64().unwrap(), 1.0 / 19.2), "{view}");
    assert_eq!(view["scale_text"], "5/8\" = 1'-0\"", "{view}");
    assert_eq!(view["own_scale"], true, "{view}");

    // Saved with the linked view, and written so after reopening.
    let path = dir.join("assembly.mitcad");
    std::fs::write(&path, main.to_json()).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    let kept = &file["drawings"][0]["sheets"][0]["linked"][0];
    assert_eq!(kept["scale_notation"], "5/8\" = 1'-0\"", "{kept}");
    let mut opened = Document::from_json_at(&text, &path, main.kernel().fork().unwrap()).unwrap();
    opened.recompute();
    let view = view_of(&sheet(&opened), id);
    assert!(near(view["scale"].as_f64().unwrap(), 1.0 / 19.2), "{view}");
    assert_eq!(view["scale_text"], "5/8\" = 1'-0\"", "{view}");

    // Moved, it keeps it; a ratio given after it writes the ratio.
    command(
        &mut opened,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "move": [5, 0]}),
    );
    assert_eq!(view_of(&sheet(&opened), id)["scale_text"], "5/8\" = 1'-0\"");
    command(
        &mut opened,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "scale": "1:10"}),
    );
    let view = view_of(&sheet(&opened), id);
    assert!(near(view["scale"].as_f64().unwrap(), 0.1), "{view}");
    assert_eq!(view["scale_text"], "1:10", "{view}");
    let file: Value = serde_json::from_str(&opened.to_json()).unwrap();
    let kept = &file["drawings"][0]["sheets"][0]["linked"][0];
    assert!(kept.get("scale_notation").is_none(), "{kept}");

    // Typed again on an edit: kept; a notation that no longer reads as the
    // scale (a file edited by hand) is not written.
    command(
        &mut opened,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "scale": "1 1/2\" = 1'"}),
    );
    assert_eq!(
        view_of(&sheet(&opened), id)["scale_text"],
        "1 1/2\" = 1'-0\""
    );
    let mut file: Value = serde_json::from_str(&opened.to_json()).unwrap();
    file["drawings"][0]["sheets"][0]["linked"][0]["scale"] = json!(0.1);
    let edited = file.to_string();
    let mut stale = Document::from_json_at(&edited, &path, main.kernel().fork().unwrap()).unwrap();
    stale.recompute();
    assert_eq!(view_of(&sheet(&stale), id)["scale_text"], "1:10");

    // At its own drawing's scale: nothing kept here, that view's notation
    // written.
    let mut source = open(&dir, "brace.mitcad", &main);
    command(
        &mut source,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "scale": "3/4\" = 1'"}),
    );
    save(&dir, "brace.mitcad", &source);
    command(
        &mut opened,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "scale": "parent"}),
    );
    let view = view_of(&sheet(&opened), id);
    assert_eq!(view["own_scale"], false, "{view}");
    assert!(near(view["scale"].as_f64().unwrap(), 1.0 / 16.0), "{view}");
    assert_eq!(view["scale_text"], "3/4\" = 1'-0\"", "{view}");
    let file: Value = serde_json::from_str(&opened.to_json()).unwrap();
    let kept = &file["drawings"][0]["sheets"][0]["linked"][0];
    assert!(kept.get("scale_notation").is_none(), "{kept}");
    assert!(kept.get("scale").is_none(), "{kept}");
    mitcad_model::testing::remove_temp(&dir);
}

/// A linked view drawn as the brace it was placed from.
fn shows_the_brace(sheet: &Value, id: u64) {
    let view = view_of(sheet, id);
    assert_ne!(view["broken"], true, "{view}");
    let words = texts(sheet, id);
    assert!(words.iter().any(|t| t == "BRACE"), "{words:?}");
    assert!(words.iter().all(|t| t != "ANOTHER"), "{words:?}");
}

/// Inserted as a copy into a design of another folder (mitcad#6487), whose
/// linked component of the same number links another design of the same
/// file name: the copied view shows the design it showed before, by its
/// file, also after the design is opened again and saved elsewhere.
#[test]
fn a_view_copied_into_another_design_shows_the_design_it_showed() {
    let (dir, mut main) = project("linked-view-insert");
    Project::init(&dir).unwrap();
    let id = place(&mut main, &dir, "brace.mitcad", [120.0, 150.0]);
    save(&dir, "assembly.mitcad", &main);
    let products = dir.join("products");
    std::fs::create_dir(&products).unwrap();
    let mut another = open(&dir, "brace.mitcad", &main);
    command(
        &mut another,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 2,
               "text": "ANOTHER"}),
    );
    save(&products, "brace.mitcad", &another);
    let mut target = Document::new(main.kernel().fork().unwrap());
    let linked = command(
        &mut target,
        json!({"cmd": "insert_component", "path": "brace.mitcad", "base": base(&products)}),
    );
    // The same number and the same path as the assembly's own link.
    let named = view_of(&sheet(&main), id);
    assert_eq!(linked["component"], named["component"]);
    assert_eq!(named["source"], "brace.mitcad");

    command(
        &mut target,
        json!({"cmd": "insert_component", "path": base(&dir.join("assembly.mitcad")),
               "base": base(&products), "link": false}),
    );
    let drawn = sheet(&target);
    shows_the_brace(&drawn, id);
    let view = view_of(&drawn, id);
    assert_eq!(view["component"], Value::Null, "{view}");
    assert_eq!(view["source"], "../brace.mitcad", "{view}");

    // Opened again from its folder, and saved into the project's.
    let path = products.join("target.mitcad");
    save(&products, "target.mitcad", &target);
    let mut opened = open(&products, "target.mitcad", &main);
    shows_the_brace(&sheet(&opened), id);
    opened
        .save_file_as_previewed(
            &path,
            &dir.join("target.mitcad"),
            FileFormat::Single,
            &SaveStamp::now(),
            None,
        )
        .unwrap();
    let elsewhere = sheet(&open(&dir, "target.mitcad", &main));
    shows_the_brace(&elsewhere, id);
    assert_eq!(view_of(&elsewhere, id)["source"], "brace.mitcad");
    mitcad_model::testing::remove_temp(&dir);
}

/// A component with a linked design inside and a view of it on its own
/// drawing (mitcad#6487): saved as a design, where the design stays linked,
/// the view names that linked component; pasted new, where the copies are
/// not linked, it stays with the linked component it names.
#[test]
fn a_copied_components_view_keeps_its_linked_component() {
    let (dir, main) = project("linked-view-component");
    Project::init(&dir).unwrap();
    let mut doc = Document::new(main.kernel().fork().unwrap());
    let insert = |doc: &mut Document<MockKernel>, file: &str| {
        command(
            doc,
            json!({"cmd": "insert_component", "path": file, "base": base(&dir)}),
        )["component"]
            .clone()
    };
    insert(&mut doc, "other.mitcad");
    let (cell, placed) = doc
        .create_component(Some("Cell"), Transform::IDENTITY, true)
        .unwrap();
    let brace = insert(&mut doc, "brace.mitcad");
    command(
        &mut doc,
        json!({"cmd": "add_drawing", "component": cell, "name": "Cell", "size": "A3"}),
    );
    let id = place(&mut doc, &dir, "brace.mitcad", [120.0, 150.0]);
    assert_eq!(view_of(&sheet(&doc), id)["component"], brace);

    let designs = dir.join("designs");
    std::fs::create_dir(&designs).unwrap();
    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": cell,
               "path": base(&designs.join("cell.mitcad")), "base": base(&dir)}),
    );
    let saved = open(&designs, "cell.mitcad", &main);
    let drawn = sheet(&saved);
    shows_the_brace(&drawn, id);
    let view = view_of(&drawn, id);
    assert_eq!(view["source"], "../brace.mitcad", "{view}");
    // The brace has another number there; the view names it.
    assert_ne!(view["component"], brace, "{view}");
    let component: ComponentUid = serde_json::from_value(view["component"].clone()).unwrap();
    let link = saved
        .assembly()
        .component(component)
        .and_then(|c| c.link.as_ref())
        .unwrap_or_else(|| panic!("not linked: {view}"));
    assert_eq!(link.path, "../brace.mitcad");

    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(&mut doc, json!({"cmd": "paste_new", "occurrence": placed}));
    let pasted = sheet_of(&doc, "D2");
    shows_the_brace(&pasted, id);
    assert_eq!(view_of(&pasted, id)["component"], brace);
    mitcad_model::testing::remove_temp(&dir);
}

/// A linked view is labelled as before at any scale (mitcad#6965): its
/// sheet here has a scale of its own, and its source's is not this one's.
#[test]
fn a_linked_view_takes_no_scale_label() {
    let (dir, mut main) = project("linked-scale-label");
    let mut source = open(&dir, "brace.mitcad", &main);
    command(
        &mut source,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "scale": "1:4"}),
    );
    // On its own sheet it says so.
    assert_eq!(view_of(&sheet(&source), 2)["label"], "SCALE 1:4");
    save(&dir, "brace.mitcad", &source);
    let added = command(
        &mut main,
        json!({"cmd": "add_linked_drawing_view", "drawing": "D1", "source": "brace.mitcad",
               "source_drawing": "D1", "source_view": 2, "at": [120, 150], "scale": "1:2",
               "base": base(&dir)}),
    );
    let id = added["view"].as_u64().unwrap();
    for scale in ["1:5", "parent"] {
        command(
            &mut main,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "scale": scale}),
        );
        let drawn = sheet(&main);
        assert_ne!(view_of(&drawn, id)["broken"], true);
        assert!(texts(&drawn, id).is_empty(), "{:?}", texts(&drawn, id));
        assert_eq!(view_of(&drawn, id)["source_label"], Value::Null);
    }
    mitcad_model::testing::remove_temp(&dir);
}
