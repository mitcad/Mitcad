// SPDX-License-Identifier: MIT
//! Metric and inch components (mitcad#7713): a component's own
//! `unit_system`, checked with the manifest, else its clear signs alone;
//! piping and what gives no sign are never metric only or inch only.

use serde_json::{Value, json};

use crate::library::manifest::{Manifest, read_json};
use crate::library::units::UnitSystem;

fn manifest(components: &Value) -> Result<Manifest, String> {
    let value = json!({"format": "mitcad-library", "version": 1, "id": "test-units",
        "name": "Test units", "license": "CC0-1.0",
        "categories": [{"id": "screws", "name": "Fasteners/Screws"},
                       {"id": "fittings", "name": "Piping/Fittings"}],
        "components": components});
    read_json(value.to_string().as_bytes(), "mitcad-library.json")
}

#[test]
fn a_component_is_metric_or_inch_by_its_field_or_a_clear_sign() {
    let (metric, inch) = (Some(UnitSystem::Metric), Some(UnitSystem::Inch));
    let both = Some(UnitSystem::Both);
    let cases = [
        // Its own word, over every sign.
        (json!({"unit_system": "inch", "standard": "ISO 4762"}), inch),
        (json!({"unit_system": "both", "keywords": ["inch"]}), both),
        // The standards, as people write them, of the component or of its rows.
        (json!({"standard": "ISO 4762 / DIN 912"}), metric),
        (json!({"standard": "DIN EN ISO 7380-1"}), metric),
        (json!({"standard": "EN 24017"}), metric),
        (json!({"standard": "ANSI/ASME B18.2.1"}), inch),
        (json!({"standard": "ASME B18.2.3.1M"}), metric),
        (json!({"rows": {"M6": {"standards": ["DIN 934"]}}}), metric),
        (
            json!({"rows": {"M6": {"standards": ["DIN 934"]}, "1/4": {"standards": ["ASME B18.2.2"]}}}),
            both,
        ),
        // The keyword, but not beside a metric body's other standard.
        (
            json!({"standard": "ASTM A500", "keywords": ["tube", "Inch"]}),
            inch,
        ),
        (
            json!({"standard": "EN 10219-2", "keywords": ["inch"]}),
            None,
        ),
        // Never its name, nor a standard of something else.
        (json!({"name": "Hex bolt M6, metric"}), None),
        (json!({"name": "Hex bolt 1/4 inch"}), None),
        (json!({"standard": "ISO 2768"}), None),
        // Piping, by its standard, its words, its group or its block.
        (json!({"standard": "ISO 228-1", "keywords": ["inch"]}), None),
        (json!({"keywords": ["pipe fitting", "inch"]}), None),
        (json!({"category": "fittings", "keywords": ["inch"]}), None),
        (
            json!({"unit_system": "inch", "piping": {"shape": "elbow_90"}}),
            both,
        ),
    ];
    let mut components = Vec::new();
    for (i, (fields, _)) in cases.iter().enumerate() {
        let mut component = json!({"id": format!("part-{i}"), "path": format!("parts/{i}.mitcad"),
                                   "name": "Part", "category": "screws"});
        for (key, value) in fields.as_object().unwrap() {
            component[key.as_str()] = value.clone();
        }
        components.push(component);
    }
    let manifest = manifest(&json!(components)).unwrap();
    for (component, (fields, wanted)) in manifest.components.iter().zip(&cases) {
        assert_eq!(manifest.unit_system_of(component), *wanted, "{fields}");
    }
}

#[test]
fn a_unit_system_of_another_name_refuses_the_manifest() {
    for bad in [json!("imperial"), json!(true)] {
        let error = manifest(&json!([{"id": "nut", "path": "nut.mitcad", "name": "Nut",
                                      "unit_system": bad}]))
        .unwrap_err();
        assert!(
            error.contains("unit_system is metric, inch or both, not "),
            "{error}"
        );
    }
}
