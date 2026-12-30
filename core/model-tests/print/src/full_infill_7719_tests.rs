// SPDX-License-Identifier: MIT
//! 100 % sparse infill in a pattern that does not work at it (mitcad#7719):
//! a component's density over a body's pattern, and an Infill Zone, are
//! written as they are, with a warning that names the body.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

use super::infill_zones_6068_tests::zone;
use super::print_files_tests::{command, export_to, small_block};

fn set(doc: &mut Document<MockKernel>, owner: &str, key: &str, value: Value) -> Value {
    command(
        doc,
        json!({"cmd": "set_property", "owner": owner, "set": "Print Process", "key": key, "value": value}),
    )
}

/// The warnings of an answer about 100 % infill.
fn told(answer: &Value) -> Vec<String> {
    answer["warnings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|text| text.contains("100 %"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn full_infill_in_a_pattern_that_does_not_work_is_said_with_the_body() {
    let mut doc = Document::new(MockKernel::default());
    let (kit, _) = doc
        .create_component(Some("Kit"), Transform::IDENTITY, true)
        .unwrap();
    let body = small_block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // Beside it a body of 20 %, which no warning names.
    let other = small_block(&mut doc);
    let (kit, own, other) = (kit.to_string(), body.to_string(), other.to_string());
    let name = doc.body_name(body);
    set(&mut doc, &other, "fill_density", json!(20));
    set(&mut doc, &other, "fill_pattern", json!("grid"));

    // The body's Gyroid, then the component's 100 %: set as asked, with the
    // warning in the answer, and the body's pattern stays.
    assert!(told(&set(&mut doc, &own, "fill_pattern", json!("gyroid"))).is_empty());
    let answer = set(&mut doc, &kit, "fill_density", json!(100));
    let warnings = told(&answer);
    assert_eq!(warnings.len(), 1, "{answer}");
    assert!(
        warnings[0].starts_with(&format!("{name}: ")) && warnings[0].contains("Gyroid"),
        "{answer}"
    );
    let settings: Value = serde_json::from_str(
        &doc.query(&json!({"query": "print_settings", "body": own}).to_string())
            .unwrap(),
    )
    .unwrap();
    let pattern = settings["process"]["values"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["key"] == "fill_pattern")
        .unwrap();
    assert_eq!(pattern["value"], "gyroid", "{pattern}");

    // The export says the same, but not to a slicer without the limit.
    for dialect in ["bambu_studio", "orcaslicer", "qidi_studio", "prusaslicer"] {
        let (result, _) = export_to(&mut doc, "gyroid.3mf", dialect);
        assert_eq!(told(&result), warnings, "{dialect}: {result}");
    }
    let (result, _) = export_to(&mut doc, "gyroid-cura.3mf", "cura");
    assert!(told(&result).is_empty(), "{result}");

    // A pattern that works: nothing to say.
    let answer = set(&mut doc, &own, "fill_pattern", json!("rectilinear"));
    assert!(told(&answer).is_empty(), "{answer}");
    let (result, _) = export_to(&mut doc, "rectilinear.3mf", "prusaslicer");
    assert!(told(&result).is_empty(), "{result}");

    // A zone of 100 % in a body of a lower density.
    set(&mut doc, &kit, "fill_density", json!(15));
    set(&mut doc, &own, "fill_pattern", json!("gyroid"));
    command(
        &mut doc,
        json!({"cmd": "add_feature", "component": kit, "def": {"type": "infill_zones", "body": own,
               "zones": [zone(100.0, [0.0; 3], [5.0, 5.0, 5.0])]}}),
    );
    let (result, _) = export_to(&mut doc, "zone.3mf", "bambu_studio");
    let warnings = told(&result);
    assert_eq!(warnings.len(), 1, "{result}");
    assert!(
        warnings[0].starts_with(&format!("{name}: ")) && warnings[0].contains("infill zone"),
        "{result}"
    );
    let (result, _) = export_to(&mut doc, "zone-cura.3mf", "cura");
    assert!(told(&result).is_empty(), "{result}");
}
