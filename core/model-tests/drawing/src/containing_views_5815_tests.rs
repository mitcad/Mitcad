// SPDX-License-Identifier: MIT
//! Views of the assembly a Drawing Only design is for (mitcad#5815) on the
//! mock kernel: a schematic linked into two assemblies offers each of
//! them, by its own path, as a design that uses it; a view of one
//! assembly's drawing placed on the schematic's sheet is drawn from the
//! assembly's file, read only and without a link back to it, follows what
//! is saved there, says why while the file is gone and draws again once
//! it is back; undo and redo, and the schematic saved and opened again.
//! A design that only uses another is not offered as linked.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::expr::LengthUnit;
use mitcad_model::policy::DesignPreset;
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

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// A kernel that lists the bodies' geometry, as the linked views' tests
/// draw with.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.measures_selections.set(true);
    kernel.lists_geometry.set(true);
    kernel
}

/// An assembly: a 40 x 30 x 20 block, the schematic of `dir` linked, and a
/// drawing named `name` with a front view (1) and the text `name` on it.
fn assembly(dir: &Path, name: &str) -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "schematic.mitcad", "base": base(dir),
               "link": true}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing", "name": name, "size": "A3"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [150, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "text", "view": 1,
               "at": [140, 100], "text": name}),
    );
    doc
}

/// The folder: the schematic (Drawing Only, a drawing Wiring), and the
/// assemblies frame.mitcad and cart.mitcad that link it, each with a
/// drawing of its own name, and a design that links nothing. Returns the
/// schematic read from its file.
fn project(name: &str) -> (std::path::PathBuf, Document<MockKernel>) {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let mut schematic = Document::new_design_from_preset(
        kernel(),
        LengthUnit::Millimetre,
        DesignPreset::DrawingOnly,
    );
    command(
        &mut schematic,
        json!({"cmd": "add_drawing", "name": "Wiring", "size": "A3"}),
    );
    std::fs::write(dir.join("schematic.mitcad"), schematic.to_json()).unwrap();
    std::fs::write(dir.join("frame.mitcad"), assembly(&dir, "FRAME").to_json()).unwrap();
    std::fs::write(dir.join("cart.mitcad"), assembly(&dir, "CART").to_json()).unwrap();
    std::fs::write(
        dir.join("bracket.mitcad"),
        Document::new(kernel()).to_json(),
    )
    .unwrap();
    (dir.clone(), open(&dir, "schematic.mitcad"))
}

fn open(dir: &Path, file: &str) -> Document<MockKernel> {
    let path = dir.join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    let mut doc = Document::from_json_at(&text, &path, kernel()).unwrap();
    doc.recompute();
    doc
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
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

#[test]
fn a_schematic_shows_a_view_of_the_assembly_that_uses_it() {
    let (dir, mut schematic) = project("5815-containing");
    let own = dir.join("schematic.mitcad");

    // Both assemblies that use it, each by its own path; without its own
    // file the query lists the linked designs alone (none).
    let offered = query(
        &schematic,
        json!({"query": "linked_drawing_views", "base": base(&dir),
               "file": own.to_string_lossy()}),
    );
    let sources = offered["sources"].as_array().unwrap();
    let paths: Vec<&str> = sources
        .iter()
        .map(|s| s["source"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["cart.mitcad", "frame.mitcad"], "{offered}");
    assert!(sources.iter().all(|s| s["containing"] == true), "{offered}");
    assert_eq!(sources[1]["drawings"][0]["name"], "FRAME");
    assert_eq!(sources[1]["drawings"][0]["views"][0]["view"], 1);
    let alone = query(
        &schematic,
        json!({"query": "linked_drawing_views", "base": base(&dir)}),
    );
    assert_eq!(alone["sources"], json!([]), "{alone}");

    // Not a linked design: refused as one.
    let error = refused(
        &mut schematic,
        json!({"cmd": "add_linked_drawing_view", "drawing": "D1", "source": "frame.mitcad",
               "source_drawing": "D1", "source_view": 1, "base": base(&dir)}),
    );
    assert!(error.contains("is not a design linked"), "{error}");

    // As a design that uses it: drawn from its file.
    let added = command(
        &mut schematic,
        json!({"cmd": "add_linked_drawing_view", "drawing": "D1", "source": "frame.mitcad",
               "containing": true, "source_drawing": "D1", "source_view": 1,
               "at": [120, 150], "base": base(&dir)}),
    );
    let id = added["view"].as_u64().unwrap();
    let drawn = sheet(&schematic);
    let view = view_of(&drawn, id);
    assert_eq!(view["type"], "linked", "{view}");
    assert_eq!(view["containing"], true, "{view}");
    assert_eq!(view["source"], "frame.mitcad");
    assert_eq!(view["source_name"], "FRAME");
    assert_ne!(view["broken"], true, "{view}");
    assert!(texts(&drawn, id).iter().any(|t| t == "FRAME"), "{drawn}");
    // No link back to the assembly: the schematic stays without components.
    assert!(schematic.assembly().components.is_empty());

    // Edited and saved in the assembly: the next draw shows it.
    let mut frame = open(&dir, "frame.mitcad");
    command(
        &mut frame,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "text": "FRAME REV B"}),
    );
    std::fs::write(dir.join("frame.mitcad"), frame.to_json()).unwrap();
    let words = texts(&sheet(&schematic), id);
    assert!(words.iter().any(|t| t == "FRAME REV B"), "{words:?}");

    // The assembly's file gone: the view keeps its place and says why;
    // back, it is drawn again.
    let away = dir.join("frame.away");
    std::fs::rename(dir.join("frame.mitcad"), &away).unwrap();
    let gone = view_of(&sheet(&schematic), id);
    assert_eq!(gone["broken"], true, "{gone}");
    assert!(
        gone["error"].as_str().unwrap().contains("is not there"),
        "{gone}"
    );
    std::fs::rename(&away, dir.join("frame.mitcad")).unwrap();
    assert_ne!(view_of(&sheet(&schematic), id)["broken"], true);

    // Undo and redo.
    command(&mut schematic, json!({"cmd": "undo"}));
    assert!(sheet(&schematic)["views"].as_array().unwrap().is_empty());
    command(&mut schematic, json!({"cmd": "redo"}));
    assert_eq!(view_of(&sheet(&schematic), id)["containing"], true);

    // Saved and opened again: the same view of the same assembly.
    std::fs::write(&own, schematic.to_json()).unwrap();
    let reopened = open(&dir, "schematic.mitcad");
    let view = view_of(&sheet(&reopened), id);
    assert_eq!(view["containing"], true, "{view}");
    assert_ne!(view["broken"], true, "{view}");
    assert_eq!(
        reopened.design_preset(),
        Some(DesignPreset::DrawingOnly),
        "the schematic keeps its preset"
    );
    // The assembly still opens and works out with its schematic linked.
    let frame = open(&dir, "frame.mitcad");
    assert_eq!(frame.assembly().components.len(), 1);
    mitcad_model::testing::remove_temp(&dir);
}

