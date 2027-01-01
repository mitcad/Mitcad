// SPDX-License-Identifier: MIT
//! The standard finishes of the library's metals (mitcad#8222, GitHub
//! #2213): steel, aluminum, brass and copper each polished, bead blasted,
//! milled, turned and engine turned; the materials that look like one of
//! these metals offer them and keep their default; designs saved before
//! open as they were.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The rows of a query that lists something.
fn list(doc: &Document<MockKernel>, query: &str) -> Vec<Value> {
    let text = doc.query(&json!({"query": query}).to_string()).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// The row of a list whose `field` is `value`.
fn row(rows: &[Value], field: &str, value: &str) -> Value {
    rows.iter()
        .find(|row| row[field] == value)
        .unwrap_or_else(|| panic!("no {field} {value}"))
        .clone()
}

/// Boxes beside each other, as many as `count`.
fn boxes(count: usize) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for i in 0..count {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
                   "corner": [20 * i, 0], "length": 10, "width": 10, "height": 10,
                   "operation": "new_body"}}),
        );
    }
    doc
}

#[test]
fn each_metal_has_the_standard_finishes_and_its_materials_offer_them() {
    let mut doc = boxes(1);
    let looks = list(&doc, "appearances");
    for metal in ["Steel", "Aluminum", "Brass", "Copper"] {
        for (finish, projection) in [
            ("Polished", Value::Null),
            ("Bead Blasted", json!("box")),
            ("Milled", json!("grain")),
            ("Turned", json!("rings")),
            ("Engine Turned", json!("rings")),
        ] {
            let look = row(&looks, "name", &format!("{metal} - {finish}"));
            assert_eq!(look["class"], "metal", "{look}");
            assert_eq!(look["library"], true, "{look}");
            assert_eq!(look["texture"]["projection"], projection, "{look}");
        }
    }
    // Each built-in metal offers its metal's looks, its default first and
    // the one it had.
    let materials = list(&doc, "materials");
    let brass = row(&materials, "id", "brass");
    assert_eq!(brass["appearance"], "brass_polished");
    assert_eq!(
        brass["appearances"],
        json!([
            "brass_polished",
            "brass_bead_blasted",
            "brass_milled",
            "brass_turned",
            "brass_engine_turned"
        ])
    );
    let steel = row(&materials, "id", "steel");
    assert_eq!(steel["appearance"], "steel_satin");
    assert_eq!(steel["appearances"][0], "steel_satin");
    assert_eq!(steel["appearances"].as_array().unwrap().len(), 6);
    // A plastic has the one look it had.
    let abs = row(&materials, "id", "abs");
    assert!(
        abs["appearances"].as_array().is_none_or(|a| a.len() <= 1),
        "{abs}"
    );
    // A steel of the bundled dataset offers steel's.
    command(
        &mut doc,
        json!({"cmd": "create_material", "dataset": "en_steel/s355j2"}),
    );
    let made = row(&list(&doc, "materials"), "name", "S355J2");
    let offered = made["appearances"].as_array().unwrap();
    assert_eq!(made["appearance"], offered[0]);
    assert_eq!(offered.len(), 6, "{made}");
    assert!(offered.contains(&json!("steel_milled")), "{made}");
}

/// A design saved before the finishes names none of them, and its bodies
/// open with the appearances they had: by a built-in material, by a library
/// look of their own, and by an appearance of the design's own whose id the
/// library has taken since.
#[test]
fn a_design_saved_before_the_finishes_opens_with_its_appearances() {
    let mut doc = boxes(3);
    command(
        &mut doc,
        json!([
            {"cmd": "set_body_material", "uid": "F1.b0", "material": "brass"},
            {"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "aluminum_anodized"},
            {"cmd": "create_appearance", "id": "own_look", "name": "Shop Turned",
             "base_color": [0.2, 0.4, 0.6]},
            {"cmd": "set_body_appearance", "uid": "F3.b0", "appearance": "own_look"},
        ]),
    );
    let saved = doc.to_json();
    for finish in ["_bead_blasted", "_milled", "_turned", "copper_polished"] {
        assert!(!saved.contains(finish), "the file names {finish}");
    }
    let earlier = saved.replace("own_look", "brass_turned");
    let mut opened = Document::from_json(&earlier, MockKernel::default()).unwrap();
    command(&mut opened, json!({"cmd": "recompute"}));
    let bodies = list(&opened, "bodies");
    let looks = list(&opened, "appearances");
    assert_eq!(bodies[0]["material"], "brass");
    let brass = row(&list(&opened, "materials"), "id", "brass");
    assert_eq!(brass["appearance"], "brass_polished");
    let polished = row(&looks, "id", "brass_polished");
    assert_eq!(polished["name"], "Brass - Polished");
    assert!(polished.get("texture").is_none(), "{polished}");
    assert_eq!(bodies[1]["appearance"], "aluminum_anodized");
    let own = row(&looks, "id", bodies[2]["appearance"].as_str().unwrap());
    assert_eq!(own["name"], "Shop Turned");
    assert_eq!(own["base_color"], json!([0.2, 0.4, 0.6]));
    assert_eq!(row(&looks, "id", "brass_turned")["name"], "Brass - Turned");
}
