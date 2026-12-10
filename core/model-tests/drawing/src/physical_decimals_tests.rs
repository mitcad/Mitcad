// SPDX-License-Identifier: MIT
//! The design's decimals of masses, areas and volumes (mitcad#3189) on the
//! mock kernel: `set_physical_decimals` and its query, undo and the file;
//! the `properties` answer's `decimals`; the title block's mass (worked
//! out, a stored number, a stored text as written, none without a
//! material), a computed volume field and the exported sheet with them;
//! area and volume parameters in a title field and a parts list's Mass
//! column, on the sheet and exported (mitcad#3370).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drawing::DecimalSeparator;
use mitcad_model::ids::ComponentUid;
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

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn decimals(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "physical_decimals"}))["decimals"].clone()
}

/// A 40 × 30 × 20 mm block with a drawing on the ISO template; the mock
/// kernel measures it (the title block's mass) and gives the physical
/// properties of its box (the `properties` query).
fn templated() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    doc.kernel().physical.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "height", "value": "20 mm"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": "height"}, "operation": "new_body"}},
        ]),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "template": "iso"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [150, 150], "scale": "1:2"}),
    );
    doc
}

/// A title block field's text on the first sheet, by its label.
fn field(doc: &Document<MockKernel>, label: &str) -> String {
    let answer = query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0, "title": "Bracket"}),
    );
    answer["sheets"][0]["title_fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["label"] == label)
        .unwrap_or_else(|| panic!("no field {label}: {answer}"))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn set_decimals(doc: &mut Document<MockKernel>, decimals: Value) {
    command(
        doc,
        json!({"cmd": "set_physical_decimals", "decimals": decimals}),
    );
}

/// A number's decimals in a text "<number> <unit>".
fn decimals_of(text: &str) -> usize {
    let number = text.split(' ').next().unwrap_or_default();
    number.split_once('.').map_or(0, |(_, d)| d.len())
}

#[test]
fn the_decimals_are_the_designs_with_undo_and_the_file() {
    let mut doc = templated();
    // Automatic at first, as in every design saved before.
    assert_eq!(decimals(&doc), Value::Null);
    assert!(
        query(&doc, json!({"query": "properties"}))
            .get("decimals")
            .is_none()
    );
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(file.get("physical_decimals").is_none());

    let answer = command(
        &mut doc,
        json!({"cmd": "set_physical_decimals", "decimals": 2}),
    );
    // Its answer's own field (beside every command's `error` and
    // `recomputed`).
    assert_eq!(answer["decimals"], 2);
    assert_eq!(decimals(&doc), 2);
    assert_eq!(undo_label(&doc), "Physical Properties Precision");
    // Physical Properties is told them.
    assert_eq!(query(&doc, json!({"query": "properties"}))["decimals"], 2);
    // One step to undo and redo; the same again is no step: one undo
    // then goes back past the first.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(decimals(&doc), Value::Null);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(decimals(&doc), 2);
    set_decimals(&mut doc, json!(2));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(decimals(&doc), Value::Null);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(decimals(&doc), 2);

    // Kept in the file and read back.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["physical_decimals"], 2);
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.physical_decimals(), Some(2));
    assert_eq!(loaded.to_json(), saved);

    // Refused beyond 6, in words; a damaged file is refused.
    let error = refused(
        &mut doc,
        json!({"cmd": "set_physical_decimals", "decimals": 7}),
    );
    assert!(error.contains("0 to 6 decimals"), "{error}");
    assert_eq!(decimals(&doc), 2);
    let bad = saved.replace("\"physical_decimals\": 2", "\"physical_decimals\": 9");
    assert_ne!(bad, saved);
    assert!(Document::from_json(&bad, MockKernel::default()).is_err());

    // Back to automatic: left out of the file.
    set_decimals(&mut doc, Value::Null);
    assert_eq!(decimals(&doc), Value::Null);
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(file.get("physical_decimals").is_none());
    // Every value of 0 to 6 is taken.
    for n in 0..=6 {
        set_decimals(&mut doc, json!(n));
        assert_eq!(decimals(&doc), n);
    }
}

