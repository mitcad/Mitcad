// SPDX-License-Identifier: MIT
//! A hatch's gradient plotted (mitcad#5034): a DXF file's gradient hatch
//! on a sheet's model space viewport, Export Drawing's PDF drawing it as a
//! mesh shading clipped to its area and its SVG as an SVG gradient, and a
//! monochrome plot drawing it black.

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

/// A rectangle 100 by 50 hatched with a linear gradient from red (1) to
/// blue (5).
const GRADIENT: &str = "
    0|SECTION|2|TABLES|0|TABLE|2|LTYPE
    0|LTYPE|5|16|2|Continuous|70|0|3|Solid line|72|65|73|0|40|0
    0|ENDTAB|0|TABLE|2|LAYER
    0|LAYER|5|10|2|0|70|0|62|7|6|Continuous
    0|ENDTAB|0|ENDSEC
    0|SECTION|2|ENTITIES
    0|HATCH|5|30|8|0|100|AcDbEntity|100|AcDbHatch|10|0|20|0|30|0
    210|0|220|0|230|1|2|SOLID|70|1|71|0|91|1
    92|3|72|0|73|1|93|4|10|0|20|0|10|100|20|0|10|100|20|50|10|0|20|50
    75|1|76|1|98|0
    450|1|451|0|452|0|453|2|463|0|63|1|463|1|63|5|460|0|461|0|462|0|470|LINEAR
    0|ENDSEC
    0|EOF";

/// The file read as drawing D1 with a model space viewport of the
/// hatch at 1:1 on its sheet.
fn gradient_drawing() -> Document<MockKernel> {
    let dir = unique_temp_dir("drafting-gradient-plot-5034");
    let path = dir.join("gradient.dxf");
    std::fs::write(&path, dxf(GRADIENT)).unwrap();
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": {"type": "model_space",
                           "window": {"min": [-10.0, -10.0], "max": [110.0, 60.0]},
                           "scale": 1.0},
               "at": [150, 100]}),
    );
    doc
}

/// The drawing exported to a file of this name, its text.
fn exported(doc: &mut Document<MockKernel>, name: &str) -> String {
    let path = unique_temp_dir("drafting-gradient-plot-5034-out").join(name);
    command(
        doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned()
}

#[test]
fn a_gradient_hatch_exports_as_its_gradient_and_black_in_monochrome() {
    let mut doc = gradient_drawing();
    // The PDF: a mesh shading from red to blue, clipped to the hatch.
    let pdf = exported(&mut doc, "gradient.pdf");
    assert!(pdf.contains("/ShadingType 4"), "no mesh shading");
    assert!(pdf.contains("W* n\n/Sh0 sh"), "not clipped");
    // The SVG: a linear gradient from red to blue filling the hatch.
    let svg = exported(&mut doc, "gradient.svg");
    assert!(
        svg.contains(r#"<linearGradient id="plot-gradient-1""#),
        "{svg}"
    );
    assert!(svg.contains(r##"stop-color="#ff0000""##), "{svg}");
    assert!(svg.contains(r##"stop-color="#0000ff""##), "{svg}");
    assert!(svg.contains(r#"fill="url(#plot-gradient-1)""#), "{svg}");

    // A monochrome plot: a solid black fill, no gradient.
    command(
        &mut doc,
        json!({"cmd": "drafting_page_setup", "drawing": "D1", "sheet": 0,
               "style_table": "monochrome.ctb"}),
    );
    let pdf = exported(&mut doc, "monochrome.pdf");
    assert!(!pdf.contains("/ShadingType"), "a shading in monochrome");
    assert!(pdf.contains("q 0 0 0 rg"), "the gradient is not black");
    let svg = exported(&mut doc, "monochrome.svg");
    assert!(!svg.contains("Gradient"), "{svg}");
    assert!(svg.contains(r##"fill="#000000" fill-rule"##), "{svg}");
}
