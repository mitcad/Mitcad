// SPDX-License-Identifier: MIT
//! Number formats of property values (mitcad#4791) on the mock kernel: a
//! stored length with its own decimals (`set_property`'s `decimals`) shows
//! them in Property Sets, the Build tab's bill of materials, a drawing's
//! parts list and a `{Key}` reference, while other lengths show as before;
//! the design's Thousands separator (`set_thousands_separator`) groups a
//! mass of 1234.5 kg with the design's 3 decimals as `1,234.500 kg`, and
//! as `1.234,500 kg` in a drawing with a decimal comma, while the value
//! edited and the bill of materials' CSV texts stay ungrouped; both are
//! undo steps and kept in the file; designs without them read as before.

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

/// A property of a component as Property Sets shows it.
fn shown(doc: &Document<MockKernel>, component: &str, key: &str) -> Value {
    let levels = query(
        doc,
        json!({"query": "property_sets", "component": component, "computed": true}),
    );
    levels["levels"][0]["sets"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["properties"].as_array().unwrap().clone())
        .find(|p| p["key"] == key)
        .unwrap_or_else(|| panic!("no {key}: {levels}"))
}

/// Plate's row of the Build tab's bill of materials with these columns.
fn bom_row(doc: &Document<MockKernel>, keys: &[&str]) -> Value {
    let rows = query(doc, json!({"query": "parts_list", "properties": keys}))["rows"].clone();
    rows.as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "Plate")
        .unwrap_or_else(|| panic!("no Plate: {rows}"))
        .clone()
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0, "title": "Bracket"}),
    )["sheets"][0]
        .clone()
}

/// The texts drawn on the first sheet (its parts list's cells among them).
fn texts(doc: &Document<MockKernel>) -> Vec<String> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect()
}

/// A title block field's text, by its label.
fn field(doc: &Document<MockKernel>, label: &str) -> String {
    let s = sheet(doc);
    s["title_fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["label"] == label)
        .unwrap_or_else(|| panic!("no field {label}: {}", s["title_fields"]))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// A design with one component, Plate (C1, a 40 × 30 × 5 mm block): its
/// stored Mass 1234.5 kg, a Gauge of 12.46 mm with one decimal of its
/// own, a Width of 12.46 mm without, a Weight `{Mass}` and a Size
/// `{Gauge}`; the design's own stored Mass 1234.5 kg (the title block's
/// MASS); a drawing on the ISO template with a parts list of the item,
/// the name, the quantity, the mass, the gauge and the width.
fn listed() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    // The `properties` query (Physical Properties) answers.
    doc.kernel().physical.set(true);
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
    let gauge = command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Sizes", "key": "Gauge",
               "type": "length", "value": "12.46", "decimals": 1}),
    );
    assert_eq!(gauge["decimals"], 1, "{gauge}");
    command(
        &mut doc,
        json!([
            {"cmd": "set_property", "owner": "C1", "set": "Sizes", "key": "Width",
             "type": "length", "value": "12.46"},
            {"cmd": "set_property", "owner": "C1", "set": "Physical", "key": "Mass",
             "type": "mass", "value": 1234.5},
            {"cmd": "set_property", "owner": "C1", "set": "Identity", "key": "Weight",
             "value": "{Mass}"},
            {"cmd": "set_property", "owner": "C1", "set": "Identity", "key": "Size",
             "value": "{Gauge}"},
            {"cmd": "set_property", "owner": "C0", "set": "Physical", "key": "Mass",
             "type": "mass", "value": 1234.5},
        ]),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "template": "iso"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:2"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [300, 280],
               "table": {"columns": ["item", "name", "quantity", "Mass", "Gauge", "Width"]}}),
    );
    doc
}

