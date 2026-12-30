// SPDX-License-Identifier: MIT
//! Plot style tables and named plot styles of 2D drafting (mitcad#5225):
//! a color-dependent table made and edited in the drawing
//! (`drafting_plot_style_table` `create`, `edit`), written as a `.ctb`
//! file and loaded back (`save`, `path`), plotted by a sheet; the drawing
//! converted to named plot styles and back (`drafting_plot_style_mode`),
//! a layer's named style (`drafting_edit_layer` `plot_style`) plotted,
//! the current plot style (`drafting_current_plot_style`), a sheet shown
//! with its plot styles (`drafting_page_setup` `display_plot_styles`),
//! and the named drawing written as DXF r2000 and r2018 and read back.
//! With `MITCAD_DXF_PROBE_DIR` set, those files are also written to its
//! `5225/` folder with a `manifest.tsv` (file, version, holds) for the
//! strict reader's probe.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::dxf::read_file;
use mitcad_model::drafting::plot::color_dependent;
use mitcad_model::drafting::plot::names::style_name;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(answer) => panic!("{command} answered {answer}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let text = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&text).unwrap()
}

/// D1 (A3) with a red line (layer 0 made red) in its model space, typed
/// on the command line, and a model space viewport of it on its sheet.
fn drawn() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "0", "color": 1}),
    );
    for text in ["line", "10,20", "@40,0"] {
        command(
            &mut doc,
            json!({"cmd": "drafting_command_line", "drawing": "D1",
                   "input": {"input": "text", "text": text}}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "enter"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": {"type": "model_space",
                           "window": {"min": [0.0, 0.0], "max": [60.0, 40.0]},
                           "scale": 1.0},
               "at": [200, 150]}),
    );
    doc
}

/// The drawing exported as a PDF file, its text.
fn pdf(doc: &mut Document<MockKernel>, name: &str) -> String {
    let path = unique_temp_dir("drafting-plot-5225-pdf").join(name);
    command(
        doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned()
}

fn setup(doc: &Document<MockKernel>, more: Value) -> Value {
    let mut q = json!({"query": "drafting_plot_setup", "drawing": "D1", "sheet": 0});
    for (key, value) in more.as_object().unwrap() {
        q[key] = value.clone();
    }
    query(doc, q)
}

/// Layer 0 of the drawing's layer list.
fn layer_zero(doc: &Document<MockKernel>) -> Value {
    let answer = query(doc, json!({"query": "drafting_layers", "drawing": "D1"}));
    answer["layers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["name"] == "0")
        .cloned()
        .unwrap()
}

#[test]
fn a_table_made_in_the_drawing_is_plotted_written_and_loaded_back() {
    let mut doc = drawn();
    let made = command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1",
               "create": {"name": "pens", "kind": "color", "description": "Pens"},
               "edit": {"styles": [{"style": 1, "color": "#0000ff", "lineweight": 0.5}]}}),
    );
    assert_eq!(made["created"]["name"], "pens.ctb", "{made}");
    assert_eq!(made["created"]["styles"], 255);
    assert_eq!(made["edited"]["styles"][0]["color"], "#0000ff");
    assert_eq!(made["edited"]["styles"][0]["lineweight"], 0.5);
    assert_eq!(made["edited"]["styles"][1]["color"], "object");
    // The sheet plots with it: the red line blue.
    let set = command(
        &mut doc,
        json!({"cmd": "drafting_page_setup", "drawing": "D1", "sheet": 0,
               "style_table": "pens.ctb", "display_plot_styles": true}),
    );
    assert_eq!(set["settings"]["display_plot_styles"], true, "{set}");
    let text = pdf(&mut doc, "pens.pdf");
    assert!(text.contains("0 0 1 RG"), "the line is not blue");
    assert!(!text.contains("1 0 0 RG"), "the line is still red");
    // Its styles whole, by the query.
    let answer = setup(&doc, json!({"table": "pens.ctb"}));
    assert_eq!(answer["table"]["kind"], "color", "{answer}");
    assert_eq!(answer["table"]["styles"][0]["name"], "Color_1");
    // Each style's color, for the editor's swatches (mitcad#5328): 7, the
    // ink, white.
    assert_eq!(answer["table"]["styles"].as_array().unwrap().len(), 255);
    assert_eq!(answer["table"]["styles"][0]["index_rgb"], "#ff0000");
    assert_eq!(answer["table"]["styles"][6]["index_rgb"], "#ffffff");
    assert_eq!(answer["table"]["styles"][254]["index_rgb"], "#ffffff");
    assert_eq!(answer["sheets"][0]["settings"]["display_plot_styles"], true);

    // Written as a .ctb file and loaded back under its name.
    let dir = unique_temp_dir("drafting-plot-5225-table");
    let path = dir.join("pens.ctb");
    let saved = command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1", "table": "pens.ctb",
               "save": path.to_str().unwrap()}),
    );
    assert_eq!(saved["saved"], path.to_str().unwrap(), "{saved}");
    let loaded = command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1",
               "path": path.to_str().unwrap()}),
    );
    assert_eq!(loaded["loaded"]["name"], "pens.ctb", "{loaded}");
    assert_eq!(loaded["loaded"]["kind"], "color");
    let back = setup(&doc, json!({"table": "pens.ctb"}));
    assert_eq!(back["table"], answer["table"]);
    // MitCad's own table is edited as the drawing's copy.
    let copy = command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1", "table": "monochrome.ctb",
               "edit": {"description": "Ours"}}),
    );
    assert_eq!(copy["edited"]["description"], "Ours", "{copy}");

    // Refused in words, nothing changed.
    let wrong = dir.join("pens.stb");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1", "table": "pens.ctb",
               "save": wrong.to_str().unwrap()}),
    );
    assert!(e.contains(".ctb"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1", "table": "pens.ctb",
               "edit": {"add": ["Thick"]}}),
    );
    assert!(e.contains("color-dependent"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1",
               "create": {"name": "pens", "kind": "color"}}),
    );
    assert!(e.contains("already"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1", "edit": {}}),
    );
    assert!(e.contains("table"), "{e}");
    // A named style needs a named drawing.
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_current_plot_style", "drawing": "D1", "style": "Thick"}),
    );
    assert!(e.contains("color-dependent"), "{e}");
}

