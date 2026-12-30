// SPDX-License-Identifier: MIT
//! Components by the region of their standards (mitcad#7833): what the
//! standards' names say, a component's own `standards_regions` over them,
//! and the names of each region that a picker chooses among.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::library::manifest::{Manifest, read_json};
use crate::library::regions::{Region, regions_by_standard};

fn manifest(components: &Value) -> Result<Manifest, String> {
    let value = json!({"format": "mitcad-library", "version": 1, "id": "test-regions",
        "name": "Test regions", "license": "CC0-1.0", "components": components});
    read_json(value.to_string().as_bytes(), "mitcad-library.json")
}

#[test]
fn a_components_region_is_its_field_or_what_its_standards_name() {
    use Region::{China, Europe, India, International, Japan, Korea, NorthAmerica};
    // The names as real components have them; mitcad-cloud#225 tests the
    // same ones.
    let mut cases = [
        ("EN 1092-1", vec![Europe]),
        ("DIN EN 10220", vec![Europe]),
        ("DIN 976", vec![Europe]),
        ("ASME B16.5", vec![NorthAmerica]),
        ("ANSI/ASME B18.2.1", vec![NorthAmerica]),
        ("ASTM A500/A500M", vec![NorthAmerica]),
        ("NEMA MG 1", vec![NorthAmerica]),
        ("MSS SP-97", vec![NorthAmerica]),
        // A European edition of an ISO standard is that standard.
        ("EN ISO 1127", vec![International]),
        ("DIN ISO 286", vec![International]),
        // Several standards: all of theirs.
        ("EN 10220 / ISO 4200", vec![International, Europe]),
        (
            "ISO 8752 / DIN 1481 / GB/T 879.1 / JIS B 2808 / KS B 1339",
            vec![International, Europe, Japan, Korea, China],
        ),
        (
            "IEC 60072-1 / EN 50347 / KS C IEC 60072-1",
            vec![International, Europe, Korea],
        ),
        ("ISO 2338, IS 2393", vec![International, India]),
        ("JB/T 7934", vec![China]),
        // No standard of a body that is listed: a supplier's component.
        ("", vec![]),
        ("Slot 8", vec![]),
        ("UNIFIED 1/4", vec![]),
        ("AS/NZS 1163", vec![]),
    ]
    .map(|(standard, regions)| (json!({"standard": standard}), regions))
    .to_vec();
    cases.extend([
        // The rows' standards too, and piping as everything else.
        (
            json!({"rows": {"M6": {"standards": ["JIS B 1180"]}, "1/4": {"standards": ["non-standard"]}},
                   "piping": {"shape": "elbow_90"}}),
            vec![Japan],
        ),
        // Never its name, its words, its material or its supplier.
        (
            json!({"name": "NEMA 17 motor", "keywords": ["DIN 912", "inch"], "supplier": "EN 1"}),
            vec![],
        ),
        // Its own word, over every standard; each once, in one order.
        (
            json!({"standards_regions": ["north_america", "europe", "north_america"], "standard": "JIS B 1"}),
            vec![Europe, NorthAmerica],
        ),
        (json!({"standards_regions": [], "standard": "DIN 912"}), vec![]),
    ]);
    let components: Vec<Value> = cases
        .iter()
        .enumerate()
        .map(|(i, (fields, _))| {
            let mut component = json!({"id": format!("part-{i}"),
                "path": format!("parts/{i}.mitcad"), "name": "Part"});
            for (key, value) in fields.as_object().unwrap() {
                component[key.as_str()] = value.clone();
            }
            component
        })
        .collect();
    let manifest = manifest(&json!(components)).unwrap();
    for (component, (fields, wanted)) in manifest.components.iter().zip(&cases) {
        let wanted = (!wanted.is_empty()).then(|| wanted.clone());
        assert_eq!(component.regions(), wanted, "{fields}");
    }
    let standards = ["ISO 2338", "JIS B 1354", "non-standard"].map(str::to_owned);
    assert_eq!(
        regions_by_standard(&standards),
        BTreeMap::from([
            ("ISO 2338", vec![International]),
            ("JIS B 1354", vec![Japan])
        ])
    );
}

#[test]
fn a_region_of_another_name_refuses_the_manifest() {
    for bad in [json!(["europe", "asia"]), json!("europe")] {
        let error = manifest(&json!([{"id": "nut", "path": "nut.mitcad", "name": "Nut",
                                      "standards_regions": bad}]))
        .unwrap_err();
        assert!(
            error.contains("standards_regions is a list of international, europe, "),
            "{error}"
        );
    }
}
