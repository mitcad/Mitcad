// SPDX-License-Identifier: MIT
//! `drafting_layers` lists a complex line type's shapes and texts
//! (mitcad#5015): each element's kind, its shape number or text, the text
//! style or shape file it is drawn in, its scale, rotation and offset,
//! beside the line type's dash pattern.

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

/// A gas line: a dash, the text GAS in the style LT, and shape 65 of
/// MitCad's own shape file turned a quarter, a line drawn with it.
fn gas_line() -> String {
    dxf("0|SECTION|2|TABLES|0|TABLE|2|STYLE
         0|STYLE|5|11|2|LTSHAPES|70|1|40|0|41|1|50|0|71|0|42|2.5|3|mitcad-lines.shx|4|
         0|STYLE|5|12|2|LT|70|0|40|0|41|1|50|0|71|0|42|2.5|3|txt|4|
         0|ENDTAB|0|TABLE|2|LTYPE
         0|LTYPE|5|14|2|GAS|70|0|3|Gas line ---- GAS ----|72|65|73|3|40|30
         49|10|74|0
         49|-10|74|2|75|0|340|12|46|2.5|50|0|44|1|45|-1.3|9|GAS
         49|-10|74|5|75|65|340|11|46|3|50|90|44|5|45|0
         0|ENDTAB|0|ENDSEC
         0|SECTION|2|ENTITIES
         0|LINE|5|30|8|0|6|GAS|10|0|20|0|11|300|21|0
         0|ENDSEC|0|EOF")
}

fn near(a: &Value, b: f64) -> bool {
    a.as_f64().is_some_and(|a| (a - b).abs() < 1e-9)
}

#[test]
fn the_layers_query_lists_a_line_type_s_shapes_and_texts() {
    let dir = unique_temp_dir("mitcad-linetype-elements-5015");
    let path = dir.join("gas.dxf");
    std::fs::write(&path, gas_line()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let imported = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    let drawing = imported["drawing"].as_str().unwrap().to_owned();
    let answer = query(
        &doc,
        json!({"query": "drafting_layers", "drawing": drawing}),
    );

    let gas = answer["linetypes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["name"] == "GAS")
        .unwrap_or_else(|| panic!("no GAS line type: {answer}"));
    assert_eq!(gas["pattern"], json!([10.0, -10.0, -10.0]), "{gas}");
    let elements = gas["elements"].as_array().unwrap();
    assert_eq!(elements.len(), 2, "{gas}");

    let text = &elements[0];
    assert_eq!(text["kind"], "text", "{text}");
    assert_eq!(text["text"], "GAS", "{text}");
    assert_eq!(text["style"], "LT", "{text}");
    assert_eq!(text["dash"], 1, "{text}");
    assert!(near(&text["scale"], 2.5), "{text}");
    assert!(near(&text["rotation"], 0.0), "{text}");
    assert_eq!(text["absolute"], false, "{text}");
    assert!(near(&text["offset"][0], 1.0), "{text}");
    assert!(near(&text["offset"][1], -1.3), "{text}");

    let shape = &elements[1];
    assert_eq!(shape["kind"], "shape", "{shape}");
    assert_eq!(shape["shape"], 65, "{shape}");
    assert_eq!(shape["font"], "mitcad-lines.shx", "{shape}");
    assert_eq!(shape["dash"], 2, "{shape}");
    assert!(near(&shape["scale"], 3.0), "{shape}");
    assert!(
        near(&shape["rotation"], std::f64::consts::FRAC_PI_2),
        "{shape}"
    );
    assert_eq!(shape["absolute"], true, "{shape}");
    assert!(near(&shape["offset"][0], 5.0), "{shape}");

    // A simple line type has none.
    let continuous = answer["linetypes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["name"] == "Continuous" || l["name"] == "CONTINUOUS");
    if let Some(c) = continuous {
        assert_eq!(c["elements"], json!([]), "{c}");
    }
}
