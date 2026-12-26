// SPDX-License-Identifier: MIT
//! Paste New of a component made by Create Components from Bodies, which is
//! copied as its bodies (mitcad#6740), on the mock kernel: the copy keeps
//! the component's default material with the appearance chosen for it, its
//! mass and its color, and has them as its own from then on.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, MaterialSource};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// What a placed component's one body is made of (its material, the
/// component that gives it and the appearance it shows) and the mass that
/// Physical Properties gives the component.
fn made_of(
    doc: &Document<MockKernel>,
    component: ComponentUid,
    occurrence: OccurrenceUid,
) -> (String, MaterialSource, Option<String>, f64) {
    let bodies = doc.component_bodies(component);
    assert_eq!(bodies.len(), 1);
    let path = [occurrence];
    let (material, source) = doc.body_material(bodies[0], Some(&path));
    let query = json!({"query": "properties", "components": [{"occurrence": occurrence}]});
    let answer: Value = serde_json::from_str(
        &doc.query(&query.to_string())
            .unwrap_or_else(|e| panic!("{query}: {e}")),
    )
    .unwrap();
    (
        material.id.clone(),
        source,
        doc.body_look(bodies[0], Some(&path)).map(str::to_owned),
        answer["total"]["mass"]
            .as_f64()
            .unwrap_or_else(|| panic!("no mass: {answer}")),
    )
}

#[test]
fn a_component_made_from_bodies_keeps_its_default_material_and_color() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().physical.set(true);
    // The design's own default, which the copy must not fall back to.
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": "steel"}),
    );
    // A 10 mm cube, the box the mock kernel gives every body it reads back
    // from stored geometry, the copy's too.
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let cube = doc
        .add_feature(&extrude(sketch, &[&region], 10.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let body = BodyUid::new(cube, 0);
    let component = doc.components_from_bodies(&[body]).unwrap()[0].1;
    let occurrence = doc.assembly().occurrences_of(component).next().unwrap().uid;
    let of_steel = made_of(&doc, component, occurrence);
    assert_eq!(of_steel.0, "steel");

    // Not the appearance ABS has by itself (black).
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": component.to_string(),
               "material": "abs", "appearance_id": "plastic_white"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_component_color", "component": component.to_string(), "color": 5}),
    );
    let original = made_of(&doc, component, occurrence);
    assert_eq!(original.0, "abs");
    assert_eq!(original.1, MaterialSource::Component(component));
    assert_eq!(original.2.as_deref(), Some("plastic_white"));
    assert!(original.3 < of_steel.3 / 2.0, "{original:?}, {of_steel:?}");

    let (copy, placed) = doc
        .paste_new(occurrence, Some(Transform::translation([50.0, 0.0, 0.0])))
        .unwrap();
    // Copied as its bodies: one base feature.
    let features: Vec<_> = doc
        .features()
        .filter(|f| f.component == copy)
        .map(|f| f.def.type_name())
        .collect();
    assert_eq!(features, ["base"]);

    let copied = made_of(&doc, copy, placed);
    assert_eq!(copied.0, "abs");
    assert_eq!(copied.1, MaterialSource::Component(copy));
    assert_eq!(copied.2.as_deref(), Some("plastic_white"));
    assert!((copied.3 - original.3).abs() <= 1e-12, "{copied:?}");
    assert_eq!(doc.component_material(copy), Some("abs"));
    assert_eq!(doc.component_appearance(copy), Some("plastic_white"));
    assert_eq!(doc.assembly().component(copy).unwrap().color, Some(5));

    // They are the copy's own: the original's changed leave them.
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": component.to_string(),
               "material": null}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_component_color", "component": component.to_string(), "color": null}),
    );
    assert_eq!(made_of(&doc, component, occurrence).0, "steel");
    assert_eq!(made_of(&doc, copy, placed), copied);
    assert_eq!(doc.assembly().component(copy).unwrap().color, Some(5));
}