#[test]
fn the_title_blocks_mass_takes_the_designs_decimals() {
    let mut doc = templated();
    // No material: no mass, with or without decimals (mitcad#1817).
    set_decimals(&mut doc, json!(2));
    assert_eq!(field(&doc, "MASS"), "");
    set_decimals(&mut doc, Value::Null);
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": "steel"}),
    );
    // Worked out from the bodies: automatic as before, then with exactly
    // two decimals of the same number in the same unit.
    let automatic = field(&doc, "MASS");
    let (number, unit) = automatic.split_once(' ').unwrap();
    assert_eq!(unit, "kg");
    let kg: f64 = number.parse().unwrap();
    set_decimals(&mut doc, json!(2));
    assert_eq!(field(&doc, "MASS"), format!("{kg:.2} kg"));

    // A stored Mass is still preferred, with the decimals: 1.23648 kg
    // reads 1.24 kg, 1.2 kg 1.20 kg.
    let stored = |doc: &mut Document<MockKernel>, value: Value| {
        command(
            doc,
            json!({"cmd": "set_property", "owner": "C0", "set": "Physical", "key": "Mass",
                   "type": "mass", "value": value}),
        );
    };
    stored(&mut doc, json!(1.23648));
    assert_eq!(field(&doc, "MASS"), "1.24 kg");
    stored(&mut doc, json!(1.2));
    assert_eq!(field(&doc, "MASS"), "1.20 kg");
    set_decimals(&mut doc, json!(0));
    assert_eq!(field(&doc, "MASS"), "1 kg");
    // Automatic: the text of before.
    set_decimals(&mut doc, Value::Null);
    assert_eq!(field(&doc, "MASS"), "1.2 kg");
    set_decimals(&mut doc, json!(2));

    // A weighed mass stored as text is shown as written.
    command(
        &mut doc,
        json!({"cmd": "remove_property", "owner": "C0", "set": "Physical", "key": "Mass"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C0", "set": "Physical", "key": "Mass",
               "value": "1.236482 kg (weighed)"}),
    );
    assert_eq!(field(&doc, "MASS"), "1.236482 kg (weighed)");

    // The values themselves do not change.
    let mass = query(&doc, json!({"query": "properties"}))["total"]["mass"]
        .as_f64()
        .unwrap();
    assert!((mass - kg).abs() < 1e-3, "{mass} {kg}");
}

#[test]
fn a_title_fields_volume_takes_the_designs_decimals() {
    let mut doc = templated();
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": "steel"}),
    );
    // A field naming the computed Volume: the same unit, the same value
    // rounded to exactly the decimals.
    let automatic = doc
        .component_property_for_title(ComponentUid::ROOT, "Volume", DecimalSeparator::Point)
        .unwrap();
    assert_eq!(
        Some(automatic.clone()),
        doc.component_property_of(ComponentUid::ROOT, None, "Volume")
    );
    set_decimals(&mut doc, json!(3));
    let titled = doc
        .component_property_for_title(ComponentUid::ROOT, "Volume", DecimalSeparator::Point)
        .unwrap();
    let (number, unit) = automatic.split_once(' ').unwrap();
    let value: f64 = number.parse().unwrap();
    assert_eq!(titled, format!("{value:.3} {unit}"));
    assert_eq!(decimals_of(&titled), 3);
    // A drawing with a decimal comma (mitcad#4118): the same number with a
    // comma.
    assert_eq!(
        doc.component_property_for_title(ComponentUid::ROOT, "Volume", DecimalSeparator::Comma)
            .unwrap(),
        format!("{value:.3} {unit}").replace('.', ",")
    );
    // A text property is untouched, with a decimal comma too.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C0", "set": "Identity", "key": "Customer",
               "value": "1.23456"}),
    );
    for separator in [DecimalSeparator::Point, DecimalSeparator::Comma] {
        assert_eq!(
            doc.component_property_for_title(ComponentUid::ROOT, "Customer", separator)
                .as_deref(),
            Some("1.23456")
        );
    }
}

#[test]
fn the_exported_sheet_reads_as_the_sheet() {
    let mut doc = templated();
    set_decimals(&mut doc, json!(2));
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C0", "set": "Physical", "key": "Mass",
               "type": "mass", "value": 1.23648}),
    );
    assert_eq!(field(&doc, "MASS"), "1.24 kg");
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("physical-decimals-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["sheet.svg", "sheet.dxf"] {
        let path = dir.join(name);
        command(
            &mut doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy(),
                   "title": "Bracket"}),
        );
        let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
        assert!(text.contains("1.24 kg"), "{name}");
        assert!(!text.contains("1.23648"), "{name}");
    }
}

/// The texts drawn on a drawing's first sheet (a parts list's cells, the
/// title block's fields).
fn sheet_texts(doc: &Document<MockKernel>) -> Vec<String> {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0}),
    )["sheets"][0]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect()
}

/// A drawing exported as SVG and DXF, each file's text (mitcad#3370).
fn exported(doc: &mut Document<MockKernel>, folder: &str) -> Vec<(&'static str, String)> {
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("{folder}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    ["sheet.svg", "sheet.dxf"]
        .into_iter()
        .map(|name| {
            let path = dir.join(name);
            command(
                doc,
                json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy(),
                       "title": "Bracket"}),
            );
            let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
            (name, text)
        })
        .collect()
}

