// SPDX-License-Identifier: MIT
//! Plotting of 2D drafting (mitcad#4749): a DXF file's page setups and
//! the plot style tables there are (`drafting_plot_setup`), a sheet's plot
//! settings set from a page setup or field by field in one undo step
//! (`drafting_page_setup`), a plot style table file loaded and taken out
//! (`drafting_plot_style_table`), and Export Drawing's PDF drawing a model
//! space viewport with the sheet's plot style table on its paper.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

use crate::drafting_dxf_groups::dxf;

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
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A red line 0.50 wide, 200 long, and a page setup “Check plot”: the
/// monochrome table on A4 portrait (210 by 297), fitted (flags 688: plot
/// styles, line weights, a standard scale of type 0), turned a quarter.
const PLOTTED: &str = "
    0|SECTION|2|TABLES|0|TABLE|2|LTYPE
    0|LTYPE|5|16|2|Continuous|70|0|3|Solid line|72|65|73|0|40|0
    0|ENDTAB|0|TABLE|2|LAYER
    0|LAYER|5|10|2|0|70|0|62|7|6|Continuous
    0|ENDTAB|0|ENDSEC
    0|SECTION|2|ENTITIES
    0|LINE|5|20|8|0|62|1|370|50|10|0|20|0|11|200|21|0
    0|ENDSEC
    0|SECTION|2|OBJECTS
    0|PLOTSETTINGS|5|41|100|AcDbPlotSettings|1|Check plot|2|PDF writer
    4|ISO_A4_(210.00_x_297.00_MM)|40|5|41|5|42|5|43|5|44|210|45|297
    70|688|73|1|75|0|7|monochrome.ctb
    0|ENDSEC
    0|EOF";

/// The file read as drawing D1 (one A4 landscape sheet, 297 by 210) with
/// a model space viewport of the line at 1:2 on its sheet.
fn plotted() -> Document<MockKernel> {
    let dir = unique_temp_dir("drafting-plot-4749");
    let path = dir.join("plotted.dxf");
    std::fs::write(&path, dxf(PLOTTED)).unwrap();
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": {"type": "model_space",
                           "window": {"min": [-10.0, -20.0], "max": [210.0, 20.0]},
                           "scale": 0.5},
               "at": [200, 150]}),
    );
    doc
}

/// The drawing exported as a PDF file, its text.
fn pdf(doc: &mut Document<MockKernel>, name: &str) -> String {
    let path = unique_temp_dir("drafting-plot-4749-pdf").join(name);
    command(
        doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned()
}

fn setup(doc: &Document<MockKernel>) -> Value {
    query(
        doc,
        json!({"query": "drafting_plot_setup", "drawing": "D1", "sheet": 0}),
    )
}

/// A style block of a plot style table's text.
fn style(n: usize, name: &str, color: i64, weight: u8) -> String {
    format!(
        " {n}{{\n  name=\"{name}\n  localized_name=\"{name}\n  description=\"\n  \
         color={color}\n  color_policy=1\n  physical_pen_number=0\n  \
         virtual_pen_number=0\n  screen=100\n  linepattern_size=0.5\n  linetype=31\n  \
         adaptive_linetype=TRUE\n  lineweight={weight}\n  fill_style=73\n  \
         end_style=4\n  join_style=5\n }}\n"
    )
}

/// A named plot style table as text: `Normal` and `Heavy` (red, 1.00).
fn named_table() -> String {
    let mut text = String::from(
        "description=\"Named\naci_table_available=FALSE\nscale_factor=1.0\nplot_style{\n",
    );
    text += &style(0, "Normal", -1, 0);
    text += &style(1, "Heavy", -1_023_475_712, 20);
    text += "}\n";
    text
}

#[test]
fn the_files_page_setup_plots_the_viewport_in_black_on_its_paper() {
    let mut doc = plotted();
    let answer = setup(&doc);
    assert_eq!(answer["color_dependent"], true, "{answer}");
    let setups = answer["page_setups"].as_array().unwrap();
    assert_eq!(setups.len(), 1, "{answer}");
    assert_eq!(setups[0]["name"], "Check plot");
    assert_eq!(setups[0]["style_table"], "monochrome.ctb");
    let tables = answer["tables"].as_array().unwrap();
    assert!(
        tables
            .iter()
            .any(|t| t["name"] == "monochrome.ctb" && t["builtin"] == true),
        "{answer}"
    );
    // No settings yet: the sheet plots as it is, the line in its red.
    let sheet = &answer["sheets"][0];
    assert_eq!(sheet["settings"]["style_table"], "");
    assert_eq!(sheet["page"]["scale"], 1.0);
    let before = pdf(&mut doc, "before.pdf");
    assert!(
        before.contains("[0 0 841.8898 595.2756]"),
        "not the sheet's size"
    );
    assert!(before.contains("1 0 0 RG"), "the red line is not plotted");

    // The page setup: black, turned a quarter onto A4 portrait.
    let set = command(
        &mut doc,
        json!({"cmd": "drafting_page_setup", "drawing": "D1", "sheet": 0,
               "from": "check plot"}),
    );
    assert_eq!(set["settings"]["style_table"], "monochrome.ctb", "{set}");
    assert_eq!(set["settings"]["page_setup"], "Check plot");
    assert_eq!(set["settings"]["fit"], true);
    assert_eq!(set["settings"]["quarter_turns"], 1);
    assert_eq!(set["warnings"], json!([]));
    let page = &setup(&doc)["sheets"][0]["page"];
    assert_eq!(
        (page["width"].as_f64(), page["height"].as_f64()),
        (Some(210.0), Some(297.0))
    );
    let scale = page["scale"].as_f64().unwrap();
    assert!((scale - 1.0).abs() < 1e-9, "{page}");
    let after = pdf(&mut doc, "after.pdf");
    assert!(
        after.contains("[0 0 595.2756 841.8898]"),
        "not on A4 portrait"
    );
    assert!(!after.contains("1 0 0 RG"), "the line is still red");
    assert!(after.contains("0 0 0 RG"));

    // One undo step.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(setup(&doc)["sheets"][0]["settings"]["style_table"], "");
}

#[test]
fn a_table_file_is_loaded_named_by_a_sheet_and_taken_out() {
    let mut doc = plotted();
    let path = unique_temp_dir("drafting-plot-4749-table").join("named.stb");
    std::fs::write(&path, named_table()).unwrap();
    let loaded = command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1",
               "path": path.to_str().unwrap()}),
    );
    assert_eq!(loaded["loaded"]["name"], "named.stb", "{loaded}");
    assert_eq!(loaded["loaded"]["kind"], "named");
    assert_eq!(loaded["loaded"]["styles"], 2);
    assert_eq!(loaded["tables"][0]["builtin"], false);

    // A named table in a color-dependent drawing: said in words.
    let set = command(
        &mut doc,
        json!({"cmd": "drafting_page_setup", "drawing": "D1", "sheet": 0,
               "style_table": "named.stb", "lineweights": false}),
    );
    assert_eq!(set["settings"]["style_table"], "named.stb", "{set}");
    assert_eq!(set["settings"]["lineweights"], false);
    let warning = set["warnings"][0].as_str().unwrap();
    assert!(warning.contains("named plot style table"), "{warning}");

    // Refused in words: no such table, page setup or turn.
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_page_setup", "drawing": "D1", "sheet": 0,
               "style_table": "missing.ctb"}),
    );
    assert!(e.contains("load it first"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_page_setup", "drawing": "D1", "sheet": 0, "from": "Other"}),
    );
    assert!(e.contains("no page setup"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_page_setup", "drawing": "D1", "sheet": 0,
               "quarter_turns": 4}),
    );
    assert!(e.contains("quarter_turns"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_page_setup", "drawing": "D1", "sheet": 3}),
    );
    assert!(e.contains("no sheet 3"), "{e}");

    // A file that is no table.
    let bad = unique_temp_dir("drafting-plot-4749-bad").join("bad.ctb");
    std::fs::write(&bad, "not a table").unwrap();
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1",
               "path": bad.to_str().unwrap()}),
    );
    assert!(e.contains("cannot be read as a plot style table"), "{e}");

    // Taken out; the defaults back with reset.
    let removed = command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1", "remove": "NAMED.stb"}),
    );
    assert_eq!(removed["removed"], true, "{removed}");
    assert!(
        removed["tables"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["builtin"] == true)
    );
    let reset = command(
        &mut doc,
        json!({"cmd": "drafting_page_setup", "drawing": "D1", "sheet": 0, "reset": true}),
    );
    assert_eq!(reset["settings"]["style_table"], "", "{reset}");
    assert_eq!(reset["settings"]["lineweights"], true);
}

