// SPDX-License-Identifier: MIT
//! A nest's copies stay where they are on the sheets when their body goes
//! into an existing component placed otherwise (mitcad#6512), with the
//! mock kernel: the body is built in other coordinates there, which the
//! copies' placements are given from.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The copies on the first nest's sheets, as the design keeps them.
fn copies(doc: &Doc) -> Vec<Value> {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let copies = &file["cam"]["nests"][0]["layout"]["copies"];
    copies
        .as_array()
        .unwrap_or_else(|| panic!("{file}"))
        .clone()
}

/// The box around a copy on its sheet: its body's corners, placed.
fn place(doc: &Doc, copy: &Value) -> [[f64; 3]; 2] {
    let body: BodyUid = serde_json::from_value(copy["body"].clone()).unwrap();
    let placement: Transform = serde_json::from_value(copy["placement"].clone()).unwrap();
    let shape = doc.body_shape(body).unwrap();
    let bounds = doc.kernel().bounding_box(shape).unwrap().unwrap();
    let mut out = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
    for corner in 0..8 {
        let high = |axis: usize| (corner >> axis) & 1 == 1;
        let at = std::array::from_fn(|i| {
            if high(i) {
                bounds.max[i]
            } else {
                bounds.min[i]
            }
        });
        let at = placement.apply_point(at);
        for i in 0..3 {
            out[0][i] = out[0][i].min(at[i]);
            out[1][i] = out[1][i].max(at[i]);
        }
    }
    out
}

/// Two boards of a component are nested, twice each; one goes into a
/// component placed elsewhere and turned a quarter.
#[test]
fn copies_stay_on_their_sheets_when_the_body_goes_into_a_turned_component() {
    let mut doc = Document::new(MockKernel::default());
    // The material behind the boards' outlines.
    doc.kernel().box_faces.set(true);
    let above = Transform::translation([0.0, 0.0, 50.0]);
    let (arm_component, arm) = doc.create_component(Some("Arm"), above, true).unwrap();
    for (sketch, x) in [("F1", 0), ("F3", 100)] {
        run(
            &mut doc,
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, 0],
                 "width": 40, "height": 30},
                {"cmd": "add_feature", "def": {"type": "extrude",
                  "profiles": [{"sketch": sketch, "region": R}],
                  "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            ]),
        );
    }
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let turned = Transform {
        linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        translation: [100.0, 0.0, 0.0],
    };
    let (bin_component, bin) = doc.create_component(Some("Bin"), turned, false).unwrap();
    let part = |feature: &str| {
        json!({"body": format!("{feature}.b0"), "occurrence": arm, "count": 2,
               "face": format!("{feature}:end({R})")})
    };
    run(
        &mut doc,
        json!({"cmd": "nest_parts", "parts": [part("F2"), part("F4")],
               "stocks": [{"kind": "rectangle", "width": 300, "height": 200}]}),
    );
    let was = copies(&doc);
    assert_eq!(was.len(), 4, "{was:?}");
    let places: Vec<_> = was.iter().map(|copy| place(&doc, copy)).collect();

    run(
        &mut doc,
        json!({"cmd": "move_to_component", "component": arm_component,
               "features": ["F1", "F2"], "source_occurrence": arm,
               "destination": {"kind": "existing", "component": bin_component, "occurrence": bin}}),
    );
    let now = copies(&doc);
    assert_eq!(now.len(), 4);
    let mut moved = 0;
    for ((copy, was), at) in now.iter().zip(&was).zip(&places) {
        if copy["body"] == json!("F4.b0") {
            assert_eq!(copy, was, "the board that stays");
            continue;
        }
        moved += 1;
        assert_eq!(copy["occurrence"], json!(bin), "{copy}");
        assert_ne!(copy["placement"], was["placement"], "{copy}");
        let there = place(&doc, copy);
        let near = there
            .iter()
            .flatten()
            .zip(at.iter().flatten())
            .all(|(a, b)| (a - b).abs() < 1e-6);
        assert!(near, "{there:?} is not {at:?}");
    }
    assert_eq!(moved, 2);

    doc.undo().unwrap();
    assert_eq!(copies(&doc), was);
}
