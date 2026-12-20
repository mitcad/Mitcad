// SPDX-License-Identifier: MIT
//! Shape fonts of 2D drafting and their substitution (mitcad#4903):
//! `drafting_font_setup` gives the font library a font folder and a font
//! map; `drafting_fonts` reports where each shape font a drawing's text
//! styles and shape file entries name comes from: found, by the map, by
//! an alternative of its family, by the default font (MitCad's own when
//! `simplex.shx` is not there) or missing, with every substitution and
//! their count. The fonts are synthetic sources written by the test.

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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A text font of one letter, A, 4 wide at height 10.
const ROMAN: &str = "*0,4,Test Roman
10,2,0,0
*65,6,ua
0A4,2,8,(4,-10),0
";

/// A Japanese big font of one character.
const BIG: &str = "*BIGFONT 1,2,081,09F,0E0,0FC
*0,4,Test Big
10,2,0,0
*08ABF,6,kan
0A0,2,8,(2,0),0
";

/// Text styles naming fonts that are there, missing ones, an outline font
/// and a shape file of a line type's shapes; the drawing in code page 932.
fn drawing() -> String {
    dxf("0|SECTION|2|HEADER|9|$DWGCODEPAGE|3|ANSI_932|0|ENDSEC
         0|SECTION|2|TABLES|0|TABLE|2|STYLE
         0|STYLE|5|30|2|Notes|70|0|40|0|41|1|3|romans.shx|4|bigfont.shx
         0|STYLE|5|31|2|Title|70|0|40|0|41|1|3|simplex
         0|STYLE|5|32|2|Labels|70|0|40|0|41|1|3|ISOCP.SHX
         0|STYLE|5|33|2|Odd|70|0|40|0|41|1|3|nofont.shx
         0|STYLE|5|34|2|Asian|70|0|40|0|41|1|3|romans.shx|4|gbcbig.shx
         0|STYLE|5|35|2|Outline|70|0|40|0|41|1|3|arial.ttf
         0|STYLE|5|36|2|ShapeFile|70|1|40|0|41|1|3|ltypeshp.shx
         0|ENDTAB|0|ENDSEC
         0|SECTION|2|ENTITIES|0|ENDSEC|0|EOF")
}

/// The entry of a font, by its name and role.
fn font<'a>(answer: &'a Value, name: &str, role: &str) -> &'a Value {
    answer["fonts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["font"] == name && f["role"] == role)
        .unwrap_or_else(|| panic!("no {role} font {name}: {answer}"))
}