/// A file drawn only in its model space, read with `fit_model`, plots its
/// model space on its sheet (mitcad-cli's PDF of a file, mitcad#4751);
/// read without, its sheet has no viewport and the line is not plotted.
#[test]
fn a_file_read_with_fit_model_plots_its_model_space() {
    let dir = unique_temp_dir("drafting-plot-4751-fit");
    let path = dir.join("fitted.dxf");
    std::fs::write(&path, dxf(PLOTTED)).unwrap();
    let read = |fit: bool| {
        let mut doc = Document::new(MockKernel::default());
        command(
            &mut doc,
            json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap(),
                   "fit_model": fit}),
        );
        doc
    };
    let mut fitted = read(true);
    let text = pdf(&mut fitted, "fitted.pdf");
    assert!(text.contains("1 0 0 RG"), "the red line is not plotted");
    let mut plain = read(false);
    let text = pdf(&mut plain, "plain.pdf");
    assert!(!text.contains("1 0 0 RG"), "a viewport was made unasked");
}

/// A color-dependent table whose every color is black chosen by index
/// (0xC3000000, as real tables write it) plots the red line black, and
/// one whose colors keep the indexed marker with white's bytes
/// (0xC3FFFFFF) plots it in its own red (mitcad#5035).
#[test]
fn a_table_s_black_chosen_by_index_plots_black() {
    let table = |color: i64| {
        let mut text = String::from(
            "description=\"Indexed\naci_table_available=TRUE\nscale_factor=1.0\nplot_style{\n",
        );
        for i in 0..255 {
            text += &style(i, &format!("Color_{}", i + 1), color, 0);
        }
        text += "}\n";
        text
    };
    let dir = unique_temp_dir("drafting-plot-5035-table");
    for (name, color, red) in [
        ("indexed-black.ctb", -1_023_410_176, false),
        ("indexed-own.ctb", -1_006_632_961, true),
    ] {
        let mut doc = plotted();
        let path = dir.join(name);
        std::fs::write(&path, table(color)).unwrap();
        let loaded = command(
            &mut doc,
            json!({"cmd": "drafting_plot_style_table", "drawing": "D1",
                   "path": path.to_str().unwrap()}),
        );
        assert_eq!(loaded["loaded"]["kind"], "color", "{loaded}");
        let set = command(
            &mut doc,
            json!({"cmd": "drafting_page_setup", "drawing": "D1", "sheet": 0,
                   "style_table": name}),
        );
        assert_eq!(set["warnings"], json!([]), "{set}");
        let text = pdf(&mut doc, &name.replace(".ctb", ".pdf"));
        assert_eq!(text.contains("1 0 0 RG"), red, "{name}: the line's red");
        if !red {
            assert!(text.contains("0 0 0 RG"), "{name}: the line is not black");
        }
    }
}
