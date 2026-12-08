// SPDX-License-Identifier: MIT
//! The metals of library parts (mitcad#3660): a slot profile whose build
//! block's `material` is aluminium's density alone (2700 kg/m³, as the
//! parts library's generator writes it) is made of the built-in Aluminum
//! and weighs as aluminium; a part sold in aluminium and steel (a plate's
//! `Material` rows, each with its own block) is of its row's metal; a
//! design saved before gets the material on open; the steel tube stays
//! Steel and a timber member keeps its species.

use std::sync::Arc;

use serde_json::json;

use mitcad_model::Document;
use mitcad_model::ids::BodyUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::{
    Part, TestLibrary, V1, all_ok, board_design, command, component, derived, part, place, query,
};

/// A 30 x 30 profile of no timber kind, its frames as a tube's.
fn aluminium_profile() -> Part {
    Part {
        text: board_design(30.0, 30.0, &[]),
        build: Some(json!({
            "role": "profile",
            "section": {"width": "30 mm", "height": "30 mm"},
            "mass_per_metre": "0.9 kg",
            "material": {"density": 2700},
            "length": {"parameter": "L", "min": "10 mm", "max": "6000 mm", "stock": [6000]},
            "frames": [{"name": "end_a", "kind": "end"}, {"name": "end_b", "kind": "end"},
                       {"name": "face_xp", "kind": "face"}, {"name": "face_xn", "kind": "face"},
                       {"name": "face_yp", "kind": "face"}, {"name": "face_yn", "kind": "face"}],
        })),
        part_number: "P30".to_owned(),
        name: "Profile 30x30".to_owned(),
        designation: "Profile 30x30 L={L}".to_owned(),
    }
}

/// A 60 x 5 strip sold in aluminium and steel: the configuration rows
/// Aluminium (the default) and Steel, each with its own `material` block
/// in `build.rows` and the default row's in the part's block, as the
/// generator writes a plate's `Material` rows.
fn two_metal_strip() -> Part {
    let mut doc: Document<MockKernel> =
        Document::from_json(&board_design(60.0, 5.0, &[]), MockKernel::default()).unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "parameters": [], "default": "Aluminium",
            "rows": [{"name": "Aluminium"}, {"name": "Steel"}]}}),
    )
    .unwrap();
    doc.recompute();
    Part {
        text: doc.to_json(),
        build: Some(json!({
            "role": "profile",
            "section": {"width": "60 mm", "height": "5 mm"},
            "mass_per_metre": "0.81 kg",
            "material": {"density": 2700},
            "rows": {"Aluminium": {"material": {"density": 2700}},
                     "Steel": {"material": {"density": 7850}}},
            "length": {"parameter": "L", "min": "10 mm", "max": "6000 mm"},
            "frames": [{"name": "end_a", "kind": "end"}, {"name": "end_b", "kind": "end"},
                       {"name": "face_xp", "kind": "face"}, {"name": "face_xn", "kind": "face"},
                       {"name": "face_yp", "kind": "face"}, {"name": "face_yn", "kind": "face"}],
        })),
        part_number: "LP1".to_owned(),
        name: "Strip 60x5".to_owned(),
        designation: "Strip 60x5 {config} L={L}".to_owned(),
    }
}

/// The test library with the two parts above beside its own.
fn metal_library_design() -> Document<MockKernel> {
    let Ok(mut library) = Arc::try_unwrap(TestLibrary::new()) else {
        panic!("the test library is shared");
    };
    for (id, made) in [
        ("alu30", aluminium_profile()),
        ("strip60", two_metal_strip()),
    ] {
        library.parts.insert((id.to_owned(), V1.to_owned()), made);
    }
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(library)));
    // The mock kernel's mass properties: of the bounding boxes.
    doc.kernel().physical.set(true);
    doc
}

fn body_of(doc: &Document<MockKernel>, answer: &serde_json::Value) -> BodyUid {
    BodyUid::new(derived(doc, component(answer)), 0)
}

fn material_of(doc: &Document<MockKernel>, body: BodyUid) -> String {
    doc.state().body_attributes[&body]
        .material
        .clone()
        .unwrap_or_default()
}

#[test]
fn an_aluminium_profile_is_aluminum_and_weighs_as_aluminium() {
    let mut doc = metal_library_design();
    let profile = place(
        &mut doc,
        json!({"part": part("alu30"), "at": {"point": [0, 0, 0]}, "length": 1000}),
    );
    all_ok(&doc);
    let body = body_of(&doc, &profile);
    assert_eq!(material_of(&doc, body), "aluminum");
    // No design material of its own: the built-in one.
    assert!(doc.custom_materials().is_empty());

    // Physical Properties: Aluminum, 2.70 g/cm³, 30 x 30 x 1000 mm is
    // 2.43 kg (steel's would be 7.065 kg).
    let answer = query(
        &doc,
        json!({"query": "properties", "bodies": [body.to_string()]}),
    );
    let entry = &answer["bodies"][0];
    assert_eq!(entry["material"], "aluminum", "{answer}");
    assert_eq!(entry["material_name"], "Aluminum", "{answer}");
    assert!(
        (entry["density"].as_f64().unwrap() - 2.70).abs() < 1e-12,
        "{answer}"
    );
    assert!(
        (entry["mass"].as_f64().unwrap() - 2.43).abs() < 1e-9,
        "{answer}"
    );

    // A design saved before its profiles had the material gets it on open.
    let mut file: serde_json::Value = serde_json::from_str(&doc.to_json()).unwrap();
    for entry in file["bodies"].as_array_mut().unwrap() {
        entry.as_object_mut().unwrap().remove("material");
    }
    let opened = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    assert_eq!(
        opened.state().body_attributes[&body].material.as_deref(),
        Some("aluminum")
    );

    // The steel tube beside it stays Steel, a timber member its wood.
    let tube = place(
        &mut doc,
        json!({"part": part("tube40"), "at": {"point": [200, 0, 0]}, "length": 1000}),
    );
    let member = place(
        &mut doc,
        json!({"part": part("rows98"), "at": {"point": [400, 0, 0]}, "length": 1000}),
    );
    all_ok(&doc);
    assert_eq!(material_of(&doc, body_of(&doc, &tube)), "steel");
    assert_eq!(material_of(&doc, body_of(&doc, &member)), "spruce");
    assert_eq!(material_of(&doc, body), "aluminum");
}

#[test]
fn a_part_sold_in_two_metals_is_of_its_rows_metal() {
    let mut doc = metal_library_design();
    let strip = place(
        &mut doc,
        json!({"part": part("strip60"), "at": {"point": [0, 0, 0]}, "length": 1000}),
    );
    all_ok(&doc);
    let body = body_of(&doc, &strip);
    // The default row, Aluminium.
    assert_eq!(material_of(&doc, body), "aluminum");
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": component(&strip), "config": "Steel"}),
    )
    .unwrap();
    assert_eq!(material_of(&doc, body), "steel");
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": component(&strip), "config": "Aluminium"}),
    )
    .unwrap();
    assert_eq!(material_of(&doc, body), "aluminum");
    let answer = query(
        &doc,
        json!({"query": "properties", "bodies": [body.to_string()]}),
    );
    // 60 x 5 x 1000 mm of aluminium: 0.81 kg.
    let mass = answer["bodies"][0]["mass"].as_f64().unwrap();
    assert!((mass - 0.81).abs() < 1e-9, "{answer}");
}