// One test: the font library is the application's, shared by every
// design of the process.
#[test]
fn a_drawings_missing_fonts_are_substituted_and_reported() {
    let dir = unique_temp_dir("drafting-fonts-4903");
    let fonts = dir.join("fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    std::fs::write(fonts.join("romans.shp"), ROMAN).unwrap();
    std::fs::write(fonts.join("extfont.shp"), BIG).unwrap();
    let path = dir.join("fonts.dxf");
    std::fs::write(&path, drawing()).unwrap();
    let mut doc = Document::new(MockKernel::default());

    let setup = command(
        &mut doc,
        json!({"cmd": "drafting_font_setup",
               "folders": [fonts.to_str().unwrap(), " "],
               "map": "# mine\nisocp.shx;romans.shx\nnot a font map line\n"}),
    );
    assert_eq!(setup["mapped"], 1, "{setup}");
    assert_eq!(setup["folders"].as_array().unwrap().len(), 1, "{setup}");
    assert_eq!(setup["problems"].as_array().unwrap().len(), 1, "{setup}");
    let undo = query(&doc, json!({"query": "document"}))["undo"].clone();
    assert!(undo.is_null() || undo == "", "no undo step: {undo}");

    let imported = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    let drawing = imported["drawing"].as_str().unwrap().to_owned();
    let answer = query(&doc, json!({"query": "drafting_fonts", "drawing": drawing}));

    assert_eq!(answer["codepage"], "ANSI_932", "{answer}");
    assert_eq!(answer["encoding"], "shift_jis", "{answer}");
    assert_eq!(answer["default"], "simplex.shx", "{answer}");
    assert_eq!(answer["builtin"], "MitCad Lines", "{answer}");

    // Found, for two styles.
    let romans = font(&answer, "romans.shx", "text");
    assert_eq!(romans["by"], "found", "{romans}");
    assert_eq!(romans["substituted"], false, "{romans}");
    assert_eq!(romans["styles"], json!(["Notes", "Asian"]), "{romans}");
    assert!(romans["file"].as_str().unwrap().ends_with("romans.shp"));
    // The family's alternative, the user's map, the default font.
    let simplex = font(&answer, "simplex", "text");
    assert_eq!(
        (&simplex["by"], &simplex["used"]),
        (&json!("table"), &json!("romans.shx")),
        "{simplex}"
    );
    let isocp = font(&answer, "ISOCP.SHX", "text");
    assert_eq!(
        (&isocp["by"], &isocp["used"]),
        (&json!("map"), &json!("romans.shx")),
        "{isocp}"
    );
    let odd = font(&answer, "nofont.shx", "text");
    assert_eq!(
        (&odd["by"], &odd["used"], &odd["kind"]),
        (&json!("default"), &json!("MitCad Lines"), &json!("unicode")),
        "{odd}"
    );
    // Big fonts: an alternative of the same code page, else missing.
    let big = font(&answer, "bigfont.shx", "big");
    assert_eq!(
        (&big["by"], &big["used"], &big["kind"]),
        (&json!("table"), &json!("extfont.shx"), &json!("big")),
        "{big}"
    );
    let gbcbig = font(&answer, "gbcbig.shx", "big");
    assert_eq!(
        (&gbcbig["by"], &gbcbig["used"]),
        (&json!("missing"), &Value::Null)
    );
    // A line type's shape file has no stand-in.
    let shapes = font(&answer, "ltypeshp.shx", "shapes");
    assert_eq!(shapes["by"], "missing", "{shapes}");
    // The outline font is the application's: not listed.
    let names: Vec<&str> = answer["fonts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["font"].as_str().unwrap())
        .collect();
    assert!(!names.contains(&"arial.ttf"), "{answer}");
    assert_eq!(names.len(), 7, "{answer}");

    // Every substitution once, counted.
    assert_eq!(answer["substituted"], 6, "{answer}");
    assert_eq!(answer["missing"], 2, "{answer}");
    let substitutions = answer["substitutions"].as_array().unwrap();
    assert_eq!(substitutions.len(), 6);
    assert!(substitutions.iter().all(|s| s["substituted"] == true));

    // The default font once it is there: the missing text font takes it.
    std::fs::write(fonts.join("simplex.shp"), ROMAN).unwrap();
    command(
        &mut doc,
        json!({"cmd": "drafting_font_setup", "folders": [fonts.to_str().unwrap()]}),
    );
    let answer = query(&doc, json!({"query": "drafting_fonts", "drawing": drawing}));
    let odd = font(&answer, "nofont.shx", "text");
    assert_eq!(
        (&odd["by"], &odd["used"]),
        (&json!("default"), &json!("simplex.shx"))
    );
    // Without its map the user's ISOCP falls to its family's alternative.
    let isocp = font(&answer, "ISOCP.SHX", "text");
    assert_eq!(isocp["by"], "table", "{isocp}");
    assert_eq!(isocp["used"], "romans.shx", "{isocp}");
    // And the found simplex is no substitution any more.
    assert_eq!(font(&answer, "simplex", "text")["by"], "found");
    assert_eq!(answer["substituted"], 5, "{answer}");

    // No font folder: the library is empty again for the other tests.
    command(&mut doc, json!({"cmd": "drafting_font_setup"}));
    let _ = std::fs::remove_dir_all(&dir);
}