#[test]
fn a_title_fields_area_or_volume_parameter_takes_the_designs_decimals() {
    let mut doc = templated();
    // A volume of 1.23648 and an area of 2.6 in the units they are shown
    // in, and a length that keeps its text (as `height`, 20 mm).
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "Capacity", "expression": "1.23648 cm^3", "unit": "cm^3"},
            {"cmd": "add_parameter", "name": "Face", "expression": "2.6 cm^2", "unit": "cm^2"},
            {"cmd": "add_parameter", "name": "Gap", "expression": "2.34567 mm"},
        ]),
    );
    // The TITLE field refers to them, as the title block editor sends it.
    let sheet = query(
        &doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0}),
    )["sheets"][0]
        .clone();
    let mut layout = sheet["title_block_layout"].clone();
    for f in layout["fields"].as_array_mut().unwrap() {
        if f["label"] == "TITLE" {
            f["text"] = json!("V={param:Capacity} A={param:Face} G={param:Gap} H={param:height}");
        }
    }
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": layout}),
    );
    // Automatic, as in every design saved before: the texts of before.
    let automatic = "V=1.23648 cm^3 A=2.6 cm^2 G=2.34567 mm H=20 mm";
    assert_eq!(field(&doc, "TITLE"), automatic);
    // Two decimals: the area and the volume with exactly two, rounded in
    // their units; the lengths as they were.
    set_decimals(&mut doc, json!(2));
    assert_eq!(
        field(&doc, "TITLE"),
        "V=1.24 cm^3 A=2.60 cm^2 G=2.34567 mm H=20 mm"
    );
    set_decimals(&mut doc, json!(0));
    assert_eq!(
        field(&doc, "TITLE"),
        "V=1 cm^3 A=3 cm^2 G=2.34567 mm H=20 mm"
    );
    // The parameter's value itself does not change.
    set_decimals(&mut doc, json!(2));
    let parameters = doc.parameters();
    let capacity = parameters
        .get(parameters.find("Capacity").unwrap())
        .unwrap();
    assert!((capacity.value_in_unit() - 1.23648).abs() < 1e-9);
    // The exported drawing reads as the sheet.
    for (name, text) in exported(&mut doc, "physical-decimals-parameter") {
        assert!(text.contains("V=1.24 cm"), "{name}");
        assert!(text.contains("A=2.60 cm"), "{name}");
        assert!(text.contains("G=2.34567 mm"), "{name}");
        assert!(!text.contains("1.23648"), "{name}");
    }
    // Back to automatic: the texts of before.
    set_decimals(&mut doc, Value::Null);
    assert_eq!(field(&doc, "TITLE"), automatic);
}

/// A design with one component, Plate (a 40 × 30 × 5 mm block), and a
/// drawing of it on the ISO template with a top view and a parts list
/// whose columns are the item, the name, the quantity and the mass; the
/// parts list's id.
fn listed() -> (Document<MockKernel>, u64) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate"}),
    );
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "template": "iso"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    let list = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [300, 280], "table": {"columns": ["item", "name", "quantity", "Mass"]}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    (doc, list)
}

#[test]
fn a_parts_lists_mass_takes_the_designs_decimals() {
    let (mut doc, _) = listed();
    let stored = |doc: &mut Document<MockKernel>, value: Value| {
        command(
            doc,
            json!({"cmd": "set_property", "owner": "Plate", "set": "Physical", "key": "Mass",
                   "type": "mass", "value": value}),
        );
    };
    stored(&mut doc, json!(1.2));
    // Automatic, as in every design saved before: the text of before.
    let texts = sheet_texts(&doc);
    assert!(texts.iter().any(|t| t == "1.2 kg"), "{texts:?}");
    // Two decimals: 1.2 kg reads 1.20 kg, 1.23648 kg 1.24 kg.
    set_decimals(&mut doc, json!(2));
    let texts = sheet_texts(&doc);
    assert!(texts.iter().any(|t| t == "1.20 kg"), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "1.2 kg"), "{texts:?}");
    stored(&mut doc, json!(1.23648));
    let texts = sheet_texts(&doc);
    assert!(texts.iter().any(|t| t == "1.24 kg"), "{texts:?}");
    // The exported drawing reads as the sheet.
    stored(&mut doc, json!(1.2));
    for (name, text) in exported(&mut doc, "physical-decimals-parts-list") {
        assert!(text.contains("1.20 kg"), "{name}");
    }
    // Back to automatic: the text of before.
    set_decimals(&mut doc, Value::Null);
    let texts = sheet_texts(&doc);
    assert!(texts.iter().any(|t| t == "1.2 kg"), "{texts:?}");

    // A weighed mass stored as text is reproduced as written.
    set_decimals(&mut doc, json!(2));
    command(
        &mut doc,
        json!({"cmd": "remove_property", "owner": "Plate", "set": "Physical", "key": "Mass"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "Plate", "set": "Physical", "key": "Mass",
               "value": "1.236482 kg (weighed)"}),
    );
    let texts = sheet_texts(&doc);
    assert!(
        texts.iter().any(|t| t == "1.236482 kg (weighed)"),
        "{texts:?}"
    );
}
