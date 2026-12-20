// SPDX-License-Identifier: MIT
//! `export_drawing`'s `plot_warnings` (mitcad#5618): the warnings of the
//! sheets' plot settings alone (a plot style table not in the drawing),
//! which the application's Print and Plot say; also in `warnings`, and
//! left out when there are none.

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

/// A line 200 long on layer 0, in the file's model space.
const DRAWN: &str = "
    0|SECTION|2|TABLES|0|TABLE|2|LTYPE
    0|LTYPE|5|16|2|Continuous|70|0|3|Solid line|72|65|73|0|40|0
    0|ENDTAB|0|TABLE|2|LAYER
    0|LAYER|5|10|2|0|70|0|62|7|6|Continuous
    0|ENDTAB|0|ENDSEC
    0|SECTION|2|ENTITIES
    0|LINE|5|20|8|0|62|1|370|50|10|0|20|0|11|200|21|0
    0|ENDSEC
    0|EOF";

/// A color-dependent plot style table as text: every color black.
fn color_table() -> String {
    let mut text = String::from(
        "description=\"Own\naci_table_available=TRUE\nscale_factor=1.0\nplot_style{\n",
    );
    for i in 0..255 {
        text += &format!(
            " {i}{{\n  name=\"Color_{n}\n  localized_name=\"Color_{n}\n  description=\"\n  \
             color=-1023410176\n  color_policy=1\n  physical_pen_number=0\n  \
             virtual_pen_number=0\n  screen=100\n  linepattern_size=0.5\n  linetype=31\n  \
             adaptive_linetype=TRUE\n  lineweight=0\n  fill_style=73\n  \
             end_style=4\n  join_style=5\n }}\n",
            n = i + 1
        );
    }
    text += "}\n";
    text
}

/// The file read as drawing D1 with a model space viewport of the line.
fn drawn() -> Document<MockKernel> {
    let path = unique_temp_dir("drafting-plot-warnings-5618").join("drawn.dxf");
    std::fs::write(&path, dxf(DRAWN)).unwrap();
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

fn export(doc: &mut Document<MockKernel>, name: &str) -> Value {
    let path = unique_temp_dir("drafting-plot-warnings-5618-out").join(name);
    command(
        doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_str().unwrap()}),
    )
}

#[test]
fn a_plot_style_table_not_in_the_drawing_is_a_plot_warning() {
    let mut doc = drawn();
    // Without a table: no plot warning, and no `plot_warnings`.
    let plain = export(&mut doc, "plain.pdf");
    assert!(plain.get("plot_warnings").is_none(), "{plain}");

    // A table loaded, chosen for the sheet, then taken out of the drawing.
    let path = unique_temp_dir("drafting-plot-warnings-5618-table").join("own.ctb");
    std::fs::write(&path, color_table()).unwrap();
    let loaded = command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1",
               "path": path.to_str().unwrap()}),
    );
    assert_eq!(loaded["loaded"]["kind"], "color", "{loaded}");
    let set = command(
        &mut doc,
        json!({"cmd": "drafting_page_setup", "drawing": "D1", "sheet": 0,
               "style_table": "own.ctb"}),
    );
    assert_eq!(set["settings"]["style_table"], "own.ctb", "{set}");
    let removed = command(
        &mut doc,
        json!({"cmd": "drafting_plot_style_table", "drawing": "D1", "remove": "own.ctb"}),
    );
    assert_eq!(removed["removed"], true, "{removed}");

    let missing = export(&mut doc, "missing.pdf");
    let plot = missing["plot_warnings"]
        .as_array()
        .unwrap_or_else(|| panic!("no plot_warnings: {missing}"));
    assert_eq!(plot.len(), 1, "{missing}");
    let warning = plot[0].as_str().unwrap();
    assert!(warning.contains("own.ctb"), "{warning}");
    assert!(warning.contains("is not in the drawing"), "{warning}");
    // Also among all of the export's warnings, once.
    let all = missing["warnings"].as_array().unwrap();
    assert_eq!(
        all.iter().filter(|w| w.as_str() == Some(warning)).count(),
        1,
        "{missing}"
    );
}
