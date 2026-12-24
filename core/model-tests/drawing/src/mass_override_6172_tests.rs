// SPDX-License-Identifier: MIT
//! Mass overrides in a drawing's title block (mitcad#6172, a follow-up of
//! mitcad#5822) with the mock kernel: the MASS field takes the drawn
//! component's own override, else the overrides below it, each placement
//! once, with the bodies without one at their materials' densities.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap_or(Value::Null)
}

/// A block of 40 x 30 x 20 (24 cm³) at x = `x` in the active component; its
/// body.
fn block(doc: &mut Document<MockKernel>, x: f64) -> String {
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    command(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, 0], "width": 40,
               "height": 30}),
    );
    let made = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": R}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    format!("{}.b0", made["uid"].as_str().unwrap())
}

/// A drawing of `component` with a front view of all it holds; its id.
fn drawn(doc: &mut Document<MockKernel>, component: &str) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_drawing", "component": component, "template": "iso"}),
    );
    let id = added["uid"]
        .as_str()
        .or_else(|| added["drawing"].as_str())
        .unwrap_or_else(|| panic!("no drawing id: {added}"))
        .to_owned();
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": id, "type": "base", "direction": "front",
               "at": [150, 150], "scale": "1:2"}),
    );
    id
}

/// The title block's MASS on the drawing's first sheet.
fn mass(doc: &Document<MockKernel>, drawing: &str) -> String {
    let asked = json!({"query": "drawing", "drawing": drawing, "sheet": 0, "title": "Pack"});
    let answer: Value = serde_json::from_str(&doc.query(&asked.to_string()).unwrap()).unwrap();
    answer["sheets"][0]["title_fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["label"] == "MASS")
        .unwrap_or_else(|| panic!("no MASS field: {answer}"))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn set(doc: &mut Document<MockKernel>, mut target: Value, kg: f64) {
    target["cmd"] = json!("override_mass_properties");
    target["mass"] = json!(kg);
    command(doc, target);
}

/// Pack (two bodies and the component Cell with a third) placed twice
/// beside a steel block of the root's; only the steel block has a material.
#[test]
fn a_drawings_mass_takes_the_overrides_each_placement_once() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    doc.kernel().physical.set(true);
    command(
        &mut doc,
        json!({"cmd": "set_physical_decimals", "decimals": 3}),
    );
    let plate = block(&mut doc, 200.0);
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": plate, "material": "steel"}),
    );
    command(&mut doc, json!({"cmd": "create_component", "name": "Pack"}));
    let first = block(&mut doc, 0.0);
    let second = block(&mut doc, 50.0);
    command(&mut doc, json!({"cmd": "create_component", "name": "Cell"}));
    block(&mut doc, 100.0);
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": "Pack:1",
               "transform": {"translation": [0, 100, 0]}}),
    );
    let design = drawn(&mut doc, "C0");
    let pack = drawn(&mut doc, "Pack");
    let steel = 24.0 * doc.material("steel").unwrap().density / 1000.0;
    // Bodies without a material: neither drawing has a mass.
    assert_eq!(mass(&doc, &design), "");
    assert_eq!(mass(&doc, &pack), "");

    // Cell's alone is not the whole; with the two bodies' own it is. The
    // design's drawing counts them at both placements of Pack.
    set(&mut doc, json!({"component": "Cell"}), 0.1);
    assert_eq!(mass(&doc, &pack), "");
    set(&mut doc, json!({"body": first}), 0.2);
    set(&mut doc, json!({"body": second}), 0.3);
    assert_eq!(mass(&doc, &pack), "0.600 kg");
    assert_eq!(mass(&doc, &design), format!("{:.3} kg", steel + 1.2));

    // Pack's own stands for all three once, at each placement.
    set(&mut doc, json!({"component": "Pack"}), 2.0);
    assert_eq!(mass(&doc, &pack), "2.000 kg");
    assert_eq!(mass(&doc, &design), format!("{:.3} kg", steel + 4.0));

    // One occurrence's own: there only, and not in Pack's drawing.
    set(&mut doc, json!({"occurrence": "Pack:2"}), 0.5);
    assert_eq!(mass(&doc, &pack), "2.000 kg");
    assert_eq!(mass(&doc, &design), format!("{:.3} kg", steel + 2.5));

    // Restored: the values below count again.
    for target in [
        json!({"cmd": "restore_mass_properties", "occurrence": "Pack:2"}),
        json!({"cmd": "restore_mass_properties", "component": "Pack"}),
    ] {
        command(&mut doc, target);
    }
    assert_eq!(mass(&doc, &pack), "0.600 kg");
    assert_eq!(mass(&doc, &design), format!("{:.3} kg", steel + 1.2));
}