#[test]
fn a_length_with_its_own_decimals_shows_them_wherever_it_is_filled_in() {
    let mut doc = listed();
    // Property Sets: the gauge with its one decimal, edited as its value;
    // the width as before.
    let gauge = shown(&doc, "C1", "Gauge");
    assert_eq!(gauge["text"], "12.5 mm", "{gauge}");
    assert_eq!(gauge["decimals"], 1, "{gauge}");
    assert_eq!(gauge["edit_text"], "12.46 mm", "{gauge}");
    let width = shown(&doc, "C1", "Width");
    assert_eq!(width["text"], "12.46 mm", "{width}");
    assert!(width.get("decimals").is_none(), "{width}");
    assert!(width.get("edit_text").is_none(), "{width}");
    // A `{Key}` reference to it.
    assert_eq!(shown(&doc, "C1", "Size")["text"], "12.5 mm");
    // The Build tab's bill of materials.
    let row = bom_row(&doc, &["Gauge", "Width", "Size"]);
    assert_eq!(row["properties"]["Gauge"], "12.5 mm", "{row}");
    assert_eq!(row["properties"]["Width"], "12.46 mm", "{row}");
    assert_eq!(row["properties"]["Size"], "12.5 mm", "{row}");
    // Nothing grouped: no CSV texts of their own.
    assert!(row.get("properties_plain").is_none(), "{row}");
    // A drawing's parts list.
    let drawn = texts(&doc);
    assert!(drawn.iter().any(|t| t == "12.5 mm"), "{drawn:?}");
    assert!(drawn.iter().any(|t| t == "12.46 mm"), "{drawn:?}");

    // Its decimals taken away alone: the value stays, one undo step.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Sizes", "key": "Gauge",
               "decimals": null}),
    );
    assert_eq!(undo_label(&doc), "Decimals of Gauge");
    let gauge = shown(&doc, "C1", "Gauge");
    assert_eq!(gauge["text"], "12.46 mm", "{gauge}");
    assert!(gauge.get("decimals").is_none(), "{gauge}");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(shown(&doc, "C1", "Gauge")["text"], "12.5 mm");
    // A new value keeps them.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Sizes", "key": "Gauge",
               "value": "8"}),
    );
    assert_eq!(shown(&doc, "C1", "Gauge")["text"], "8.0 mm");
    // Two decimals of its own given alone, on a value of a number type
    // with a label.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Sizes", "key": "Power",
               "type": "number", "value": 2, "unit": "kW", "decimals": 2}),
    );
    assert_eq!(shown(&doc, "C1", "Power")["text"], "2.00 kW");

    // Refused in words: a date (a text has decimals of its own since
    // mitcad#5675), more than six.
    let error = refused(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Identity", "key": "Made",
               "type": "date", "value": "2026-01-01", "decimals": 1}),
    );
    assert!(
        error.contains("only numbers, quantities and texts have decimals of their own"),
        "{error}"
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Sizes", "key": "Gauge",
               "decimals": 7}),
    );
    assert!(error.contains("0 to 6 decimals"), "{error}");

    // Kept in the file and read back; a design without them has none.
    let saved = doc.to_json();
    assert!(saved.contains("\"decimals\": 1"), "{saved}");
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(shown(&loaded, "C1", "Gauge")["text"], "8.0 mm");
    assert_eq!(loaded.to_json(), saved);
}

