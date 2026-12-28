// SPDX-License-Identifier: MIT
//! A script's `"body"` beside `"occurrence"` where bodies of several
//! components share the name, as a design inserted as a copy beside itself
//! has them (mitcad#6935): the body of the occurrence's component is meant,
//! not the first one of that name in the design.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::ScriptApi;

fn run(doc: &mut Document<MockKernel>, script: Value) -> Result<String, String> {
    doc.run_script(&script.to_string())
        .map_err(|e| e.to_string())
}

/// The steps that make the component `name` in the root with a 60 x 40
/// block of `height` in it, its body named Plate; `sketch` is the uid the
/// block's sketch gets, `body` its body's.
fn plate(name: &str, sketch: &str, body: &str, height: f64) -> Value {
    json!([
        {"cmd": "activate_component", "component": "C0"},
        {"cmd": "create_component", "name": name},
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0], "width": 60, "height": 40},
        {"cmd": "add_feature", "def": {"type": "extrude",
            "profiles": [{"sketch": sketch, "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
            "extent": {"type": "distance", "distance": height}, "operation": "new_body"}},
        {"cmd": "rename_body", "uid": body, "name": "Plate"},
    ])
}

/// Two components, each with a body named Plate: 20 mm high in Low, 30 mm
/// in High.
fn two_plates() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    run(&mut doc, plate("Low", "F1", "F2.b0", 20.0)).unwrap();
    run(&mut doc, plate("High", "F3", "F4.b0", 30.0)).unwrap();
    doc
}

#[test]
fn a_shared_body_name_beside_an_occurrence_is_its_components_body() {
    let mut doc = two_plates();
    run(
        &mut doc,
        json!([
            {"expect": {"bodies": 2}},
            {"expect": {"occurrence": "Low:1", "body": "Plate", "volume": 48000}},
            {"expect": {"occurrence": "High:1", "body": "Plate", "volume": 72000}},
            // Without an occurrence: the first of that name.
            {"expect": {"body": "Plate", "volume": 48000}},
            // Kept and compared volumes mean the same body.
            {"expect": {"occurrence": "High:1", "body": "Plate", "keep": "high"}},
            {"expect": {"body": "F4.b0", "volume_kept": "high"}},
        ]),
    )
    .unwrap();
}

#[test]
fn a_body_of_another_component_is_still_refused() {
    let mut doc = two_plates();
    run(
        &mut doc,
        json!([{"cmd": "rename_body", "uid": "F2.b0", "name": "Base"}]),
    )
    .unwrap();
    // The other component's body by its uid, and by a name only it has.
    for body in ["F2.b0", "Base"] {
        let error = run(
            &mut doc,
            json!([{"expect": {"occurrence": "High:1", "body": body, "volume": 48000}}]),
        )
        .unwrap_err();
        assert!(
            error.contains(&format!(
                "expected {body} to be a body of the component of High:1"
            )),
            "{error}"
        );
    }
}