#[test]
fn a_drawing_converted_to_named_plot_styles_plots_its_layers_styles() {
    let mut doc = drawn();
    command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1",
               "create": {"name": "pens", "kind": "color"},
               "edit": {"styles": [{"style": 1, "color": "#0000ff"}]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_page_setup", "drawing": "D1", "sheet": 0,
               "style_table": "pens.ctb"}),
    );
    // Named needs a color-dependent table.
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_plot_style_mode", "drawing": "D1", "mode": "named"}),
    );
    assert!(e.contains("color-dependent"), "{e}");
    let named = command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_mode", "drawing": "D1", "mode": "named",
               "table": "pens.ctb"}),
    );
    assert_eq!(named["color_dependent"], false, "{named}");
    assert_eq!(named["table"], "pens.stb");
    assert_eq!(named["layers"], 1);
    assert_eq!(named["sheets"], 1);
    // The layer takes its color's style; the sheet the named table.
    assert_eq!(layer_zero(&doc)["plot_style"], "Color_1");
    let answer = setup(&doc, json!({}));
    assert_eq!(answer["sheets"][0]["settings"]["style_table"], "pens.stb");
    assert_eq!(answer["color_dependent"], false);
    assert!(
        answer["plot_styles"]
            .as_array()
            .unwrap()
            .contains(&json!("Color_1")),
        "{answer}"
    );
    assert!(pdf(&mut doc, "named.pdf").contains("0 0 1 RG"));

    // A style of its own, green, given to the layer.
    command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1", "table": "pens.stb",
               "edit": {"add": ["Thick"],
                        "styles": [{"style": "Thick", "color": "#00ff00"}]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "0",
               "plot_style": "Thick"}),
    );
    assert_eq!(layer_zero(&doc)["plot_style"], "Thick");
    let text = pdf(&mut doc, "thick.pdf");
    assert!(
        text.contains("0 1 0 RG"),
        "the layer's style is not plotted"
    );
    // The current plot style new entities take.
    let current = command(
        &mut doc,
        json!({"cmd": "drafting_current_plot_style", "drawing": "D1", "style": "thick"}),
    );
    assert_eq!(current["style"], "Thick", "{current}");
    assert_eq!(setup(&doc, json!({}))["current_plot_style"], "Thick");

    // Written as DXF r2000 and r2018 and read back: named, the layer's
    // style by its name.
    let dir = unique_temp_dir("drafting-plot-5225-dxf");
    let probe =
        std::env::var_os("MITCAD_DXF_PROBE_DIR").map(|d| std::path::PathBuf::from(d).join("5225"));
    let mut manifest = String::from("file\tversion\tholds\n");
    for version in ["r2000", "r2018"] {
        let path = dir.join(format!("named-{version}.dxf"));
        command(
            &mut doc,
            json!({"cmd": "drafting_export_dxf", "drawing": "D1",
                   "path": path.to_str().unwrap(), "version": version}),
        );
        let back = read_file(&path).unwrap().drafting;
        assert!(!color_dependent(&back.header), "{version}");
        let layer = back.tables.layers.by_name("0").unwrap();
        assert_eq!(
            style_name(&back, layer.plot_style).as_deref(),
            Some("Thick"),
            "{version}"
        );
        if let Some(probe) = &probe {
            let folder = probe.join(version);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::copy(&path, folder.join("plot-styles.dxf")).unwrap();
            manifest += &format!(
                "{version}/plot-styles.dxf\t{version}\tnamed plot styles, a layer's style\n"
            );
        }
    }
    if let Some(probe) = &probe {
        std::fs::write(probe.join("manifest.tsv"), manifest).unwrap();
    }

    // Back to color-dependent: the names dropped, the sheet monochrome.
    let color = command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_mode", "drawing": "D1", "mode": "color",
               "table": "monochrome.ctb"}),
    );
    assert_eq!(color["color_dependent"], true, "{color}");
    assert_eq!(layer_zero(&doc)["plot_style"], "");
    let answer = setup(&doc, json!({}));
    assert_eq!(
        answer["sheets"][0]["settings"]["style_table"],
        "monochrome.ctb"
    );
    assert_eq!(answer["current_plot_style"], "ByLayer");
    let text = pdf(&mut doc, "monochrome.pdf");
    assert!(text.contains("0 0 0 RG") && !text.contains("0 1 0 RG"));
    // Converted again: refused. One undo step: named again.
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_plot_style_mode", "drawing": "D1", "mode": "color"}),
    );
    assert!(e.contains("already"), "{e}");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(setup(&doc, json!({}))["color_dependent"], false);
    assert_eq!(layer_zero(&doc)["plot_style"], "Thick");
}