#[test]
fn the_thousands_separator_groups_a_mass_and_leaves_its_edit_and_csv_plain() {
    let mut doc = listed();
    // Without the new settings: every value as before.
    assert_eq!(shown(&doc, "C1", "Mass")["text"], "1234.5 kg");
    assert_eq!(field(&doc, "MASS"), "1234.5 kg");
    let answer = query(&doc, json!({"query": "physical_decimals"}));
    assert_eq!(answer["thousands_separator"], false, "{answer}");
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(file.get("thousands_separator").is_none());

    // The design's 3 decimals: Property Sets and the title block show them.
    command(
        &mut doc,
        json!({"cmd": "set_physical_decimals", "decimals": 3}),
    );
    assert_eq!(shown(&doc, "C1", "Mass")["text"], "1234.500 kg");
    assert_eq!(field(&doc, "MASS"), "1234.500 kg");

    // Thousands separator on: one undo step, the query and Physical
    // Properties tell it.
    let answer = command(
        &mut doc,
        json!({"cmd": "set_thousands_separator", "on": true}),
    );
    assert_eq!(answer["thousands_separator"], true, "{answer}");
    assert_eq!(answer["decimals"], 3, "{answer}");
    assert_eq!(undo_label(&doc), "Thousands Separator");
    assert_eq!(
        query(&doc, json!({"query": "properties"}))["thousands_separator"],
        true
    );

    // Property Sets: grouped, edited as its value.
    let mass = shown(&doc, "C1", "Mass");
    assert_eq!(mass["text"], "1,234.500 kg", "{mass}");
    assert_eq!(mass["edit_text"], "1234.5 kg", "{mass}");
    assert_eq!(mass["value"], 1234.5, "{mass}");
    // A reference to it, and values below 1000 as they were; a length on
    // Automatic with the design's 3 decimals (mitcad#5675).
    assert_eq!(shown(&doc, "C1", "Weight")["text"], "1,234.500 kg");
    assert_eq!(shown(&doc, "C1", "Gauge")["text"], "12.5 mm");
    assert_eq!(shown(&doc, "C1", "Width")["text"], "12.460 mm");
    // The title block and the drawing's parts list.
    assert_eq!(field(&doc, "MASS"), "1,234.500 kg");
    let drawn = texts(&doc);
    assert!(drawn.iter().any(|t| t == "1,234.500 kg"), "{drawn:?}");
    // The Build tab's bill of materials, and its CSV texts ungrouped.
    let row = bom_row(&doc, &["Mass", "Weight", "Gauge"]);
    assert_eq!(row["properties"]["Mass"], "1,234.500 kg", "{row}");
    assert_eq!(row["properties"]["Weight"], "1,234.500 kg", "{row}");
    assert_eq!(row["properties_plain"]["Mass"], "1234.500 kg", "{row}");
    assert_eq!(row["properties_plain"]["Weight"], "1234.500 kg", "{row}");
    assert_eq!(row["properties_plain"]["Gauge"], "12.5 mm", "{row}");

    // A drawing with a decimal comma: the point groups.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "decimal_separator": "comma"}),
    );
    assert_eq!(field(&doc, "MASS"), "1.234,500 kg");
    let drawn = texts(&doc);
    assert!(drawn.iter().any(|t| t == "1.234,500 kg"), "{drawn:?}");
    assert_eq!(
        doc.component_property_for_title(ComponentUid::ROOT, "Mass", DecimalSeparator::Comma)
            .as_deref(),
        Some("1.234,500 kg")
    );

    // A typed value is read as before.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Physical", "key": "Mass",
               "value": "2345,25"}),
    );
    assert_eq!(shown(&doc, "C1", "Mass")["value"], 2345.25);
    assert_eq!(shown(&doc, "C1", "Mass")["text"], "2,345.250 kg");

    // Kept in the file and read back.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["thousands_separator"], true);
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert!(loaded.thousands_separator());
    assert_eq!(loaded.to_json(), saved);
    let bad = saved.replace(
        "\"thousands_separator\": true",
        "\"thousands_separator\": 1",
    );
    assert_ne!(bad, saved);
    assert!(Document::from_json(&bad, MockKernel::default()).is_err());

    // Off again: as before, and left out of the file.
    command(
        &mut doc,
        json!({"cmd": "set_thousands_separator", "on": false}),
    );
    assert_eq!(shown(&doc, "C1", "Mass")["text"], "2345.250 kg");
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(file.get("thousands_separator").is_none());
    // The same again is no step.
    let before = undo_label(&doc);
    command(
        &mut doc,
        json!({"cmd": "set_thousands_separator", "on": false}),
    );
    assert_eq!(undo_label(&doc), before);
}