/// The corners of what a linked view's groups draw as lines on the sheet:
/// `[[left, bottom], [right, top]]`.
fn line_extent(sheet: &Value, id: u64) -> [[f64; 2]; 2] {
    let group = format!("L{id}");
    let mut extent = [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]];
    for item in sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["id"] == group.as_str())
        .flat_map(|g| g["items"].as_array().unwrap().clone())
    {
        let points = item["line"]
            .as_array()
            .or_else(|| item["polyline"].as_array())
            .cloned()
            .unwrap_or_default();
        for point in points {
            for k in 0..2 {
                let v = point[k].as_f64().unwrap();
                extent[0][k] = extent[0][k].min(v);
                extent[1][k] = extent[1][k].max(v);
            }
        }
    }
    assert!(
        extent[0][0].is_finite(),
        "view {id} draws no lines: {sheet}"
    );
    extent
}

#[test]
fn a_schematics_view_of_the_assembly_follows_a_feature_edit_saved_there() {
    // mitcad#5953: the assembly's block made taller by an edit of its
    // extrusion and saved; the schematic's view of the assembly's front
    // view then draws the taller outline, as wide as before.
    let (dir, mut schematic) = project("5953-containing-edit");
    let added = command(
        &mut schematic,
        json!({"cmd": "add_linked_drawing_view", "drawing": "D1", "source": "frame.mitcad",
               "containing": true, "source_drawing": "D1", "source_view": 1,
               "at": [120, 150], "base": base(&dir)}),
    );
    let id = added["view"].as_u64().unwrap();
    let before = line_extent(&sheet(&schematic), id);
    let (width, height) = (before[1][0] - before[0][0], before[1][1] - before[0][1]);
    assert!(width > 0.0 && height > 0.0, "{before:?}");

    // The 20 mm extrusion edited to 35 mm in the assembly and saved.
    let mut frame = open(&dir, "frame.mitcad");
    command(
        &mut frame,
        json!({"cmd": "edit_feature", "uid": "F2", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": R}],
               "extent": {"type": "distance", "distance": 35}, "operation": "new_body"}}),
    );
    std::fs::write(dir.join("frame.mitcad"), frame.to_json()).unwrap();

    let drawn = sheet(&schematic);
    assert_ne!(view_of(&drawn, id)["broken"], true, "{drawn}");
    let after = line_extent(&drawn, id);
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6 * b.abs().max(1.0);
    assert!(
        near(after[1][0] - after[0][0], width),
        "as wide as before: {before:?} {after:?}"
    );
    assert!(
        near((after[1][1] - after[0][1]) * 20.0, height * 35.0),
        "35 / 20 as high as before: {before:?} {after:?}"
    );
    // The schematic itself still holds no model geometry.
    assert!(schematic.assembly().components.is_empty());
    mitcad_model::testing::remove_temp(&dir);
}