/// The sheet panel's Load… (mitcad#5225): a table file loaded and taken
/// by the sheet in one undo step; a table made for a sheet the same.
#[test]
fn a_table_loaded_for_a_sheet_is_one_undo_step() {
    let mut doc = drawn();
    let dir = unique_temp_dir("drafting-plot-5225-load");
    let path = dir.join("ink.ctb");
    command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1",
               "create": {"name": "ink", "kind": "color"},
               "edit": {"styles": [{"style": 1, "color": "#000000"}]},
               "save": path.to_str().unwrap()}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1", "remove": "ink.ctb"}),
    );
    let loaded = command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1",
               "path": path.to_str().unwrap(), "sheet": 0}),
    );
    assert_eq!(loaded["loaded"]["name"], "ink.ctb", "{loaded}");
    assert_eq!(loaded["sheet"], 0);
    assert_eq!(loaded["settings"]["style_table"], "ink.ctb");
    assert_eq!(loaded["warnings"], json!([]));
    assert_eq!(
        setup(&doc, json!({}))["sheets"][0]["settings"]["style_table"],
        "ink.ctb"
    );
    let text = pdf(&mut doc, "ink.pdf");
    assert!(text.contains("0 0 0 RG") && !text.contains("1 0 0 RG"));
    // One undo step takes both back.
    command(&mut doc, json!({"cmd": "undo"}));
    let answer = setup(&doc, json!({}));
    assert_eq!(answer["sheets"][0]["settings"]["style_table"], "");
    assert!(
        answer["tables"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["name"] != "ink.ctb"),
        "{answer}"
    );
    // A named table made for the sheet: plotted with, with the warning
    // that the drawing plots by color.
    let made = command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1",
               "create": {"name": "office", "kind": "named"}, "sheet": 0}),
    );
    assert_eq!(made["settings"]["style_table"], "office.stb", "{made}");
    assert_eq!(made["warnings"].as_array().unwrap().len(), 1, "{made}");
    // A sheet without a table loaded or made, or a sheet not there:
    // refused.
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1", "table": "office.stb",
               "edit": {"add": ["Thick"]}, "sheet": 0}),
    );
    assert!(e.contains("sheet"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1",
               "create": {"name": "other", "kind": "named"}, "sheet": 4}),
    );
    assert!(e.contains("no sheet"), "{e}");
    // The sheet's table taken out of the drawing: the plot says so.
    command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1",
               "path": path.to_str().unwrap(), "sheet": 0}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1", "remove": "ink.ctb"}),
    );
    let plotted = command(
        &mut doc,
        json!({"cmd": "export_drawing", "drawing": "D1",
               "path": dir.join("missing.pdf").to_str().unwrap()}),
    );
    let said = plotted["plot_warnings"].as_array().unwrap();
    assert_eq!(said.len(), 1, "{plotted}");
    assert!(said[0].as_str().unwrap().contains("ink.ctb"), "{plotted}");
}
